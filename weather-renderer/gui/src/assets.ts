import logoUrl from "../../gui-assets/brand/logo.svg?url";
import emptyStationsUrl from "../../gui-assets/illustrations/empty-stations.svg?url";
import radarPlaceholderUrl from "../../gui-assets/illustrations/radar-placeholder.svg?url";
import radarDemoUrl from "../../gui-assets/illustrations/radar-demo.svg?url";
import comfortUrl from "../../gui-assets/icons/comfort.svg?url";
import comfortIndexUrl from "../../gui-assets/icons/comfort-index.svg?url";
import clearUrl from "../../gui-assets/weather/clear.svg?url";
import cloudyUrl from "../../gui-assets/weather/cloudy.svg?url";
import rainUrl from "../../gui-assets/weather/rain.svg?url";
import stormUrl from "../../gui-assets/weather/storm.svg?url";
import snowUrl from "../../gui-assets/weather/snow.svg?url";
import fogUrl from "../../gui-assets/weather/fog.svg?url";
import unknownUrl from "../../gui-assets/weather/unknown.svg?url";

export const assets = {
  logo: logoUrl,
  emptyStations: emptyStationsUrl,
  radarPlaceholder: radarPlaceholderUrl,
  radarDemo: radarDemoUrl,
  icons: {
    comfort: comfortUrl,
    comfortIndex: comfortIndexUrl,
  },
  weather: {
    clear: clearUrl,
    cloudy: cloudyUrl,
    rain: rainUrl,
    storm: stormUrl,
    snow: snowUrl,
    fog: fogUrl,
    unknown: unknownUrl,
  },
} as const;

export type WeatherAtmosphere =
  | "clear"
  | "cloudy"
  | "rain"
  | "storm"
  | "snow"
  | "fog"
  | "unknown";

export function usableWeatherDescription(
  ...candidates: Array<string | null | undefined>
): string | null {
  for (const candidate of candidates) {
    const value = candidate?.trim();
    if (value && !["-", "--", "—"].includes(value)) return value;
  }
  return null;
}

export function weatherAtmosphere(description?: string | null): WeatherAtmosphere {
  const value = (description ?? "").toLowerCase();
  if (/雷|storm|thunder/.test(value)) return "storm";
  if (/雪|snow|sleet|冰雹/.test(value)) return "snow";
  if (/雨|rain|shower|drizzle/.test(value)) return "rain";
  if (/雾|霾|fog|haze|mist|沙尘/.test(value)) return "fog";
  if (/云|阴|cloud|overcast/.test(value)) return "cloudy";
  if (/晴|clear|sunny/.test(value)) return "clear";
  return "unknown";
}

export function weatherAsset(description?: string | null): string {
  return assets.weather[weatherAtmosphere(description)];
}
