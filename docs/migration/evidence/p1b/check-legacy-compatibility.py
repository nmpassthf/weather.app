#!/usr/bin/env python3
"""Compare the extracted API with the fixed pre-extraction implementation."""
import json
from pathlib import Path
import subprocess
import tempfile

ROOT = Path(__file__).resolve().parents[4]
BASELINE = "5c138814d2be4c405bf861c01e574c41b19c2e12"
TEST_DIR = ROOT / "weather-renderer/gui-core/tests"
HARNESS = TEST_DIR / "__p1b_legacy_compatibility.rs"
BODY = r'''
use std::collections::HashSet;
use weather_gui_core::{GuiConfigStore, GuiWeatherCache};
use weather_schema::{ObservedWeather, StationRef, WeatherSnapshot};

#[test]
fn legacy_compatibility_config_alternates_writers() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("weather-gui.toml");
    let mut old = legacy_config::GuiConfigStore::open(path.clone());
    let old_payload = old.set_debug(true).unwrap();
    let mut new = GuiConfigStore::open(path.clone());
    assert!(new.debug_for_launch());
    assert_eq!(toml::to_string(&old_payload).unwrap(), toml::to_string(&new.payload().unwrap()).unwrap());
    new.set_debug(false).unwrap();
    let mut old = legacy_config::GuiConfigStore::open(path.clone());
    assert!(!old.debug_for_launch());
    old.set_debug(true).unwrap();
    assert!(GuiConfigStore::open(path).debug_for_launch());
}

fn snapshot(info: &str) -> WeatherSnapshot {
    WeatherSnapshot {
        station: Some(StationRef { name: "北京-北京市".to_string(), ..Default::default() }),
        real: Some(ObservedWeather { info: Some(info.to_string()), ..Default::default() }),
        ..Default::default()
    }
}

#[tokio::test]
async fn legacy_compatibility_cache_alternates_writers() {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("weather-gui.db");
    let old = legacy_cache::GuiWeatherCache::new(path.clone());
    let new = GuiWeatherCache::new(path.clone());
    let names = HashSet::from(["北京-北京市".to_string()]);
    assert!(old.store(snapshot("晴")).await.unwrap());
    let first = new.load_today(names.clone()).await.unwrap();
    assert_eq!(first.len(), 1);
    assert!(first[0].stale);
    assert_eq!(first[0].real.as_ref().unwrap().info.as_deref(), Some("晴"));
    assert!(new.store(snapshot("雨")).await.unwrap());
    let second = old.load_today(names.clone()).await.unwrap();
    assert_eq!(second.len(), 1);
    assert_eq!(second[0].real.as_ref().unwrap().info.as_deref(), Some("雨"));
    assert!(old.store(snapshot("雪")).await.unwrap());
    let third = new.load_today(names).await.unwrap();
    assert_eq!(third[0].real.as_ref().unwrap().info.as_deref(), Some("雪"));
    let connection = rusqlite::Connection::open(path).unwrap();
    let version: i64 = connection.pragma_query_value(None, "user_version", |row| row.get(0)).unwrap();
    assert_eq!(version, 1);
}
'''

if HARNESS.exists():
    raise SystemExit(f"refusing to overwrite {HARNESS}")
with tempfile.TemporaryDirectory(prefix="weather-p1b-legacy-") as scratch:
    declarations = []
    for module in ("config", "cache"):
        source = subprocess.check_output([
            "git", "show", f"{BASELINE}:weather-renderer/gui/src-tauri/src/gui_{module}.rs"
        ], cwd=ROOT)
        target = Path(scratch) / f"legacy_{module}.rs"
        target.write_bytes(source)
        declarations.append(f"#[allow(dead_code)]\n#[path = {json.dumps(str(target))}]\nmod legacy_{module};\n")
    TEST_DIR.mkdir(exist_ok=True)
    try:
        HARNESS.write_text("\n".join(declarations) + BODY)
        result = subprocess.run([
            "cargo", "test", "--locked", "-p", "weather-gui-core", "--test",
            "__p1b_legacy_compatibility", "legacy_compatibility_", "--", "--nocapture"
        ], cwd=ROOT)
    finally:
        HARNESS.unlink(missing_ok=True)
        if not any(TEST_DIR.iterdir()):
            TEST_DIR.rmdir()
raise SystemExit(result.returncode)
