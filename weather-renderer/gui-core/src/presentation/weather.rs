//! Weather classification and portable asset keys; never absolute file URLs.
use super::js_trim;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WeatherAtmosphere {
    Clear,
    Cloudy,
    Rain,
    Storm,
    Snow,
    Fog,
    Unknown,
}
impl WeatherAtmosphere {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Clear => "clear",
            Self::Cloudy => "cloudy",
            Self::Rain => "rain",
            Self::Storm => "storm",
            Self::Snow => "snow",
            Self::Fog => "fog",
            Self::Unknown => "unknown",
        }
    }
    pub const fn relative_asset(self) -> &'static str {
        match self {
            Self::Clear => "assets/weather/clear.svg",
            Self::Cloudy => "assets/weather/cloudy.svg",
            Self::Rain => "assets/weather/rain.svg",
            Self::Storm => "assets/weather/storm.svg",
            Self::Snow => "assets/weather/snow.svg",
            Self::Fog => "assets/weather/fog.svg",
            Self::Unknown => "assets/weather/unknown.svg",
        }
    }
}

pub fn usable_weather_description<'a>(
    candidates: impl IntoIterator<Item = Option<&'a str>>,
) -> Option<&'a str> {
    candidates
        .into_iter()
        .flatten()
        .map(js_trim)
        .find(|s| !s.is_empty() && !matches!(*s, "-" | "--" | "—"))
}

pub fn weather_atmosphere(description: Option<&str>) -> WeatherAtmosphere {
    let value = description.unwrap_or_default().to_lowercase();
    for (words, atmosphere) in [
        (&["雷", "storm", "thunder"][..], WeatherAtmosphere::Storm),
        (
            &["雪", "snow", "sleet", "冰雹"][..],
            WeatherAtmosphere::Snow,
        ),
        (
            &["雨", "rain", "shower", "drizzle"][..],
            WeatherAtmosphere::Rain,
        ),
        (
            &["雾", "霾", "fog", "haze", "mist", "沙尘"][..],
            WeatherAtmosphere::Fog,
        ),
        (
            &["云", "阴", "cloud", "overcast"][..],
            WeatherAtmosphere::Cloudy,
        ),
        (&["晴", "clear", "sunny"][..], WeatherAtmosphere::Clear),
    ] {
        if words.iter().any(|word| value.contains(word)) {
            return atmosphere;
        }
    }
    WeatherAtmosphere::Unknown
}

pub fn weather_asset(description: Option<&str>) -> &'static str {
    weather_atmosphere(description).relative_asset()
}
