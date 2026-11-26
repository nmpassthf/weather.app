//! Opt-in finite synthetic transport, not a service or a second history reducer.
use super::Scenario;
use crate::chart_model::Request;
use weather_schema::{DailyTemperaturePoint, GetTemperatureHistoryResponse};

type SyntheticRow = (&'static str, Option<f64>, Option<f64>);

impl Scenario {
    pub(crate) fn history_enabled(&self) -> bool {
        matches!(
            self.name.as_str(),
            "history-pagination" | "history-pagination-error"
        )
    }

    /// The existing dispatch envelope supplies all identities and page size.
    /// Initial forty rows remain the normal corpus (2026-06-17..2026-07-26).
    /// Each page includes one boundary overlap; 06-12 is a raw missing row.
    /// Exhaustion is a finite dataset fact, not an eligible-row/progress heuristic.
    pub(crate) fn history_page(
        &self,
        request: &Request,
        uuid: Option<&str>,
        size: u32,
    ) -> Result<GetTemperatureHistoryResponse, String> {
        if !self.history_enabled()
            || self.normal["snapshot"]["station"]["name"].as_str() != Some(&request.station)
            || self.normal["snapshot"]["station"]["unified_uuid"].as_str() != uuid
            || size != 31
        {
            return Err("FIXTURE · 不支持的历史请求；未连接生产服务".into());
        }
        // Exactly the second eligible dispatch fails, once per history generation.
        // History::begin owns the serial; no timer or automatic retry advances it.
        if self.name == "history-pagination-error"
            && request.id == 2
            && request.before.as_deref() == Some("2026-06-14")
        {
            return Err("FIXTURE · 合成分页失败；请显式重试历史".into());
        }
        let (rows, next, more): (&[SyntheticRow], &str, bool) = match request.before.as_deref() {
            Some("2026-06-17") => (
                &[
                    ("2026-06-14", Some(28.), Some(18.)),
                    ("2026-06-15", Some(29.), Some(19.)),
                    ("2026-06-16", Some(30.), Some(20.)),
                    ("2026-06-17", Some(35.), None),
                ],
                "2026-06-14",
                true,
            ),
            Some("2026-06-14") => (
                &[
                    ("2026-06-11", Some(25.), Some(15.)),
                    ("2026-06-12", None, None),
                    ("2026-06-13", Some(26.), None),
                    ("2026-06-14", None, Some(19.)),
                ],
                "2026-06-11",
                true,
            ),
            Some("2026-06-11") => (
                &[
                    ("2026-06-09", Some(23.), Some(14.)),
                    ("2026-06-10", Some(24.), Some(15.)),
                    ("2026-06-11", None, Some(16.)),
                ],
                "2026-06-09",
                false,
            ),
            _ => return Err("FIXTURE · 未知历史游标；未伪造空页或耗尽".into()),
        };
        Ok(GetTemperatureHistoryResponse {
            points: rows
                .iter()
                .map(
                    |&(date, max_temperature, min_temperature)| DailyTemperaturePoint {
                        date: date.into(),
                        max_temperature,
                        min_temperature,
                        forecast: false,
                    },
                )
                .collect(),
            next_before_date: Some(next.into()),
            has_more_history: more,
        })
    }
}
