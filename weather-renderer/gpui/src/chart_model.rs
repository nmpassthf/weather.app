//! Pure chart state. Original observations and interpolated geometry never share storage.
use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};
use weather_gui_core::presentation::{
    TemperatureHistoryRow, TemperaturePlotSample, recent_temperature_history_rows,
    savitzky_golay_temperature_plot_samples,
};
use weather_schema::{DailyTemperaturePoint, GetTemperatureHistoryResponse, PassedWeatherChart};

#[derive(Clone)]
pub(crate) struct Observation(pub PassedWeatherChart);
impl TemperatureHistoryRow for Observation {
    fn observation_time(&self) -> Option<&str> {
        self.0.time.as_deref()
    }
    fn temperature(&self) -> Option<f64> {
        self.0.temperature
    }
}
pub(crate) fn recent(
    rows: &[PassedWeatherChart],
) -> (Vec<Observation>, Vec<TemperaturePlotSample>) {
    let rows = recent_temperature_history_rows(
        &rows.iter().cloned().map(Observation).collect::<Vec<_>>(),
        None,
    );
    let values: Vec<_> = rows.iter().filter_map(|r| r.0.temperature).collect();
    let geometry = savitzky_golay_temperature_plot_samples(&values, None).unwrap_or_default();
    (rows, geometry)
}
fn finite(value: Option<f64>) -> Option<f64> {
    value.filter(|v| v.is_finite())
}
pub(crate) fn valid_date(date: &str) -> bool {
    chrono::NaiveDate::parse_from_str(date, "%Y-%m-%d").is_ok() && date.len() == 10
}
/// Legacy merge: incoming nonmissing fields win; forecast is sticky; date ascending.
pub(crate) fn merge(
    current: &[DailyTemperaturePoint],
    incoming: Vec<DailyTemperaturePoint>,
) -> Vec<DailyTemperaturePoint> {
    let mut points: BTreeMap<String, DailyTemperaturePoint> = BTreeMap::new();
    for mut p in current.iter().cloned().chain(incoming) {
        if !valid_date(&p.date) {
            continue;
        }
        p.max_temperature = finite(p.max_temperature);
        p.min_temperature = finite(p.min_temperature);
        if let Some(old) = points.get(&p.date) {
            p.max_temperature = p.max_temperature.or(old.max_temperature);
            p.min_temperature = p.min_temperature.or(old.min_temperature);
            p.forecast |= old.forecast;
        }
        points.insert(p.date.clone(), p);
    }
    points.into_values().collect()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Request {
    pub station: String,
    pub generation: u64,
    pub id: u64,
    pub before: Option<String>,
}
#[derive(Clone, Debug, Default)]
pub(crate) struct History {
    pub station: Option<String>,
    pub generation: u64,
    pub points: Arc<Vec<DailyTemperaturePoint>>,
    pub pending: Option<Request>,
    // Last successful request, retained across pending/error publications. This
    // distinguishes an initial result from pagination even when watch coalesces.
    pub accepted_request: Option<Request>,
    pub error: Option<String>,
    pub more: bool,
    pub initialized: bool,
    pub before: Option<String>,
    serial: u64,
    seen: HashSet<String>,
}
impl History {
    pub fn reset(&mut self, station: Option<String>) {
        let generation = self.generation + 1;
        *self = Self {
            station,
            generation,
            ..Self::default()
        };
    }
    pub fn begin(&mut self) -> Option<Request> {
        if self.pending.is_some() || (self.initialized && !self.more) {
            return None;
        }
        self.serial += 1;
        let request = Request {
            station: self.station.clone()?,
            generation: self.generation,
            id: self.serial,
            before: self.before.clone(),
        };
        self.error = None;
        self.pending = Some(request.clone());
        Some(request)
    }
    pub fn complete(
        &mut self,
        request: &Request,
        result: Result<GetTemperatureHistoryResponse, String>,
    ) {
        if self.pending.as_ref() != Some(request)
            || self.station.as_ref() != Some(&request.station)
            || self.generation != request.generation
        {
            return;
        }
        self.pending = None;
        match result {
            Err(error) => self.error = Some(error),
            Ok(page) => {
                let previous_first = self.points.first().map(|p| p.date.clone());
                let empty = page.points.is_empty();
                self.points = Arc::new(merge(&self.points, page.points));
                let progressed = request.before.is_none()
                    || self.points.first().map(|p| &p.date) < previous_first.as_ref();
                let next = page.next_before_date.filter(|d| valid_date(d));
                self.more = page.has_more_history
                    && !empty
                    && progressed
                    && next.as_ref().is_some_and(|d| {
                        !self.seen.contains(d)
                            && request.before.as_ref().is_none_or(|b| d < b)
                            && self.points.first().is_some_and(|p| d <= &p.date)
                    });
                if self.more
                    && let Some(d) = &next
                {
                    self.seen.insert(d.clone());
                }
                self.before = next;
                self.initialized = true;
                self.accepted_request = Some(request.clone());
            }
        }
    }
}
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Viewport {
    pub date: Option<String>,
    pub fraction: f32,
    pub intervals: f32,
}
impl Viewport {
    pub fn start(&self, points: &[DailyTemperaturePoint]) -> f32 {
        self.date
            .as_ref()
            .and_then(|d| points.binary_search_by(|p| p.date.cmp(d)).ok())
            .unwrap_or(0) as f32
            + self.fraction
    }
    pub fn set(&mut self, points: &[DailyTemperaturePoint], start: f32) {
        if points.is_empty() {
            return;
        }
        let start = start.clamp(0., (points.len() as f32 - 1. - self.intervals).max(0.));
        self.date = Some(points[start.floor() as usize].date.clone());
        self.fraction = start.fract();
    }
    pub fn initialize(&mut self, points: &[DailyTemperaturePoint]) {
        if self.date.is_some() || points.is_empty() {
            return;
        }
        let anchor = points
            .iter()
            .position(|p| p.forecast)
            .unwrap_or(points.len() - 1);
        let start = anchor.saturating_sub(2);
        self.intervals = ((anchor + 7).min(points.len() - 1) - start).max(1) as f32;
        self.set(points, start as f32);
    }
    pub fn reveal(&mut self, points: &[DailyTemperaturePoint], index: usize) {
        let start = self.start(points);
        let index = index as f32;
        if index < start {
            self.set(points, index);
        } else if index > start + self.intervals {
            self.set(points, index - self.intervals);
        }
    }
}
pub(crate) fn key_index(key: &str, selected: Option<usize>, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let i = selected.unwrap_or(len - 1).min(len - 1);
    Some(match key {
        "left" => i.saturating_sub(1),
        "right" => (i + 1).min(len - 1),
        "home" => 0,
        "end" => len - 1,
        "enter" | "space" | " " => i,
        _ => return None,
    })
}
/// All hit testing uses logical pixels (GPUI already applies device scale).
pub(crate) fn hit(x: f32, width: f32, start: f32, intervals: f32, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(
        (start + ((x - 30.) / (width - 60.).max(1.)) * intervals)
            .round()
            .clamp(0., (len - 1) as f32) as usize,
    )
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Extent {
    pub min: f64,
    pub max: f64,
}
impl Extent {
    pub fn from_values(values: impl Iterator<Item = f64>) -> Option<Self> {
        let mut values = values.filter(|v| v.is_finite());
        let first = values.next()?;
        Some(values.fold(
            Self {
                min: first,
                max: first,
            },
            |e, v| Self {
                min: e.min.min(v),
                max: e.max.max(v),
            },
        ))
    }
}
#[derive(Clone, Copy, Debug)]
pub(crate) struct TouchInspection {
    pub origin: (f32, f32),
    pub last: (f32, f32),
    pub active: bool,
    pub cancelled: bool,
}
impl TouchInspection {
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            origin: (x, y),
            last: (x, y),
            active: false,
            cancelled: false,
        }
    }
    pub fn moved(&mut self, x: f32, y: f32) -> f32 {
        let delta = x - self.last.0;
        self.last = (x, y);
        if !self.active && (x - self.origin.0).hypot(y - self.origin.1) > MOVE_TOLERANCE {
            self.cancelled = true;
        }
        delta
    }
    pub fn activate(&mut self) -> bool {
        if self.cancelled {
            false
        } else {
            self.active = true;
            true
        }
    }
}
pub(crate) const LONG_PRESS_MS: u64 = 420;
pub(crate) const MOVE_TOLERANCE: f32 = 10.;
#[cfg(test)]
mod tests;
