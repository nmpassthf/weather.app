// Regenerate the checked-in, synthetic P0 corpus from the baseline demo.
// Run from the repository root: bun weather-renderer/gpui-p0/tools/fixtures.ts
import { readFileSync, writeFileSync } from "node:fs";
const source = readFileSync("weather-renderer/gui/src/bridge.ts", "utf8");
const snippet = source.slice(source.indexOf("const demoEngine:"), source.indexOf("export async function invokeCommand"));
const js = new Bun.Transpiler({ loader: "ts" }).transformSync(snippet + "\nglobalThis.__p0_demo = { demoEngine, demoConfig, demoStations, demoTemperatureHistory, normal: demoWeather(), inherited: demoWeather('海南-海南省-三亚') };");
eval(js);
const demo = (globalThis as any).__p0_demo;
delete (globalThis as any).__p0_demo;
const clone = (x: unknown) => structuredClone(x);
const normal = { config: demo.demoConfig, status: demo.demoEngine, snapshot: demo.normal, history: demo.demoTemperatureHistory };
const cases = [
  { id: "normal", data: normal, expected: "Four configured stations, one disabled; snapshot and two temperature series render." },
  { id: "empty-stations", data: { config: { config_version: 2, stations: [] }, snapshot: null }, expected: "Empty state offers station search; no fabricated weather." },
  { id: "short-history", data: { points: demo.demoTemperatureHistory.slice(29, 31), next_before_date: null, has_more_history: false }, expected: "Two points, no further pagination; no loop." },
  { id: "all-missing", data: { snapshot: { ...clone(demo.normal), real: { temperature: null, humidity: null, alerts: [] }, air: { aqi: null, pm2_5: null, pm10: null, no2: null, so2: null, co: null, o3: null }, passedchart: [], climate: null }, points: [{ date: "2026-07-17", max_temperature: null, min_temperature: null, forecast: false }] }, expected: "Missing values remain missing, never zero; chart has no valid series." },
  { id: "negative-temperature", data: { points: [{ date: "2026-01-01", max_temperature: -8, min_temperature: -20, forecast: false }, { date: "2026-01-02", max_temperature: -4, min_temperature: -16, forecast: true }] }, expected: "Both series remain below zero; real tooltip values are preserved." },
  { id: "refresh-failure", data: { snapshot: { ...clone(demo.normal), stale: true }, error: "模拟上游天气更新失败", request: { refresh: true } }, expected: "Keep cached weather, show refresh error and retry." },
  { id: "slow-search", data: { requests: [{ query: "北", delay_ms: 1800, request_id: 1 }, { query: "北京", delay_ms: 50, request_id: 2 }], results: demo.demoStations.slice(0, 2) }, expected: "220ms debounce; request 1 cannot overwrite request 2; composition does not submit early." },
  { id: "duplicate-results", data: { pages: [[demo.demoStations[0]], [demo.demoStations[0], demo.demoStations[1]]], page_size: 24 }, expected: "Deduplicate by station identity; two final stations." },
  { id: "inherited-alert", data: { snapshot: demo.inherited }, expected: "Two alerts, province alert inherited=true and local alert inherited=false; keep source and prevention." },
  { id: "corrupt-radar", data: { resource_id: "synthetic-corrupt-radar", content_type: "image/png", hex: "6e6f7420616e20696d616765" }, expected: "Reject corrupt bytes; retain error and retry without opening old image." },
  { id: "engine-disconnected", data: { status: { ...clone(demo.demoEngine), ready: false, message: "模拟引擎断开", lifecycle_state: 0 }, session_epoch: 2, obsolete_reply_epoch: 1 }, expected: "Disconnected differs from not-ready; obsolete epoch result is ignored; retry available." },
];
writeFileSync("weather-renderer/gpui-p0/fixtures/scenarios.json", JSON.stringify({ version: 1, source: "Synthetic demo from bridge.ts at 3e9ba8c; NOT live weather, no production paths or credentials", cases }, null, 2) + "\n");
console.log(`Wrote ${cases.length} fixed synthetic scenarios`);
