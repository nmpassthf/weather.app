import type { StationConfig } from "./types";

/** Keep a valid user selection; config removal/disable/hidden state needs a real fallback. */
export function recoveredSelection(
  stations: StationConfig[], selected: string, hidden: ReadonlySet<string>,
): string {
  const visible = stations.filter((station) => station.enabled && !hidden.has(station.name));
  return visible.some((station) => station.name === selected) ? selected : visible[0]?.name ?? "";
}
