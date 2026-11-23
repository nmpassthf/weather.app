import { describe, expect, test } from "bun:test";
import { recoveredSelection } from "../src/recovery";

describe("authoritative recovery selection", () => {
  const stations = [{ name: "北京", enabled: true }, { name: "上海", enabled: true }];
  test("preserves second station rather than bootstrap's first", () => {
    expect(recoveredSelection(stations, "上海", new Set())).toBe("上海");
  });
  test("removed or disabled selection falls back", () => {
    expect(recoveredSelection(stations.slice(0, 1), "上海", new Set())).toBe("北京");
    expect(recoveredSelection([stations[0]!, { name: "上海", enabled: false }], "上海", new Set())).toBe("北京");
  });
  test("empty enabled/visible set clears obsolete display", () => {
    expect(recoveredSelection(stations.map((s) => ({ ...s, enabled: false })), "上海", new Set())).toBe("");
    expect(recoveredSelection(stations, "上海", new Set(["北京", "上海"]))).toBe("");
  });
});
