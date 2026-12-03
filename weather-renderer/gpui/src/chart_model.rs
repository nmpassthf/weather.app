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
/// Chart eligibility is derived after raw date merge; raw paging stays on History.
pub(crate) fn daily_chart_rows(points: &[DailyTemperaturePoint]) -> Vec<DailyTemperaturePoint> {
    points
        .iter()
        .filter(|p| finite(p.max_temperature).is_some() || finite(p.min_temperature).is_some())
        .cloned()
        .collect()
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
/// Daily content coordinates use a design-width floor, but scrolling, clipping
/// and reveal always use the actual physical plot width (excluding the axis).
#[derive(Clone, Copy, Debug)]
pub(crate) struct DailyMetrics {
    pub width: f32,
    pub spacing: f32,
    pub content_width: f32,
    len: usize,
}
impl DailyMetrics {
    pub fn new(width: f32, intervals: f32, len: usize) -> Self {
        let width = width.max(1.);
        let design_width = width.max(320.);
        let spacing = (design_width - 60.).max(1.) / intervals.max(1.);
        Self {
            width,
            spacing,
            content_width: design_width.max(60. + len.saturating_sub(1) as f32 * spacing),
            len,
        }
    }
    pub fn max_start(self) -> f32 {
        (self.content_width - self.width).max(0.) / self.spacing
    }
    pub fn clamp_start(self, start: f32) -> f32 {
        start.clamp(0., self.max_start())
    }
    /// Project an already extent-clamped interval into content pixels.
    pub fn scroll(self, start: f32) -> f32 {
        start * self.spacing
    }
    /// Right-anchors when zoomed out wider than the available historical span so the
    /// rightmost point stays pinned instead of leaving empty space for nonexistent future dates.
    pub fn origin_x(self) -> f32 {
        if self.len <= 1 {
            self.content_width / 2.
        } else {
            (self.content_width - 30. - (self.len - 1) as f32 * self.spacing).max(30.)
        }
    }
    pub fn content_x(self, index: f32) -> f32 {
        if self.len <= 1 {
            self.origin_x()
        } else {
            self.origin_x() + index * self.spacing
        }
    }
    pub fn x(self, index: f32, start: f32) -> f32 {
        self.content_x(index) - self.scroll(start)
    }
    pub fn pan(self, start: f32, delta: f32) -> f32 {
        if delta.is_finite() && delta != 0. {
            self.clamp_start(self.clamp_start(start) - delta / self.spacing)
        } else {
            self.clamp_start(start)
        }
    }
    pub fn reveal(self, start: f32, index: usize) -> f32 {
        let scroll = self.scroll(self.clamp_start(start));
        let x = self.content_x(index as f32);
        let next = if x < scroll + 30. {
            x - 30.
        } else if x > scroll + self.width - 30. {
            x - self.width + 30.
        } else {
            return self.clamp_start(start);
        };
        self.clamp_start(next / self.spacing)
    }
    /// Original-point inverse candidate, not the legacy SVG-wide ratio.
    /// The pointer adapter additionally rejects candidates behind the physical clip.
    pub fn hit(self, x: f32, start: f32) -> Option<usize> {
        if self.len == 0 || !x.is_finite() || x < 0. || x > self.width {
            return None;
        }
        let start = self.clamp_start(start);
        let ox = if self.len == 1 { 30. } else { self.origin_x() };
        let index = ((x + self.scroll(start) - ox) / self.spacing)
            .round()
            .clamp(0., self.len.saturating_sub(1) as f32) as usize;
        Some(index)
    }
    pub fn visible_range(self, start: f32) -> (usize, usize) {
        if self.len <= 1 {
            return (0, 0);
        }
        let scroll = self.scroll(start);
        let ox = self.origin_x();
        let end = self.len - 1;
        let first = ((scroll - ox) / self.spacing).floor().max(0.) as usize;
        let last = ((scroll + self.width - ox) / self.spacing).ceil().max(0.) as usize;
        (first.min(end), last.min(end))
    }
}
/// Maximum visible daily intervals when fully zoomed out (`365` intervals = 366 calendar days, i.e., 1 full year).
pub(crate) const MAX_DAILY_INTERVALS: f32 = 365.;

/// Existing daily zoom inputs share limits and effective-change ownership.
#[derive(Clone, Copy)]
pub(crate) enum DailyZoom {
    In,
    Out,
    Pinch(f32),
}
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Viewport {
    pub date: Option<String>,
    pub fraction: f32,
    pub intervals: f32,
    /// Only an effective user scale change overrides accepted-data defaults.
    pub explicit_zoom: bool,
    /// Whole intervals beyond the last real date, separate from the [0, 1)
    /// fraction. Narrow singleton content can scroll as far as T=1 (W=60).
    pub trailing_intervals: usize,
}
impl Viewport {
    /// Establish the initial viewport even for direct fixture publications.
    /// Only accepted identity changes recompute an established automatic span.
    /// The existing station/generation boundary also retires user zoom ownership.
    pub fn sync_history(
        &mut self,
        previous: &History,
        next: &History,
        rows: &[DailyTemperaturePoint],
        width: f32,
    ) {
        if previous.station != next.station || previous.generation != next.generation {
            *self = Self::default();
        }
        // Empty chart data clears only its anchor, not an established scale or
        // ownership. Keep zero as the never-established sentinel for fixtures
        // and initial all-missing pages followed by eligible pagination.
        if rows.is_empty() {
            self.set(rows, 0., width);
            return;
        }
        if self.intervals == 0. {
            self.initialize(rows, width);
        } else if !self.explicit_zoom
            && next.accepted_request.is_some()
            && next.accepted_request != previous.accepted_request
        {
            self.intervals = Self::default_span(rows).1;
        }
        // Anchor repair is independent of acceptance and default-scale choice.
        // An unaccepted replacement can remove a date without owning the scale.
        if self
            .date
            .as_ref()
            .is_none_or(|date| rows.binary_search_by(|p| p.date.cmp(date)).is_err())
        {
            self.set(rows, 0., width);
        }
        // Keep surviving date + fraction + tail, except at the physical extent.
        self.clamp(rows, width);
    }
    pub fn zoom(&mut self, points: &[DailyTemperaturePoint], width: f32, input: DailyZoom) {
        if points.is_empty() {
            return;
        }
        let intervals = match input {
            DailyZoom::In => (self.intervals / 1.25).max(1.),
            DailyZoom::Out => (self.intervals * 1.25).min(MAX_DAILY_INTERVALS),
            DailyZoom::Pinch(delta) if delta.is_finite() => {
                (self.intervals / (1. + delta).max(0.1)).clamp(1., MAX_DAILY_INTERVALS)
            }
            DailyZoom::Pinch(_) => return,
        };
        if intervals == self.intervals {
            return;
        }
        // Keep the current right-hand point stationary and expand/contract toward the left
        // (historical side), computing in f64 to avoid f32 drift over 365-day spans.
        let old_metrics = self.metrics(points, width);
        let old_start = f64::from(old_metrics.clamp_start(self.start(points)));
        let right_edge = f64::from(width.max(60.) - 30.);
        let right_anchor = old_start
            + (right_edge - f64::from(old_metrics.origin_x())) / f64::from(old_metrics.spacing);
        self.intervals = intervals;
        self.explicit_zoom = true;
        let new_metrics = self.metrics(points, width);
        let target_start = (right_anchor
            - (right_edge - f64::from(new_metrics.origin_x())) / f64::from(new_metrics.spacing))
            as f32;
        self.set(points, target_start, width);
    }
    fn default_span(points: &[DailyTemperaturePoint]) -> (usize, f32) {
        let last = points.len().saturating_sub(1);
        let anchor = points.iter().position(|p| p.forecast).unwrap_or(last);
        let start = anchor.saturating_sub(2);
        (start, ((anchor + 7).min(last) - start).max(1) as f32)
    }
    pub fn start(&self, points: &[DailyTemperaturePoint]) -> f32 {
        self.date
            .as_ref()
            .and_then(|d| points.binary_search_by(|p| p.date.cmp(d)).ok())
            .unwrap_or(0) as f32
            + self.trailing_intervals as f32
            + self.fraction
    }
    pub fn metrics(&self, points: &[DailyTemperaturePoint], width: f32) -> DailyMetrics {
        DailyMetrics::new(width, self.intervals, points.len())
    }
    pub fn set(&mut self, points: &[DailyTemperaturePoint], start: f32, width: f32) {
        if points.is_empty() {
            self.date = None;
            self.fraction = 0.;
            self.trailing_intervals = 0;
            return;
        }
        if !start.is_finite() {
            return;
        }
        let start = self.metrics(points, width).clamp_start(start);
        let whole = start.floor() as usize;
        let index = whole.min(points.len() - 1);
        self.date = Some(points[index].date.clone());
        self.trailing_intervals = whole - index;
        self.fraction = start.fract();
    }
    pub fn clamp(&mut self, points: &[DailyTemperaturePoint], width: f32) {
        let start = self.start(points);
        let clamped = self.metrics(points, width).clamp_start(start);
        let trailing = (clamped.floor() as usize).saturating_sub(points.len().saturating_sub(1));
        if points.is_empty() || clamped != start || trailing != self.trailing_intervals {
            self.set(points, clamped, width);
        }
    }
    pub fn pan(&mut self, points: &[DailyTemperaturePoint], delta: f32, width: f32) {
        if delta.is_finite() && delta != 0. {
            let start = self.metrics(points, width).pan(self.start(points), delta);
            self.set(points, start, width);
        }
    }
    pub fn initialize(&mut self, points: &[DailyTemperaturePoint], width: f32) {
        if points.is_empty() {
            self.set(points, 0., width);
            return;
        }
        if self.date.is_some() {
            return;
        }
        let (start, intervals) = Self::default_span(points);
        self.intervals = intervals;
        self.set(points, start as f32, width);
    }
    pub fn reveal(&mut self, points: &[DailyTemperaturePoint], index: usize, width: f32) {
        if index >= points.len() {
            return;
        }
        let start = self.start(points);
        let revealed = self.metrics(points, width).reveal(start, index);
        if revealed != start {
            self.set(points, revealed, width);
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
    DailyMetrics::new(width, intervals, len).hit(x, start)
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
