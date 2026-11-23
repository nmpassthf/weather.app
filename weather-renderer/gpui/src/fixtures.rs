//! Compile-time-only P0 corpus adapter. Never constructs a service, path, or client.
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
        let corpus: Value =
            serde_json::from_str(include_str!("../../gpui-p0/fixtures/scenarios.json"))?;
        let cases = corpus["cases"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("invalid P0 corpus"))?;
        let case = cases
            .iter()
            .find(|c| c["id"] == name)
            .ok_or_else(|| anyhow::anyhow!("unknown P0 fixture `{name}`"))?;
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
            // P0 predates optional debug; collections must remain present for protobuf DTO serde.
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
                .expect("normal P0 radar");
            radar.image_resource_id = self.data["resource_id"].as_str().map(str::to_owned);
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
            Command::SaveStations(stations) => {
                if let Some(config) = state.config.as_mut() {
                    config.stations = stations;
                }
            }
            Command::Image(id) => {
                state.image = Default::default();
                state.image.id = Some(id);
                state.image.error = Some(if self.name == "corrupt-radar" {
                    let hex = self.data["hex"].as_str().expect("P0 corrupt bytes");
                    let bytes = (0..hex.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("P0 hex"))
                        .collect();
                    crate::image_model::decode(weather_gui_core::ResourceBytes {
                        bytes,
                        content_type: "image/png".into(),
                    })
                    .expect_err("P0 corrupt image")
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
            Command::History | Command::Hidden(_) => {}
            Command::Select(_) | Command::RestoreSelection(_) => {
                state.error = Some("夹具仅展示所选场景快照，不查询其他站点".into());
            }
        }
    }
}
