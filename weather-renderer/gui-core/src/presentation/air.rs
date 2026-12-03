//! Six pollutant slots and the old renderer's three-band AQI decoration.

#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub struct AirPollutants {
    pub pm2_5: Option<f64>,
    pub pm10: Option<f64>,
    pub no2: Option<f64>,
    pub so2: Option<f64>,
    pub co: Option<f64>,
    pub o3: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PollutantReading {
    pub label: &'static str,
    pub reading: Option<f64>,
    pub unit: &'static str,
}

pub fn pollutant_readings(air: Option<&AirPollutants>) -> [PollutantReading; 6] {
    let air = air.copied().unwrap_or_default();
    [
        ("PM2.5", air.pm2_5, "µg/m³"),
        ("PM10", air.pm10, "µg/m³"),
        ("NO₂", air.no2, "µg/m³"),
        ("SO₂", air.so2, "µg/m³"),
        ("CO", air.co, "mg/m³"),
        ("O₃", air.o3, "µg/m³"),
    ]
    .map(|(label, reading, unit)| PollutantReading {
        label,
        reading: reading.filter(|n| n.is_finite()),
        unit,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AqiLevel {
    None,
    Good,
    Moderate,
    Poor,
}
impl AqiLevel {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Good => "good",
            Self::Moderate => "moderate",
            Self::Poor => "poor",
        }
    }
}

/// Compatibility with main.ts's private decorator, NOT a new AQI standard.
/// NaN/+infinity are Poor; -infinity/negative values are Good.
pub fn aqi_level(aqi: Option<f64>) -> AqiLevel {
    match aqi {
        None => AqiLevel::None,
        Some(n) if n <= 50.0 => AqiLevel::Good,
        Some(n) if n <= 100.0 => AqiLevel::Moderate,
        Some(_) => AqiLevel::Poor,
    }
}
