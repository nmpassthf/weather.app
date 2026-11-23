//! Recent observations, chart ticks, and five-point S-G/Hermite interpolation.

use chrono::NaiveDate;

use super::{digit_prefixes, js_trim, js_whitespace};

/// Implement on the renderer DTO: returning cloned rows preserves every field,
/// including metadata unknown to this module. Null/undefined numeric fields are None.
pub trait TemperatureHistoryRow: Clone {
    fn observation_time(&self) -> Option<&str>;
    fn temperature(&self) -> Option<f64>;
}

fn observation_timestamp(value: Option<&str>) -> Option<i64> {
    let input = js_trim(value?);
    for (year, tail) in digit_prefixes(input, 4, 4) {
        let Some(tail) = tail.strip_prefix('-') else {
            continue;
        };
        for (month, tail) in digit_prefixes(tail, 1, 2) {
            let Some(tail) = tail.strip_prefix('-') else {
                continue;
            };
            for (day, tail) in digit_prefixes(tail, 1, 2) {
                let Some(separator) = tail.chars().next() else {
                    continue;
                };
                if separator != 'T' && !js_whitespace(separator) {
                    continue;
                }
                for (hour, tail) in digit_prefixes(&tail[separator.len_utf8()..], 1, 2) {
                    let Some(tail) = tail.strip_prefix(':') else {
                        continue;
                    };
                    if let Some((minute, tail)) = digit_prefixes(tail, 2, 2).into_iter().next() {
                        let second = tail
                            .strip_prefix(':')
                            .and_then(|s| digit_prefixes(s, 2, 2).first().map(|x| x.0))
                            .unwrap_or(0);
                        // Date.UTC maps 0..99 into 1900..1999; its subsequent
                        // year round-trip rejects those inputs in the TS code.
                        if year < 100 {
                            return None;
                        }
                        return NaiveDate::from_ymd_opt(year as i32, month, day)?
                            .and_hms_opt(hour, minute, second)
                            .map(|time| time.and_utc().timestamp());
                    }
                }
            }
        }
    }
    None
}

/// None uses the original 18-row default. f64 retains JS fractional, NaN, and
/// infinite slice-limit behavior (including the sorted/fallback distinction).
pub fn recent_temperature_history_rows<T: TemperatureHistoryRow>(
    rows: &[T],
    limit: Option<f64>,
) -> Vec<T> {
    let limit = limit.unwrap_or(18.0);
    if limit <= 0.0 {
        return Vec::new();
    }
    let mut rows: Vec<_> = rows
        .iter()
        .filter(|r| r.temperature().is_some_and(f64::is_finite))
        .cloned()
        .collect();
    let timestamps: Option<Vec<_>> = rows
        .iter()
        .map(|r| observation_timestamp(r.observation_time()))
        .collect();
    if let Some(timestamps) = timestamps {
        let mut indexed: Vec<_> = rows.into_iter().zip(timestamps).collect();
        indexed.sort_by_key(|(_, timestamp)| *timestamp);
        // slice(-limit): ToIntegerOrInfinity truncates toward zero. -0/NaN
        // starts at zero, rather than selecting an empty tail.
        let count = limit.trunc();
        let start = if count.is_nan() || count == 0.0 || count >= indexed.len() as f64 {
            0
        } else {
            indexed.len() - count as usize
        };
        indexed
            .into_iter()
            .skip(start)
            .map(|(row, _)| row)
            .collect()
    } else {
        let count = if limit.is_nan() {
            0
        } else {
            limit.trunc() as usize
        };
        rows.truncate(count);
        rows.reverse();
        rows
    }
}

/// f64 mirrors the TS number domain, including fractional lengths and NaN.
pub fn temperature_history_tick_indices(length: f64) -> Vec<f64> {
    if length <= 0.0 {
        return Vec::new();
    }
    if length == 18.0 {
        return vec![0.0, 3.0, 6.0, 9.0, 12.0, 15.0];
    }
    let count = if length.is_nan() {
        f64::NAN
    } else {
        length.min(if length >= 9.0 { 5.0 } else { 3.0 })
    };
    if count == 1.0 {
        return vec![0.0];
    }
    (0..count as usize)
        .map(|index| (index as f64 * (length - 1.0) / (count - 1.0)).round())
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemperaturePlotSample {
    pub position: f64,
    pub temperature: f64,
    pub virtual_point: bool,
}

/// Maximum total real plus virtual samples for one interpolation call.
///
/// This is an engineering resource ceiling, not a PLAN performance measurement
/// or a legacy TS limit. It bounds interpolation work and output allocation
/// (16,384 samples; about 384 KiB with the current 64-bit sample layout).
/// The normal 18 observations / four virtual points produce only 86 samples.
/// Over-budget calls fail rather than truncate real observations or virtuals.
pub const MAX_TEMPERATURE_PLOT_SAMPLES: usize = 16_384;

/// Positive infinity would never terminate in TS. Finite output sizes must fit
/// both Rust's representation and the documented engineering sample budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotSampleError {
    InfiniteVirtualPointCount,
    SampleCountOverflow,
    SampleBudgetExceeded,
}

fn js_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else if a == 0.0 && b == 0.0 {
        if a.is_sign_negative() || b.is_sign_negative() {
            -0.0
        } else {
            0.0
        }
    } else {
        a.min(b)
    }
}
fn js_max(a: f64, b: f64) -> f64 {
    -js_min(-a, -b)
}

/// None uses four virtual points per segment. Real observations are never
/// clamped/filtered; nonfinite values retain JS Math.min/Math.max propagation.
/// Returns `SampleBudgetExceeded` when total real plus virtual samples exceed
/// [`MAX_TEMPERATURE_PLOT_SAMPLES`], before reserve, slopes, or interpolation.
pub fn savitzky_golay_temperature_plot_samples(
    values: &[f64],
    virtual_points_per_segment: Option<f64>,
) -> Result<Vec<TemperaturePlotSample>, PlotSampleError> {
    if values.is_empty() {
        return Ok(Vec::new());
    }
    let count = virtual_points_per_segment.unwrap_or(4.0).floor();
    if count == f64::INFINITY && values.len() > 1 {
        return Err(PlotSampleError::InfiniteVirtualPointCount);
    }
    let count = if count.is_nan() || count <= 0.0 || values.len() == 1 {
        0
    } else {
        if count >= usize::MAX as f64 {
            return Err(PlotSampleError::SampleCountOverflow);
        }
        count as usize
    };
    let size = (values.len() - 1)
        .checked_mul(count)
        .and_then(|n| n.checked_add(values.len()))
        .ok_or(PlotSampleError::SampleCountOverflow)?;
    if size > MAX_TEMPERATURE_PLOT_SAMPLES {
        return Err(PlotSampleError::SampleBudgetExceeded);
    }
    let mut samples = Vec::new();
    samples
        .try_reserve(size)
        .map_err(|_| PlotSampleError::SampleCountOverflow)?;
    let slopes: Vec<_> = values
        .iter()
        .enumerate()
        .map(|(i, &value)| {
            if values.len() == 1 {
                0.0
            } else if values.len() < 5 {
                if i == 0 {
                    values[1] - value
                } else if i == values.len() - 1 {
                    value - values[i - 1]
                } else {
                    (values[i + 1] - values[i - 1]) / 2.0
                }
            } else {
                let at = |offset: isize| {
                    values[(i as isize + offset).clamp(0, values.len() as isize - 1) as usize]
                };
                (-2.0 * at(-2) - at(-1) + at(1) + 2.0 * at(2)) / 10.0
            }
        })
        .collect();
    let min = values.iter().copied().fold(f64::INFINITY, js_min);
    let max = values.iter().copied().fold(f64::NEG_INFINITY, js_max);
    samples.push(TemperaturePlotSample {
        position: 0.0,
        temperature: values[0],
        virtual_point: false,
    });
    for i in 0..values.len() - 1 {
        for offset in 1..=count {
            let t = offset as f64 / (count as f64 + 1.0);
            let t2 = t * t;
            let t3 = t2 * t;
            let temperature = (2.0 * t3 - 3.0 * t2 + 1.0) * values[i]
                + (t3 - 2.0 * t2 + t) * slopes[i]
                + (-2.0 * t3 + 3.0 * t2) * values[i + 1]
                + (t3 - t2) * slopes[i + 1];
            samples.push(TemperaturePlotSample {
                position: i as f64 + t,
                temperature: js_max(min, js_min(max, temperature)),
                virtual_point: true,
            });
        }
        samples.push(TemperaturePlotSample {
            position: (i + 1) as f64,
            temperature: values[i + 1],
            virtual_point: false,
        });
    }
    Ok(samples)
}
