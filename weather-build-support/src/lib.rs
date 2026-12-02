use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    env,
    error::Error,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

use toml::Value;

pub const CORE_ROOTS: &[&str] = &[
    "weather-daemon",
    "weather-engine",
    "weather-schema",
    "weather-configure",
    "weather-db",
    "weather-updater",
    "weather-utils",
    "weather-manifest",
];

pub const TUI_ROOTS: &[&str] = &["weather-tui", "weather-renderer-common"];

pub const GPUI_ROOTS: &[&str] = &[
    "weather-gpui",
    "weather-gui-core",
    "weather-renderer-common",
];

/// Configuration for generating a compile-time external crate inventory into `OUT_DIR`.
pub struct InventorySpec<'a> {
    pub out_file: &'a str,
    pub const_name: &'a str,
    pub package_type: &'a str,
    pub include_roots: &'a [&'a str],
    pub exclude_roots: &'a [&'a str],
}

/// Emit a reproducible build version and every tracked input needed to refresh it.
pub fn emit_git_version(variable: &str) {
    const OVERRIDE: &str = "WEATHER_BUILD_VERSION";

    println!("cargo:rerun-if-env-changed={OVERRIDE}");
    if let Some(version) = env::var(OVERRIDE)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
    {
        emit_version(variable, &version);
        return;
    }

    let manifest_dir = env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."));
    let package_version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "unknown".to_string());
    let version = workspace_root(&manifest_dir)
        .inspect(|root| emit_git_inputs(root))
        .and_then(|root| git_version(&root))
        .unwrap_or(package_version);
    emit_version(variable, &version);
}

/// Generate `$OUT_DIR/opensource_data.rs` for `weather-schema` (Core layer).
pub fn emit_core_inventory() -> Result<(), Box<dyn Error>> {
    emit_open_source_inventory(&InventorySpec {
        out_file: "opensource_data.rs",
        const_name: "CORE_PACKAGES",
        package_type: "super::OpenSourcePackage",
        include_roots: CORE_ROOTS,
        exclude_roots: &[],
    })
}

/// Generate `$OUT_DIR/about_data.rs` for `weather-tui` (TUI-only layer minus Core).
pub fn emit_tui_inventory() -> Result<(), Box<dyn Error>> {
    emit_open_source_inventory(&InventorySpec {
        out_file: "about_data.rs",
        const_name: "TUI_PACKAGES",
        package_type: "weather_schema::OpenSourcePackage",
        include_roots: TUI_ROOTS,
        exclude_roots: CORE_ROOTS,
    })
}

/// Generate `$OUT_DIR/licenses_data.rs` for `weather-gpui` (GPUI-only layer minus Core).
pub fn emit_gpui_inventory() -> Result<(), Box<dyn Error>> {
    emit_open_source_inventory(&InventorySpec {
        out_file: "licenses_data.rs",
        const_name: "GPUI_PACKAGES",
        package_type: "weather_schema::OpenSourcePackage",
        include_roots: GPUI_ROOTS,
        exclude_roots: CORE_ROOTS,
    })
}

/// Resolve the active `TARGET` dependency closure from workspace `Cargo.lock` and local Cargo
/// registry manifests, bind rerun inputs, and write the generated Rust slice into `OUT_DIR`.
pub fn emit_open_source_inventory(spec: &InventorySpec<'_>) -> Result<(), Box<dyn Error>> {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR")?);
    let out_dir = PathBuf::from(env::var("OUT_DIR")?);
    let ws_root = find_workspace_root(&manifest_dir).ok_or_else(|| {
        format!(
            "failed to locate workspace root from {}",
            manifest_dir.display()
        )
    })?;

    let member_manifests = emit_inventory_rerun_inputs(&ws_root)?;
    let target_cfg = TargetCfg::from_build_env();
    let registry_roots = discover_registry_source_roots(&ws_root);

    let packages = resolve_inventory_packages(
        &ws_root,
        &member_manifests,
        &registry_roots,
        &target_cfg,
        spec.include_roots,
        spec.exclude_roots,
    )?;

    let generated = format_inventory_source(spec.const_name, spec.package_type, &packages);
    let out_path = out_dir.join(spec.out_file);
    write_if_changed(&out_path, &generated)?;
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedPackage {
    name: String,
    version: String,
    license: String,
    repository: String,
}

#[derive(Debug, Clone)]
struct LockPackage {
    name: String,
    version: String,
    source: Option<String>,
    dependencies: Vec<String>,
}

#[derive(Debug, Clone)]
struct LockGraph {
    packages: Vec<LockPackage>,
    by_name: HashMap<String, Vec<usize>>,
    by_name_version: HashMap<(String, String), Vec<usize>>,
}

impl LockGraph {
    fn parse(lock_text: &str) -> Result<Self, Box<dyn Error>> {
        let doc: Value = toml::from_str(lock_text)?;
        let entries = doc
            .get("package")
            .and_then(Value::as_array)
            .ok_or("Cargo.lock missing [[package]] array")?;

        let mut packages = Vec::with_capacity(entries.len());
        let mut by_name: HashMap<String, Vec<usize>> = HashMap::new();
        let mut by_name_version: HashMap<(String, String), Vec<usize>> = HashMap::new();

        for entry in entries {
            let name = entry
                .get("name")
                .and_then(Value::as_str)
                .ok_or("Cargo.lock package missing name")?
                .to_string();
            let version = entry
                .get("version")
                .and_then(Value::as_str)
                .ok_or("Cargo.lock package missing version")?
                .to_string();
            let source = entry
                .get("source")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned);
            let dependencies = entry
                .get("dependencies")
                .and_then(Value::as_array)
                .map(|arr| {
                    arr.iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect()
                })
                .unwrap_or_default();

            let idx = packages.len();
            by_name.entry(name.clone()).or_default().push(idx);
            by_name_version
                .entry((name.clone(), version.clone()))
                .or_default()
                .push(idx);
            packages.push(LockPackage {
                name,
                version,
                source,
                dependencies,
            });
        }

        Ok(Self {
            packages,
            by_name,
            by_name_version,
        })
    }

    fn resolve_dep_spec(&self, spec: &str) -> Option<usize> {
        let mut parts = spec.split_whitespace();
        let name = parts.next()?;
        let version = parts.next();
        let source = parts
            .next()
            .map(|s| s.trim_start_matches('(').trim_end_matches(')'));

        if let Some(version) = version {
            let candidates = self
                .by_name_version
                .get(&(name.to_string(), version.to_string()))?;
            if let Some(source) = source {
                candidates
                    .iter()
                    .copied()
                    .find(|&idx| self.packages[idx].source.as_deref() == Some(source))
                    .or_else(|| candidates.first().copied())
            } else {
                candidates.first().copied()
            }
        } else {
            let candidates = self.by_name.get(name)?;
            candidates.first().copied()
        }
    }
}

#[derive(Debug, Clone)]
struct DepSpec {
    dep_key: String,
    pkg_name: String,
    version_req: Option<String>,
    optional: bool,
    default_features: bool,
    features: Vec<String>,
}

#[derive(Debug, Clone)]
struct WorkspaceDepDefaults {
    pkg_name: String,
    version_req: Option<String>,
    default_features: bool,
    features: Vec<String>,
}

#[derive(Debug, Clone)]
struct ManifestInfo {
    license: String,
    repository: String,
    normal_deps: Vec<DepSpec>,
    features: HashMap<String, Vec<String>>,
}

#[derive(Debug, Clone)]
struct TargetCfg {
    target: String,
    values: BTreeMap<String, Vec<String>>,
}

impl TargetCfg {
    fn from_build_env() -> Self {
        let target = env::var("TARGET").unwrap_or_default();
        let mut values = BTreeMap::new();
        for (key, value) in env::vars() {
            let Some(cfg_key) = key.strip_prefix("CARGO_CFG_") else {
                continue;
            };
            let normalized_key = cfg_key.to_ascii_lowercase();
            let items = value.split(',').map(ToOwned::to_owned).collect();
            values.insert(normalized_key, items);
        }
        Self { target, values }
    }

    fn matches_target_spec(&self, spec: &str) -> bool {
        let trimmed = spec.trim();
        if let Some(inner) = trimmed
            .strip_prefix("cfg(")
            .and_then(|s| s.strip_suffix(')'))
        {
            self.eval_cfg(inner)
        } else {
            trimmed == self.target
        }
    }

    fn eval_cfg(&self, expr: &str) -> bool {
        let tokens = tokenize_cfg(expr);
        let mut pos = 0;
        self.parse_cfg_expr(&tokens, &mut pos).unwrap_or(false)
    }

    fn parse_cfg_expr(&self, tokens: &[CfgToken], pos: &mut usize) -> Option<bool> {
        let token = tokens.get(*pos)?;
        match token {
            CfgToken::Ident(ident) => {
                *pos += 1;
                match ident.as_str() {
                    "all" => {
                        if !matches!(tokens.get(*pos), Some(CfgToken::LParen)) {
                            return None;
                        }
                        *pos += 1;
                        let mut acc = true;
                        while !matches!(tokens.get(*pos), Some(CfgToken::RParen) | None) {
                            let val = self.parse_cfg_expr(tokens, pos)?;
                            acc = acc && val;
                            if matches!(tokens.get(*pos), Some(CfgToken::Comma)) {
                                *pos += 1;
                            }
                        }
                        if matches!(tokens.get(*pos), Some(CfgToken::RParen)) {
                            *pos += 1;
                        }
                        Some(acc)
                    }
                    "any" => {
                        if !matches!(tokens.get(*pos), Some(CfgToken::LParen)) {
                            return None;
                        }
                        *pos += 1;
                        let mut acc = false;
                        while !matches!(tokens.get(*pos), Some(CfgToken::RParen) | None) {
                            let val = self.parse_cfg_expr(tokens, pos)?;
                            acc = acc || val;
                            if matches!(tokens.get(*pos), Some(CfgToken::Comma)) {
                                *pos += 1;
                            }
                        }
                        if matches!(tokens.get(*pos), Some(CfgToken::RParen)) {
                            *pos += 1;
                        }
                        Some(acc)
                    }
                    "not" => {
                        if !matches!(tokens.get(*pos), Some(CfgToken::LParen)) {
                            return None;
                        }
                        *pos += 1;
                        let val = self.parse_cfg_expr(tokens, pos)?;
                        if matches!(tokens.get(*pos), Some(CfgToken::Comma)) {
                            *pos += 1;
                        }
                        if matches!(tokens.get(*pos), Some(CfgToken::RParen)) {
                            *pos += 1;
                        }
                        Some(!val)
                    }
                    "true" => Some(true),
                    "false" => Some(false),
                    _ => {
                        if matches!(tokens.get(*pos), Some(CfgToken::Eq)) {
                            *pos += 1;
                            let expected = match tokens.get(*pos)? {
                                CfgToken::Str(s) => s.as_str(),
                                _ => return None,
                            };
                            *pos += 1;
                            Some(
                                self.values
                                    .get(ident)
                                    .is_some_and(|vals| vals.iter().any(|v| v == expected)),
                            )
                        } else {
                            Some(self.values.contains_key(ident))
                        }
                    }
                }
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum CfgToken {
    Ident(String),
    Str(String),
    LParen,
    RParen,
    Comma,
    Eq,
}

fn tokenize_cfg(input: &str) -> Vec<CfgToken> {
    let mut tokens = Vec::new();
    let bytes = input.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        match bytes[i] {
            b' ' | b'\t' | b'\r' | b'\n' => i += 1,
            b'(' => {
                tokens.push(CfgToken::LParen);
                i += 1;
            }
            b')' => {
                tokens.push(CfgToken::RParen);
                i += 1;
            }
            b',' => {
                tokens.push(CfgToken::Comma);
                i += 1;
            }
            b'=' => {
                tokens.push(CfgToken::Eq);
                i += 1;
            }
            b'"' => {
                i += 1;
                let mut value = String::new();
                while i < bytes.len() && bytes[i] != b'"' {
                    if bytes[i] == b'\\' && i + 1 < bytes.len() {
                        i += 1;
                    }
                    value.push(bytes[i] as char);
                    i += 1;
                }
                if i < bytes.len() && bytes[i] == b'"' {
                    i += 1;
                }
                tokens.push(CfgToken::Str(value));
            }
            _ => {
                let start = i;
                while i < bytes.len()
                    && !matches!(
                        bytes[i],
                        b' ' | b'\t' | b'\r' | b'\n' | b'(' | b')' | b',' | b'=' | b'"'
                    )
                {
                    i += 1;
                }
                tokens.push(CfgToken::Ident(input[start..i].to_string()));
            }
        }
    }

    tokens
}

fn emit_inventory_rerun_inputs(ws_root: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    println!("cargo:rerun-if-env-changed=CARGO_HOME");

    let lock_path = ws_root.join("Cargo.lock");
    emit_path(&lock_path);

    let root_manifest_path = ws_root.join("Cargo.toml");
    emit_path(&root_manifest_path);

    let member_manifests = workspace_member_manifests(ws_root)?;
    for path in &member_manifests {
        emit_path(path);
    }

    Ok(member_manifests)
}

fn workspace_member_manifests(ws_root: &Path) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let root_toml_text = fs::read_to_string(ws_root.join("Cargo.toml"))?;
    let root_toml: Value = toml::from_str(&root_toml_text)?;
    let mut manifests = Vec::new();
    if let Some(members) = root_toml
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(Value::as_array)
    {
        for member in members.iter().filter_map(Value::as_str) {
            let manifest = ws_root.join(member).join("Cargo.toml");
            if manifest.is_file() {
                manifests.push(manifest);
            }
        }
    }
    Ok(manifests)
}

fn workspace_dependency_defaults(
    ws_root: &Path,
) -> Result<HashMap<String, WorkspaceDepDefaults>, Box<dyn Error>> {
    let root_toml_text = fs::read_to_string(ws_root.join("Cargo.toml"))?;
    let root_toml: Value = toml::from_str(&root_toml_text)?;
    let mut out = HashMap::new();
    if let Some(deps) = root_toml
        .get("workspace")
        .and_then(|w| w.get("dependencies"))
        .and_then(Value::as_table)
    {
        for (key, value) in deps {
            let entry = match value {
                Value::String(ver) => WorkspaceDepDefaults {
                    pkg_name: key.clone(),
                    version_req: Some(ver.clone()),
                    default_features: true,
                    features: Vec::new(),
                },
                Value::Table(tbl) => WorkspaceDepDefaults {
                    pkg_name: tbl
                        .get("package")
                        .and_then(Value::as_str)
                        .unwrap_or(key.as_str())
                        .to_string(),
                    version_req: tbl
                        .get("version")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned),
                    default_features: tbl
                        .get("default-features")
                        .or_else(|| tbl.get("default_features"))
                        .and_then(Value::as_bool)
                        .unwrap_or(true),
                    features: extract_string_array(tbl.get("features")),
                },
                _ => continue,
            };
            out.insert(key.clone(), entry);
        }
    }
    Ok(out)
}

fn find_workspace_root(start: &Path) -> Option<PathBuf> {
    let mut fallback_workspace = None;
    for dir in start.ancestors() {
        let cargo_toml = dir.join("Cargo.toml");
        if !cargo_toml.is_file() {
            continue;
        }
        let Ok(text) = fs::read_to_string(&cargo_toml) else {
            continue;
        };
        let Ok(doc) = toml::from_str::<Value>(&text) else {
            continue;
        };
        if doc.get("workspace").is_some() {
            if dir.join("Cargo.lock").is_file() {
                return Some(dir.to_path_buf());
            }
            if fallback_workspace.is_none() {
                fallback_workspace = Some(dir.to_path_buf());
            }
        }
    }
    fallback_workspace.or_else(|| workspace_root(start))
}

fn discover_registry_source_roots(ws_root: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(cargo_home) = cargo_home_dir() {
        let registry_src = cargo_home.join("registry").join("src");
        if let Ok(entries) = fs::read_dir(&registry_src) {
            let mut dirs: Vec<PathBuf> = entries
                .filter_map(Result::ok)
                .map(|entry| entry.path())
                .filter(|path| path.is_dir())
                .collect();
            dirs.sort();
            roots.extend(dirs);
        }
    }
    let vendor_dir = ws_root.join("vendor");
    if vendor_dir.is_dir() {
        roots.push(vendor_dir);
    }
    roots
}

fn cargo_home_dir() -> Option<PathBuf> {
    if let Some(home) = env::var_os("CARGO_HOME").filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home));
    }
    env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .filter(|v| !v.is_empty())
        .map(|home| PathBuf::from(home).join(".cargo"))
}

fn resolve_inventory_packages(
    ws_root: &Path,
    member_manifests: &[PathBuf],
    registry_roots: &[PathBuf],
    target_cfg: &TargetCfg,
    include_roots: &[&str],
    exclude_roots: &[&str],
) -> Result<Vec<ResolvedPackage>, Box<dyn Error>> {
    let lock_text = fs::read_to_string(ws_root.join("Cargo.lock"))?;
    let lock_graph = LockGraph::parse(&lock_text)?;
    let ws_dep_defaults = workspace_dependency_defaults(ws_root)?;

    let mut ws_manifests: HashMap<String, ManifestInfo> = HashMap::new();
    for path in member_manifests {
        let text = fs::read_to_string(path)?;
        let doc: Value = toml::from_str(&text)?;
        if let Some(name) = doc
            .get("package")
            .and_then(|p| p.get("name"))
            .and_then(Value::as_str)
        {
            ws_manifests.insert(
                name.to_string(),
                extract_manifest_info(&doc, name, "", target_cfg, Some(&ws_dep_defaults)),
            );
        }
    }

    let mut manifest_cache: HashMap<usize, Option<ManifestInfo>> = HashMap::new();
    let included = compute_closure(
        &lock_graph,
        include_roots,
        &ws_manifests,
        registry_roots,
        target_cfg,
        &mut manifest_cache,
    );
    let excluded = if exclude_roots.is_empty() {
        BTreeSet::new()
    } else {
        compute_closure(
            &lock_graph,
            exclude_roots,
            &ws_manifests,
            registry_roots,
            target_cfg,
            &mut manifest_cache,
        )
    };

    let excluded_keys: BTreeSet<(String, String)> = excluded
        .iter()
        .map(|&idx| {
            let pkg = &lock_graph.packages[idx];
            (pkg.name.clone(), pkg.version.clone())
        })
        .collect();

    let mut dedup: BTreeMap<(String, String), ResolvedPackage> = BTreeMap::new();
    for idx in included {
        let pkg = &lock_graph.packages[idx];
        if pkg.source.is_none() {
            continue;
        }
        let key = (pkg.name.clone(), pkg.version.clone());
        if excluded_keys.contains(&key) {
            continue;
        }
        let info = load_manifest_for_node(
            idx,
            &lock_graph,
            &ws_manifests,
            registry_roots,
            target_cfg,
            &mut manifest_cache,
        );
        let (license, repository) = match info {
            Some(info) => (info.license.clone(), info.repository.clone()),
            None => (
                "Unknown".to_string(),
                default_crates_io_url(&pkg.name, &pkg.version),
            ),
        };
        dedup.entry(key).or_insert(ResolvedPackage {
            name: pkg.name.clone(),
            version: pkg.version.clone(),
            license,
            repository,
        });
    }

    let mut items: Vec<ResolvedPackage> = dedup.into_values().collect();
    items.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.name.cmp(&b.name))
            .then_with(|| a.version.cmp(&b.version))
    });
    Ok(items)
}

fn compute_closure(
    lock_graph: &LockGraph,
    root_names: &[&str],
    ws_manifests: &HashMap<String, ManifestInfo>,
    registry_roots: &[PathBuf],
    target_cfg: &TargetCfg,
    manifest_cache: &mut HashMap<usize, Option<ManifestInfo>>,
) -> BTreeSet<usize> {
    let root_set: BTreeSet<&str> = root_names.iter().copied().collect();
    let mut active_nodes = BTreeSet::new();
    let mut active_features: HashMap<usize, BTreeSet<String>> = HashMap::new();
    let mut active_opt_deps: HashMap<usize, BTreeSet<String>> = HashMap::new();
    let mut dep_extra_features: HashMap<usize, HashMap<String, BTreeSet<String>>> = HashMap::new();
    let mut worklist = Vec::new();

    for (idx, pkg) in lock_graph.packages.iter().enumerate() {
        if pkg.source.is_none() && root_set.contains(pkg.name.as_str()) {
            active_nodes.insert(idx);
            if load_manifest_for_node(
                idx,
                lock_graph,
                ws_manifests,
                registry_roots,
                target_cfg,
                manifest_cache,
            )
            .is_some_and(|info| info.features.contains_key("default"))
            {
                active_features
                    .entry(idx)
                    .or_default()
                    .insert("default".to_string());
            }
            worklist.push(idx);
        }
    }

    while let Some(cur) = worklist.pop() {
        let info = load_manifest_for_node(
            cur,
            lock_graph,
            ws_manifests,
            registry_roots,
            target_cfg,
            manifest_cache,
        )
        .cloned();

        let dep_indices: Vec<usize> = lock_graph.packages[cur]
            .dependencies
            .iter()
            .filter_map(|spec| lock_graph.resolve_dep_spec(spec))
            .collect();

        let Some(info) = info else {
            for dep_idx in dep_indices {
                if active_nodes.insert(dep_idx) {
                    if load_manifest_for_node(
                        dep_idx,
                        lock_graph,
                        ws_manifests,
                        registry_roots,
                        target_cfg,
                        manifest_cache,
                    )
                    .is_some_and(|dep_info| dep_info.features.contains_key("default"))
                    {
                        active_features
                            .entry(dep_idx)
                            .or_default()
                            .insert("default".to_string());
                    }
                    worklist.push(dep_idx);
                }
            }
            continue;
        };

        // Expand enabled features on `cur` to fixed point.
        let opt_dep_keys: BTreeSet<&str> = info
            .normal_deps
            .iter()
            .filter(|d| d.optional)
            .map(|d| d.dep_key.as_str())
            .collect();
        let mut feat_queue: Vec<String> = active_features
            .get(&cur)
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        let mut expanded_feats = BTreeSet::new();

        while let Some(feat) = feat_queue.pop() {
            if !expanded_feats.insert(feat.clone()) {
                continue;
            }
            if let Some(rhs) = info.features.get(&feat) {
                for item in rhs {
                    if let Some(dep_key) = item.strip_prefix("dep:") {
                        active_opt_deps
                            .entry(cur)
                            .or_default()
                            .insert(dep_key.to_string());
                    } else if let Some((dep_part, sub_feat)) = item.split_once('/') {
                        let (dep_key, is_weak) = match dep_part.strip_suffix('?') {
                            Some(k) => (k, true),
                            None => (dep_part, false),
                        };
                        if !is_weak && opt_dep_keys.contains(dep_key) {
                            active_opt_deps
                                .entry(cur)
                                .or_default()
                                .insert(dep_key.to_string());
                        }
                        dep_extra_features
                            .entry(cur)
                            .or_default()
                            .entry(dep_key.to_string())
                            .or_default()
                            .insert(sub_feat.to_string());
                    } else {
                        if info.features.contains_key(item)
                            && active_features.entry(cur).or_default().insert(item.clone())
                        {
                            feat_queue.push(item.clone());
                        }
                        if opt_dep_keys.contains(item.as_str()) {
                            active_opt_deps.entry(cur).or_default().insert(item.clone());
                        }
                    }
                }
            } else if opt_dep_keys.contains(feat.as_str()) {
                active_opt_deps.entry(cur).or_default().insert(feat);
            }
        }

        let mut name_counts: HashMap<&str, usize> = HashMap::new();
        for &dep_idx in &dep_indices {
            *name_counts
                .entry(lock_graph.packages[dep_idx].name.as_str())
                .or_insert(0) += 1;
        }

        let cur_opt_deps = active_opt_deps.get(&cur);
        let cur_extra_feats = dep_extra_features.get(&cur);

        for dep_spec in &info.normal_deps {
            if dep_spec.optional && !cur_opt_deps.is_some_and(|set| set.contains(&dep_spec.dep_key))
            {
                continue;
            }

            let matching_dep_indices: Vec<usize> = dep_indices
                .iter()
                .copied()
                .filter(|&dep_idx| {
                    let dep_pkg = &lock_graph.packages[dep_idx];
                    if dep_pkg.name != dep_spec.pkg_name {
                        return false;
                    }
                    if name_counts.get(dep_pkg.name.as_str()).copied().unwrap_or(0) <= 1 {
                        true
                    } else {
                        dep_spec
                            .version_req
                            .as_deref()
                            .is_none_or(|req| version_matches_req(&dep_pkg.version, req))
                    }
                })
                .collect();

            for dep_idx in matching_dep_indices {
                let mut changed = active_nodes.insert(dep_idx);

                let dep_has_default = load_manifest_for_node(
                    dep_idx,
                    lock_graph,
                    ws_manifests,
                    registry_roots,
                    target_cfg,
                    manifest_cache,
                )
                .is_some_and(|dep_info| dep_info.features.contains_key("default"));

                let dep_feats = active_features.entry(dep_idx).or_default();
                if dep_spec.default_features && dep_has_default {
                    changed |= dep_feats.insert("default".to_string());
                }
                for f in &dep_spec.features {
                    changed |= dep_feats.insert(f.clone());
                }
                if let Some(extra) = cur_extra_feats.and_then(|m| m.get(&dep_spec.dep_key)) {
                    for f in extra {
                        changed |= dep_feats.insert(f.clone());
                    }
                }

                if changed {
                    worklist.push(dep_idx);
                }
            }
        }
    }

    active_nodes
}

fn load_manifest_for_node<'a>(
    idx: usize,
    lock_graph: &LockGraph,
    ws_manifests: &HashMap<String, ManifestInfo>,
    registry_roots: &[PathBuf],
    target_cfg: &TargetCfg,
    cache: &'a mut HashMap<usize, Option<ManifestInfo>>,
) -> Option<&'a ManifestInfo> {
    cache
        .entry(idx)
        .or_insert_with(|| {
            let pkg = &lock_graph.packages[idx];
            if pkg.source.is_none() {
                return ws_manifests.get(&pkg.name).cloned();
            }
            let manifest_path = find_external_manifest(&pkg.name, &pkg.version, registry_roots)?;
            let text = fs::read_to_string(manifest_path).ok()?;
            let doc: Value = toml::from_str(&text).ok()?;
            Some(extract_manifest_info(
                &doc,
                &pkg.name,
                &pkg.version,
                target_cfg,
                None,
            ))
        })
        .as_ref()
}

fn find_external_manifest(
    name: &str,
    version: &str,
    registry_roots: &[PathBuf],
) -> Option<PathBuf> {
    let dir_name = format!("{name}-{version}");
    for root in registry_roots {
        let candidate = root.join(&dir_name).join("Cargo.toml");
        if candidate.is_file() {
            return Some(candidate);
        }
        let unversioned = root.join(name).join("Cargo.toml");
        if unversioned.is_file() {
            return Some(unversioned);
        }
    }
    None
}

fn extract_manifest_info(
    doc: &Value,
    name: &str,
    version: &str,
    target_cfg: &TargetCfg,
    ws_dep_defaults: Option<&HashMap<String, WorkspaceDepDefaults>>,
) -> ManifestInfo {
    let package = doc.get("package").and_then(Value::as_table);

    let license = package
        .and_then(|p| p.get("license"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(normalize_spdx_license)
        .unwrap_or_else(|| "Unknown".to_string());

    let repository = package
        .and_then(|p| p.get("repository"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            package
                .and_then(|p| p.get("homepage"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .map(ToOwned::to_owned)
        .unwrap_or_else(|| default_crates_io_url(name, version));

    let mut normal_deps = Vec::new();
    if let Some(deps) = doc.get("dependencies").and_then(Value::as_table) {
        collect_dependency_table(deps, ws_dep_defaults, &mut normal_deps);
    }
    if let Some(targets) = doc.get("target").and_then(Value::as_table) {
        for (spec, table) in targets {
            if !target_cfg.matches_target_spec(spec) {
                continue;
            }
            if let Some(deps) = table.get("dependencies").and_then(Value::as_table) {
                collect_dependency_table(deps, ws_dep_defaults, &mut normal_deps);
            }
        }
    }

    let mut features = HashMap::new();
    if let Some(feat_table) = doc.get("features").and_then(Value::as_table) {
        for (feat_name, val) in feat_table {
            features.insert(feat_name.clone(), extract_string_array(Some(val)));
        }
    }

    ManifestInfo {
        license,
        repository,
        normal_deps,
        features,
    }
}

fn collect_dependency_table(
    deps: &toml::map::Map<String, Value>,
    ws_dep_defaults: Option<&HashMap<String, WorkspaceDepDefaults>>,
    out: &mut Vec<DepSpec>,
) {
    for (key, value) in deps {
        let spec = match value {
            Value::String(ver) => DepSpec {
                dep_key: key.clone(),
                pkg_name: key.clone(),
                version_req: Some(ver.clone()),
                optional: false,
                default_features: true,
                features: Vec::new(),
            },
            Value::Table(tbl) => {
                let is_workspace = tbl
                    .get("workspace")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let ws_def = if is_workspace {
                    ws_dep_defaults.and_then(|m| m.get(key))
                } else {
                    None
                };
                let pkg_name = tbl
                    .get("package")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .or_else(|| ws_def.map(|d| d.pkg_name.clone()))
                    .unwrap_or_else(|| key.clone());
                let version_req = tbl
                    .get("version")
                    .and_then(Value::as_str)
                    .map(ToOwned::to_owned)
                    .or_else(|| ws_def.and_then(|d| d.version_req.clone()));
                let optional = tbl
                    .get("optional")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let default_features = tbl
                    .get("default-features")
                    .or_else(|| tbl.get("default_features"))
                    .and_then(Value::as_bool)
                    .unwrap_or_else(|| ws_def.is_none_or(|d| d.default_features));
                let mut features = ws_def.map(|d| d.features.clone()).unwrap_or_default();
                features.extend(extract_string_array(tbl.get("features")));
                DepSpec {
                    dep_key: key.clone(),
                    pkg_name,
                    version_req,
                    optional,
                    default_features,
                    features,
                }
            }
            _ => continue,
        };
        out.push(spec);
    }
}

fn extract_string_array(val: Option<&Value>) -> Vec<String> {
    val.and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(ToOwned::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

/// Lightweight Cargo semver requirement check used only when a single package has multiple
/// resolved versions of the same dependency in `Cargo.lock` (e.g. normal vs build-dependency).
fn version_matches_req(version: &str, req: &str) -> bool {
    let Some(ver) = parse_semver_triplet(version) else {
        return true;
    };
    req.split(',').all(|clause| {
        let clause = clause.trim();
        if clause.is_empty() || clause == "*" {
            return true;
        }
        if let Some(rest) = clause.strip_prefix(">=") {
            return parse_semver_prefix(rest).is_none_or(|(r, _)| ver >= r);
        }
        if let Some(rest) = clause.strip_prefix("<=") {
            return parse_semver_prefix(rest).is_none_or(|(r, _)| ver <= r);
        }
        if let Some(rest) = clause.strip_prefix('>') {
            return parse_semver_prefix(rest).is_none_or(|(r, _)| ver > r);
        }
        if let Some(rest) = clause.strip_prefix('<') {
            return parse_semver_prefix(rest).is_none_or(|(r, _)| ver < r);
        }
        if let Some(rest) = clause.strip_prefix('=') {
            return parse_semver_prefix(rest).is_none_or(|(r, parts)| match parts {
                1 => ver.0 == r.0,
                2 => ver.0 == r.0 && ver.1 == r.1,
                _ => ver == r,
            });
        }
        if let Some(rest) = clause.strip_prefix('~') {
            return parse_semver_prefix(rest).is_none_or(|(r, parts)| match parts {
                1 => ver.0 == r.0 && ver >= r,
                _ => ver.0 == r.0 && ver.1 == r.1 && ver >= r,
            });
        }
        let rest = clause.strip_prefix('^').unwrap_or(clause);
        parse_semver_prefix(rest).is_none_or(|(r, parts)| {
            if ver < r {
                return false;
            }
            if r.0 > 0 {
                ver.0 == r.0
            } else if r.1 > 0 || parts >= 2 {
                ver.0 == 0 && ver.1 == r.1
            } else {
                ver.0 == 0 && ver.1 == 0 && ver.2 == r.2
            }
        })
    })
}

fn parse_semver_triplet(version: &str) -> Option<(u64, u64, u64)> {
    let core = version.split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn parse_semver_prefix(req: &str) -> Option<((u64, u64, u64), usize)> {
    let core = req.trim().split(['-', '+']).next()?;
    let raw: Vec<&str> = core
        .split('.')
        .filter(|s| !s.is_empty() && *s != "*")
        .collect();
    if raw.is_empty() {
        return None;
    }
    let major = raw[0].parse().ok()?;
    let minor = raw.get(1).map(|s| s.parse().ok()).unwrap_or(Some(0))?;
    let patch = raw.get(2).map(|s| s.parse().ok()).unwrap_or(Some(0))?;
    Some(((major, minor, patch), raw.len()))
}

fn normalize_spdx_license(raw: &str) -> String {
    if !raw.contains('/') {
        return raw.to_string();
    }
    raw.split('/')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" OR ")
}

fn default_crates_io_url(name: &str, version: &str) -> String {
    format!("https://crates.io/crates/{name}/{version}")
}

fn format_inventory_source(
    const_name: &str,
    package_type: &str,
    packages: &[ResolvedPackage],
) -> String {
    let mut out = String::from(
        "// @generated by weather-build-support at build time — DO NOT EDIT MANUALLY.\n\n",
    );
    let _ = writeln!(out, "pub(super) const {const_name}: &[{package_type}] = &[");
    for pkg in packages {
        let _ = writeln!(
            out,
            "    {package_type} {{\n        name: {:?},\n        version: {:?},\n        license: {:?},\n        repository: {:?},\n    }},",
            pkg.name, pkg.version, pkg.license, pkg.repository
        );
    }
    out.push_str("];\n");
    out
}

fn write_if_changed(path: &Path, content: &str) -> Result<(), Box<dyn Error>> {
    if let Ok(existing) = fs::read_to_string(path)
        && existing == content
    {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, content)?;
    Ok(())
}

fn emit_version(variable: &str, version: &str) {
    println!("cargo:rustc-env={variable}={version}");
}

fn workspace_root(directory: &Path) -> Option<PathBuf> {
    git_text(directory, &["rev-parse", "--show-toplevel"]).map(PathBuf::from)
}

fn emit_git_inputs(root: &Path) {
    for spec in ["HEAD", "index", "packed-refs"] {
        if let Some(path) = git_path(root, spec)
            && path.exists()
        {
            emit_path(&path);
        }
    }
    if let Some(reference) = git_text(root, &["symbolic-ref", "-q", "HEAD"])
        && let Some(path) = git_path(root, &reference)
        && path.exists()
    {
        emit_path(&path);
    }

    let Some(output) = git_output(root, &["ls-files", "-z"]) else {
        return;
    };
    if !output.status.success() {
        return;
    }
    for path in output.stdout.split(|byte| *byte == 0) {
        if path.is_empty() {
            continue;
        }
        if let Ok(path) = std::str::from_utf8(path) {
            emit_path(&root.join(path));
        }
    }
}

fn emit_path(path: &Path) {
    println!("cargo:rerun-if-changed={}", path.display());
}

fn git_path(root: &Path, spec: &str) -> Option<PathBuf> {
    let path = git_text(
        root,
        &["rev-parse", "--path-format=absolute", "--git-path", spec],
    )
    .or_else(|| git_text(root, &["rev-parse", "--git-path", spec]))?;
    let path = PathBuf::from(path);
    Some(if path.is_absolute() {
        path
    } else {
        root.join(path)
    })
}

fn git_version(root: &Path) -> Option<String> {
    let hash = git_text(root, &["rev-parse", "--short=8", "HEAD"])?;
    let status = git_output(root, &["status", "--porcelain=v1", "--untracked-files=no"])?;
    if !status.status.success() {
        return None;
    }
    Some(decorate_version(&hash, !status.stdout.is_empty()))
}

fn decorate_version(hash: &str, dirty: bool) -> String {
    if dirty {
        format!("{hash}-dirty")
    } else {
        hash.to_string()
    }
}

fn git_text(root: &Path, args: &[&str]) -> Option<String> {
    let output = git_output(root, args)?;
    if !output.status.success() {
        return None;
    }
    let value = String::from_utf8(output.stdout).ok()?;
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

fn git_output(root: &Path, args: &[&str]) -> Option<Output> {
    Command::new("git")
        .current_dir(root)
        .env("GIT_OPTIONAL_LOCKS", "0")
        .args(args)
        .output()
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_target_cfg(target: &str, pairs: &[(&str, &[&str])]) -> TargetCfg {
        let mut values = BTreeMap::new();
        for (k, vs) in pairs {
            values.insert(
                (*k).to_string(),
                vs.iter().map(|v| (*v).to_string()).collect(),
            );
        }
        TargetCfg {
            target: target.to_string(),
            values,
        }
    }

    #[test]
    fn dirty_suffix_is_stable() {
        assert_eq!(decorate_version("0123abcd", false), "0123abcd");
        assert_eq!(decorate_version("0123abcd", true), "0123abcd-dirty");
    }

    #[test]
    fn cfg_evaluator_handles_nested_predicates_and_empty_values() {
        let mac = sample_target_cfg(
            "aarch64-apple-darwin",
            &[
                ("unix", &[""]),
                ("target_family", &["unix"]),
                ("target_os", &["macos"]),
                ("target_arch", &["aarch64"]),
                ("target_vendor", &["apple"]),
                ("target_env", &[""]),
                ("target_endian", &["little"]),
                ("target_pointer_width", &["64"]),
            ],
        );

        assert!(mac.matches_target_spec("aarch64-apple-darwin"));
        assert!(!mac.matches_target_spec("x86_64-unknown-linux-gnu"));
        assert!(mac.matches_target_spec("cfg(unix)"));
        assert!(!mac.matches_target_spec("cfg(windows)"));
        assert!(mac.matches_target_spec("cfg(not(windows))"));
        assert!(mac.matches_target_spec(r#"cfg(target_env = "")"#));
        assert!(!mac.matches_target_spec(r#"cfg(target_env = "gnu")"#));
        assert!(mac.matches_target_spec(
            r#"cfg(all(target_arch = "aarch64", target_vendor = "apple", any(target_os = "macos", target_os = "ios")))"#
        ));
        assert!(!mac.matches_target_spec(
            r#"cfg(all(unix, not(any(target_os = "macos", target_os = "android"))))"#
        ));
        assert!(!mac.matches_target_spec("cfg(any())"));
        assert!(mac.matches_target_spec("cfg(all())"));
        assert!(mac.matches_target_spec("cfg(not(miri))"));
    }

    #[test]
    fn semver_req_matcher_disambiguates_versions() {
        assert!(version_matches_req("0.14.5", "0.14"));
        assert!(!version_matches_req("0.15.2", "0.14"));
        assert!(version_matches_req("1.2.3", "^1.0"));
        assert!(!version_matches_req("2.0.0", "^1.0"));
        assert!(version_matches_req("0.30.1", "~0.30.0"));
        assert!(!version_matches_req("0.31.0", "~0.30.0"));
        assert!(version_matches_req("0.10.0", "=0.10.0"));
        assert!(!version_matches_req("0.10.1", "=0.10.0"));
        assert!(version_matches_req("1.5.0", ">=1.2, <2.0"));
        assert!(!version_matches_req("2.0.0", ">=1.2, <2.0"));
    }

    #[test]
    fn workspace_inventories_are_populated_disjoint_and_scoped() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let ws_root = find_workspace_root(&manifest_dir).expect("workspace root");
        let member_manifests = workspace_member_manifests(&ws_root).expect("member manifests");
        let registry_roots = discover_registry_source_roots(&ws_root);

        let cfg = target_cfg_from_rustc_host();
        let core = resolve_inventory_packages(
            &ws_root,
            &member_manifests,
            &registry_roots,
            &cfg,
            CORE_ROOTS,
            &[],
        )
        .expect("core inventory");
        let tui = resolve_inventory_packages(
            &ws_root,
            &member_manifests,
            &registry_roots,
            &cfg,
            TUI_ROOTS,
            CORE_ROOTS,
        )
        .expect("tui inventory");
        let gpui = resolve_inventory_packages(
            &ws_root,
            &member_manifests,
            &registry_roots,
            &cfg,
            GPUI_ROOTS,
            CORE_ROOTS,
        )
        .expect("gpui inventory");

        assert!(core.iter().any(|p| p.name == "tokio"));
        assert!(core.iter().any(|p| p.name == "rusqlite"));
        assert!(tui.iter().any(|p| p.name == "ratatui"));
        assert!(tui.iter().any(|p| p.name == "crossterm"));
        assert!(gpui.iter().any(|p| p.name == "gpui-kit"));
        assert!(gpui.iter().any(|p| p.name == "gpui-pre"));

        assert!(!core.iter().any(|p| p.name.starts_with("gpui")));
        assert!(!tui.iter().any(|p| p.name.starts_with("gpui")));
        assert!(!gpui.iter().any(|p| p.name == "ratatui"));

        let core_keys: BTreeSet<(&str, &str)> = core
            .iter()
            .map(|p| (p.name.as_str(), p.version.as_str()))
            .collect();
        for pkg in tui.iter().chain(gpui.iter()) {
            assert!(
                !core_keys.contains(&(pkg.name.as_str(), pkg.version.as_str())),
                "duplicate package {}@{} across layers",
                pkg.name,
                pkg.version
            );
        }
    }

    fn target_cfg_from_rustc_host() -> TargetCfg {
        let host = Command::new("rustc")
            .arg("-vV")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .and_then(|s| {
                s.lines()
                    .find_map(|line| line.strip_prefix("host: ").map(ToOwned::to_owned))
            })
            .unwrap_or_default();
        let cfg_out = Command::new("rustc")
            .args(["--print=cfg"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .unwrap_or_default();
        let mut values: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for line in cfg_out.lines() {
            if let Some((k, v)) = line.split_once('=') {
                let v = v.trim().trim_matches('"').to_string();
                values.entry(k.trim().to_string()).or_default().push(v);
            } else if !line.trim().is_empty() {
                values
                    .entry(line.trim().to_string())
                    .or_default()
                    .push(String::new());
            }
        }
        TargetCfg {
            target: host,
            values,
        }
    }
}
