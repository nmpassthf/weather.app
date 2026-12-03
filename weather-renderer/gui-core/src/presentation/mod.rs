//! Pure presentation logic ported from the existing TypeScript renderer.
//!
//! Dates take the caller's local calendar day, never the process clock or timezone.
//! Renderer-specific URL resolution belongs outside this module.

pub mod air;
pub mod date;
pub mod history;
pub mod weather;

pub use air::{AirPollutants, AqiLevel, PollutantReading, aqi_level, pollutant_readings};
pub use date::{
    LocalCalendarDay, calendar_date_iso, multi_day_date_label, multi_day_date_time_label,
};
pub use history::{
    PlotSampleError, TemperatureHistoryRow, TemperaturePlotSample, recent_temperature_history_rows,
    savitzky_golay_temperature_plot_samples, temperature_history_tick_indices,
};
pub use weather::{
    WeatherAtmosphere, usable_weather_description, weather_asset, weather_atmosphere,
};

// ECMAScript WhiteSpace + LineTerminator: unlike Rust trim(), this includes BOM,
// and excludes U+0085. Match the original JS trim() and regular-expression \s.
pub(crate) fn js_whitespace(c: char) -> bool {
    matches!(c, '\u{0009}'..='\u{000d}' | '\u{0020}' | '\u{00a0}' | '\u{1680}'
        | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}'
        | '\u{205f}' | '\u{3000}' | '\u{feff}')
}

pub(crate) fn js_trim(value: &str) -> &str {
    value.trim_matches(js_whitespace)
}

// Greedy ASCII-digit lengths in descending order permit the same limited
// backtracking as the legacy regular expressions. JS \d is ASCII here.
pub(crate) fn digit_prefixes(value: &str, min: usize, max: usize) -> Vec<(u32, &str)> {
    let count = value
        .bytes()
        .take(max)
        .take_while(u8::is_ascii_digit)
        .count();
    (min..=count)
        .rev()
        .map(|n| (value[..n].parse().expect("ASCII digits"), &value[n..]))
        .collect()
}

#[cfg(test)]
mod tests;
