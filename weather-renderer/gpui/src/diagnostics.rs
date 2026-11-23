//! Bounded, local task observations and an explicit, allowlisted diagnostic export.
use crate::runtime_bridge::{DisplayState, redacted_config};
pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum TaskState {
    #[default]
    NotStarted,
    Running,
    Completed,
    Failed,
    Cancelling,
    Cancelled,
}
#[derive(Clone, Copy)]
pub(crate) enum TaskKind {
    Read,
    Image,
    History,
    Search,
    Mutation,
    Diagnostics,
    Summaries,
    Preferences,
    Cleanup,
}
const KINDS: [(TaskKind, &str); 9] = [
    (TaskKind::Read, "bootstrap_weather_reconnect"),
    (TaskKind::Image, "image"),
    (TaskKind::History, "history"),
    (TaskKind::Search, "search"),
    (TaskKind::Mutation, "mutation"),
    (TaskKind::Diagnostics, "diagnostics"),
    (TaskKind::Summaries, "summaries"),
    (TaskKind::Preferences, "preferences"),
    (TaskKind::Cleanup, "owned_cleanup"),
];
#[derive(Clone, Debug, Default)]
pub(crate) struct Tasks([TaskState; 9]);
impl Tasks {
    pub fn set(&mut self, kind: TaskKind, state: TaskState) {
        self.0[kind as usize] = state;
    }
    pub fn get(&self, kind: TaskKind) -> TaskState {
        self.0[kind as usize]
    }
    // The seven independently owned production job slots, in declaration order above.
    pub fn sync_active(&mut self, active: [bool; 7]) {
        for (state, active) in self.0.iter_mut().zip(active) {
            if active {
                *state = TaskState::Running;
            } else if *state == TaskState::Running {
                *state = TaskState::Cancelled;
            }
        }
    }
    pub fn closing(&mut self) {
        for (kind, _) in KINDS {
            if !matches!(kind, TaskKind::Mutation) && self.get(kind) == TaskState::Running {
                self.set(kind, TaskState::Cancelling);
            }
        }
    }
    pub fn cancelled(&mut self) {
        for state in &mut self.0 {
            if *state == TaskState::Cancelling {
                *state = TaskState::Cancelled;
            }
        }
    }
    pub fn lines(&self) -> Vec<String> {
        KINDS
            .iter()
            .map(|(kind, name)| format!("{name}: {:?}", self.get(*kind)))
            .collect()
    }
}
// Engine-supplied strings are untrusted. Only numeric dotted version identifiers
// are exported; arbitrary suffixes, paths and credentials never enter the payload.
fn version(value: &str) -> &str {
    if !value.is_empty()
        && value.len() <= 32
        && value
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
    {
        value
    } else {
        "[已脱敏]"
    }
}
pub(crate) fn copy_payload(state: &DisplayState) -> String {
    let mut fields = toml::Table::new();
    fields.insert("app_version".into(), APP_VERSION.into());
    fields.insert(
        "source".into(),
        if state.fixture {
            "FIXTURE: synthetic; no production connection"
        } else {
            "production bridge"
        }
        .into(),
    );
    fields.insert("lifecycle".into(), format!("{:?}", state.phase).into());
    fields.insert(
        "connection".into(),
        match state.connection.as_str() {
            _ if state.fixture => "fixture: no production connection",
            "connected" => "connected",
            "connecting" => "connecting",
            "failed" => "failed",
            _ => "not reported",
        }
        .into(),
    );
    fields.insert(
        "engine_status_received".into(),
        (!state.fixture && state.status.is_some()).into(),
    );
    fields.insert(
        "engine_ready".into(),
        (!state.fixture && state.ready).into(),
    );
    if !state.fixture
        && let Some(status) = &state.status
    {
        fields.insert(
            "engine_version".into(),
            version(&status.engine_version).into(),
        );
        fields.insert(
            "schema_version".into(),
            version(&status.schema_version).into(),
        );
    }
    for (name, present) in [
        ("request_error_present", state.error.is_some()),
        ("mutation_error_present", state.mutation_error.is_some()),
        (
            "preferences_error_present",
            state.preference_error.is_some(),
        ),
        ("history_error_present", state.history.error.is_some()),
        ("image_error_present", state.image.error.is_some()),
    ] {
        fields.insert(name.into(), present.into());
    }
    if !state.fixture {
        let tasks = KINDS
            .iter()
            .map(|(kind, name)| {
                (
                    name.to_string(),
                    format!("{:?}", state.tasks.get(*kind)).into(),
                )
            })
            .collect();
        fields.insert("tasks".into(), toml::Value::Table(tasks));
    }
    // Reuse configuration's structural sanitizer over the WHOLE composed payload.
    // No station, query, raw errors/logs/config, endpoint or OS path is collected.
    redacted_config(&toml::to_string(&fields).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn diagnostic_payload_omits_untrusted_fields_and_scrubs_versions() {
        let secret = "token=secret password=credential https://private.example /Users/private/data C:\\Users\\private";
        let mut state = DisplayState {
            error: Some(secret.into()),
            mutation_error: Some(secret.into()),
            preference_error: Some(secret.into()),
            connection: secret.into(),
            station: Some(secret.into()),
            query: secret.into(),
            config_text: secret.into(),
            logs: vec![secret.into()],
            status: Some(weather_schema::EngineStatus {
                engine_version: secret.into(),
                schema_version: secret.into(),
                mode: secret.into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        state.history.error = Some(secret.into());
        state.image.error = Some(secret.into());
        let payload = copy_payload(&state);
        assert!(payload.contains(APP_VERSION));
        assert!(payload.contains("request_error_present = true"));
        for forbidden in [
            "secret",
            "credential",
            "private",
            "Users",
            "https:",
            "token=",
        ] {
            assert!(!payload.contains(forbidden), "{payload}");
        }
        state.status.as_mut().unwrap().engine_version = "1.2.3".into();
        state.status.as_mut().unwrap().schema_version = "2".into();
        let payload = copy_payload(&state);
        assert!(payload.contains("engine_version = \"1.2.3\""));
        assert!(payload.contains("schema_version = \"2\""));
        state.fixture = true;
        state.ready = true;
        let payload = copy_payload(&state);
        assert!(payload.contains("FIXTURE"));
        assert!(payload.contains("engine_ready = false"));
        assert!(payload.contains("engine_status_received = false"));
        assert!(!payload.contains("[tasks]"));
    }
    #[test]
    fn config_scrubs_credentials_and_absolute_paths() {
        let payload = redacted_config(
            "token='secret'\npassword='secret'\ncredentials='secret'\npath='/Users/private'\nnotes='C:\\Users\\private'\nother=['/home/private','https://private.example']\nconfig_version=2",
        );
        assert!(!payload.contains("secret"));
        assert!(!payload.contains("private"));
        assert!(payload.contains("config_version = 2"));
    }
}
