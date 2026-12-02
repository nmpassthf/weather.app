//! Compile-time-only synthetic fixture corpus adapter. Never constructs a service, path, or client.
mod history;

use crate::runtime_bridge::{Command, DisplayState, Phase};
use serde_json::Value;
use weather_schema::{
    AppConfig, DailyTemperaturePoint, StationConfig, StationRef, WeatherSnapshot,
};

#[derive(Clone)]
pub struct Scenario {
    name: String,
    data: Value,
    normal: Value,
}

impl Scenario {
    pub(crate) fn load(name: &str) -> anyhow::Result<Self> {
        let corpus: Value = serde_json::from_str(include_str!("fixtures/scenarios.json"))?;
        let cases = corpus["cases"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("invalid fixture corpus"))?;
        let corpus_name = match name {
            "history-pagination" | "history-pagination-error" => "normal",
            _ => name,
        };
        let case = cases
            .iter()
            .find(|c| c["id"] == corpus_name)
            .ok_or_else(|| anyhow::anyhow!("unknown fixture `{name}`"))?;
        Ok(Self {
            name: name.into(),
            data: case["data"].clone(),
            normal: cases[0]["data"].clone(),
        })
    }

    pub(crate) fn state(&self) -> anyhow::Result<DisplayState> {
        let mut state = DisplayState {
            phase: Phase::Ready,
            fixture: true,
            connection: format!("FIXTURE · {} · 无生产连接", self.name),
            source: "本地合成夹具 · 非真实天气",
            ready: true,
            ..Default::default()
        };
        let config = self.data.get("config").unwrap_or(&self.normal["config"]);
        state.config = Some(AppConfig {
            config_version: 2,
            stations: serde_json::from_value::<Vec<StationConfig>>(config["stations"].clone())?,
            ..Default::default()
        });
        let mut snapshot = self
            .data
            .get("snapshot")
            .unwrap_or(&self.normal["snapshot"])
            .clone();
        if !snapshot.is_null() {
            snapshot["debug"] = Value::Null;
            state.weather = Some(serde_json::from_value::<WeatherSnapshot>(snapshot)?);
        }
        state.station = state
            .weather
            .as_ref()
            .and_then(|w| w.station.as_ref())
            .map(|s| s.name.clone());
        let points = self
            .data
            .get("points")
            .or_else(|| self.data.get("history"))
            .unwrap_or(&self.normal["history"]);
        state.history.points = std::sync::Arc::new(serde_json::from_value::<
            Vec<DailyTemperaturePoint>,
        >(points.clone())?);
        state.history.station = state.station.clone();
        state.history.initialized = true;
        if self.history_enabled() {
            state.history.before = state.history.points.first().map(|p| p.date.clone());
            state.history.more = true;
        }
        if self.name == "empty-stations" {
            state.history.points = Default::default();
        }
        state.error = self.data["error"].as_str().map(str::to_owned);
        if self.name == "engine-disconnected" {
            state.phase = Phase::Failed;
            state.ready = false;
            state.error = Some("模拟引擎断开 · 无生产连接；重试仅重放夹具".into());
        }
        if self.name == "corrupt-radar" {
            let radar = state
                .weather
                .as_mut()
                .and_then(|w| w.radar.as_mut())
                .expect("normal fixture radar");
            radar.image_resource_id = self.data["resource_id"].as_str().map(str::to_owned);
        }
        if let Some(snapshot) = &state.weather
            && let Some(station) = &snapshot.station
        {
            state
                .summaries
                .insert(station.name.clone(), snapshot.clone());
        }
        Ok(state)
    }

    pub(crate) fn search_delay(&self, query: &str) -> std::time::Duration {
        let millis = self.data["requests"]
            .as_array()
            .and_then(|requests| requests.iter().find(|r| r["query"] == query))
            .and_then(|r| r["delay_ms"].as_u64())
            .unwrap_or(0);
        std::time::Duration::from_millis(220 + millis)
    }

    pub(crate) fn command(&self, state: &mut DisplayState, command: Command) {
        match command {
            Command::Retry | Command::Reload | Command::Restart => {
                if let Ok(initial) = self.state() {
                    *state = initial;
                }
            }
            Command::Search(query) => {
                state.query = query;
                state.searching = false;
                let mut results = self.data["results"].as_array().cloned().unwrap_or_default();
                if let Some(pages) = self.data["pages"].as_array() {
                    results = pages
                        .iter()
                        .filter_map(Value::as_array)
                        .flatten()
                        .cloned()
                        .collect();
                }
                if results.is_empty() {
                    results.push(self.normal["snapshot"]["station"].clone());
                }
                let mut seen = std::collections::HashSet::new();
                state.search = results
                    .into_iter()
                    .filter_map(|v| serde_json::from_value::<StationRef>(v).ok())
                    .filter(|s| seen.insert(s.unified_uuid.clone()))
                    .collect();
            }
            Command::Theme(theme) => state.theme = theme,
            Command::Debug(debug) => state.debug = debug,
            Command::AnimationSpeed(speed) => state.animation_speed = speed,
            Command::InstallService => {
                state.service_notice =
                    Some("FIXTURE · 已模拟服务安装校验（未修改宿主系统服务）".into());
            }
            Command::SaveStations(stations) => {
                if let Some(config) = state.config.as_mut() {
                    config.stations = stations;
                }
            }
            Command::Image(id) => {
                state.image = Default::default();
                state.image.id = Some(id);
                state.image.error = Some(if self.name == "corrupt-radar" {
                    let hex = self.data["hex"].as_str().expect("corrupt bytes");
                    let bytes = (0..hex.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex"))
                        .collect();
                    crate::image_model::decode(weather_gui_core::ResourceBytes {
                        bytes,
                        content_type: "image/png".into(),
                    })
                    .expect_err("corrupt image")
                    .to_string()
                } else {
                    "夹具不下载生产图片".into()
                });
            }
            Command::CloseImage => state.image = Default::default(),
            Command::ClearSelection => {
                state.station = None;
                state.weather = None;
            }
            Command::Stop => {
                state.ready = false;
                state.connection = "FIXTURE · 已模拟停止".into();
            }
            Command::Diagnostics => state
                .logs
                .push("FIXTURE · 所有操作仅在内存中；不打开配置、cache、DB或引擎".into()),
            Command::History => {}
            Command::Hidden(names) => {
                state.hidden = names;
            }
            Command::Select(station) => self.select(state, Some(&station)),
            Command::RestoreSelection(station) => self.select(state, station.as_deref()),
        }
    }

    fn select(&self, state: &mut DisplayState, station: Option<&str>) {
        let unchanged = station.is_some()
            && station == state.station.as_deref()
            && state
                .weather
                .as_ref()
                .and_then(|w| w.station.as_ref())
                .is_some_and(|s| Some(s.name.as_str()) == station);
        if !unchanged {
            state.error = Some("夹具仅展示所选场景快照，不查询其他站点".into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_summaries_contain_only_the_embedded_selected_snapshot() {
        for case in ["normal", "all-missing", "empty-stations", "corrupt-radar"] {
            let state = Scenario::load(case).unwrap().state().unwrap();
            if let Some(snapshot) = &state.weather {
                let station = snapshot.station.as_ref().unwrap();
                assert_eq!(state.summaries.len(), 1, "{case}");
                assert_eq!(state.summaries.get(&station.name), Some(snapshot), "{case}");
                for configured in &state.config.as_ref().unwrap().stations {
                    if configured.name != station.name {
                        assert!(!state.summaries.contains_key(&configured.name), "{case}");
                    }
                }
            } else {
                assert!(state.summaries.is_empty(), "{case}");
            }
        }
    }

    #[test]
    fn fixture_current_snapshot_select_and_restore_are_idempotent() {
        for case in ["normal", "refresh-failure", "engine-disconnected"] {
            let scenario = Scenario::load(case).unwrap();
            let mut state = scenario.state().unwrap();
            let station = state.station.clone().unwrap();
            let before = format!("{state:?}");
            scenario.command(&mut state, Command::Select(station.clone()));
            assert_eq!(format!("{state:?}"), before, "{case}");
            scenario.command(&mut state, Command::RestoreSelection(Some(station)));
            assert_eq!(format!("{state:?}"), before, "{case}");
        }
    }

    #[test]
    fn fixture_unsupported_selection_still_warns_without_replacing_weather() {
        let scenario = Scenario::load("normal").unwrap();
        for command in [
            Command::Select("上海-上海市".into()),
            Command::RestoreSelection(Some("上海-上海市".into())),
            Command::RestoreSelection(None),
        ] {
            let mut state = scenario.state().unwrap();
            let before = state.clone();
            scenario.command(&mut state, command);
            assert_eq!(
                state.error.as_deref(),
                Some("夹具仅展示所选场景快照，不查询其他站点")
            );
            assert_eq!(state.station, before.station);
            assert_eq!(state.weather, before.weather);
            assert_eq!(state.summaries, before.summaries);
            assert_eq!(state.weather_event_revision, before.weather_event_revision);
            assert_eq!(state.history.points, before.history.points);
            let error = state.error.clone();
            scenario.command(&mut state, Command::Select(before.station.unwrap()));
            assert_eq!(
                state.error, error,
                "a same-station click must not clear feedback"
            );
        }
        let mut state = scenario.state().unwrap();
        let station = state.station.clone().unwrap();
        state.weather = None;
        scenario.command(&mut state, Command::Select(station));
        assert!(
            state.error.is_some(),
            "no snapshot is not an idempotent selection"
        );
    }
}
