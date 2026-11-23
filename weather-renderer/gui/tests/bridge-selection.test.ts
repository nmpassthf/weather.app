import { afterAll, beforeEach, expect, mock, test } from "bun:test";

type Selection = { stationName: string; requestId: number };
type Ack = { payload: [number, string | null] };
type Registration = { handler: (event: Ack) => void; finish: () => void };
const registrations: Registration[] = [];
const active = new Set<Registration>();
const emitted: { event: string; payload: Selection }[] = [];
const themeExports: { command: string; args: Record<string, unknown> }[] = [];
let themeExportError: string | null = null;

mock.module("@tauri-apps/api/core", () => ({
  invoke: async (command: string, args: Record<string, unknown>) => {
    if (command !== "export_legacy_theme") throw new Error("selection uses events, not a new command");
    themeExports.push({ command, args });
    if (themeExportError) throw new Error(themeExportError);
  },
}));
mock.module("@tauri-apps/api/event", () => ({
  listen: (event: string, handler: (event: Ack) => void) => {
    expect(event).toBe("gui-selection-synchronized");
    return new Promise<() => void>((resolve) => {
      const registration: Registration = {
        handler,
        finish: () => {
          active.add(registration);
          resolve(() => { active.delete(registration); });
        },
      };
      registrations.push(registration);
    });
  },
  emit: async (event: string, payload: Selection) => { emitted.push({ event, payload }); },
}));

// Import the actual bridge module, not a copy or a pure selection helper.
const previousWindow = Object.getOwnPropertyDescriptor(globalThis, "window");
Object.defineProperty(globalThis, "window", {
  configurable: true,
  value: { location: { search: "" } },
});
const { exportLegacyTheme, syncSelectedStation } = await import("../src/bridge");
afterAll(() => {
  if (previousWindow) Object.defineProperty(globalThis, "window", previousWindow);
  else Reflect.deleteProperty(globalThis, "window");
  mock.restore();
});
beforeEach(() => {
  expect(active.size).toBe(0);
  registrations.length = 0;
  emitted.length = 0;
  themeExports.length = 0;
  themeExportError = null;
});
test("legacy theme bridge sends only the theme to the registered export command", async () => {
  for (const theme of ["system", "light", "dark"] as const) {
    await exportLegacyTheme(theme);
  }
  expect(themeExports).toEqual([
    { command: "export_legacy_theme", args: { theme: "system" } },
    { command: "export_legacy_theme", args: { theme: "light" } },
    { command: "export_legacy_theme", args: { theme: "dark" } },
  ]);
  expect(emitted).toEqual([]);
});

test("legacy theme bridge propagates native failure and does not mark migration done", async () => {
  themeExportError = "legacy theme export failed: malformed preferences";
  await expect(exportLegacyTheme("dark")).rejects.toThrow(themeExportError);
  themeExportError = null;
  await exportLegacyTheme("dark");
  expect(themeExports).toEqual([
    { command: "export_legacy_theme", args: { theme: "dark" } },
    { command: "export_legacy_theme", args: { theme: "dark" } },
  ]);
});

const flush = async () => { await Promise.resolve(); await Promise.resolve(); };
const acknowledge = (requestId: number, error: string | null = null) => {
  for (const registration of [...active]) registration.handler({ payload: [requestId, error] });
};

test("late registration of old intent never emits after latest selection", async () => {
  let oldSettled = false;
  const old = syncSelectedStation("北京").then(() => { oldSettled = true; });
  const latest = syncSelectedStation("上海");
  expect(registrations.length).toBe(2);

  registrations[1]!.finish();
  await flush();
  expect(emitted.length).toBe(1);
  expect(emitted[0]!.event).toBe("gui-selection-changed");
  expect(emitted[0]!.payload.stationName).toBe("上海");
  const latestToken = emitted[0]!.payload.requestId;
  acknowledge(latestToken);
  await latest;
  expect(oldSettled).toBe(false);

  registrations[0]!.finish();
  await flush();
  // Drain any regressed obsolete emission too, so the old implementation fails
  // on the event-order assertion rather than merely reaching its ack timeout.
  for (const event of emitted) acknowledge(event.payload.requestId);
  await old;
  expect(oldSettled).toBe(true);
  expect(emitted).toEqual([{
    event: "gui-selection-changed",
    payload: { stationName: "上海", requestId: latestToken },
  }]);
  expect(active.size).toBe(0);
});

test("latest selection keeps its event payload and matching acknowledgement token", async () => {
  let settled = false;
  const selection = syncSelectedStation("杭州").then(() => { settled = true; });
  registrations[0]!.finish();
  await flush();
  expect(emitted.length).toBe(1);
  const token = emitted[0]!.payload.requestId;
  expect(emitted[0]).toEqual({
    event: "gui-selection-changed",
    payload: { stationName: "杭州", requestId: token },
  });
  acknowledge(token - 1);
  await flush();
  expect(settled).toBe(false);
  expect(active.size).toBe(1);
  acknowledge(token);
  await selection;
  expect(settled).toBe(true);
  expect(active.size).toBe(0);
});

test("matching native error acknowledgement still rejects and releases listener", async () => {
  const selection = syncSelectedStation("北京");
  const rejected = selection.then(() => null, (error: unknown) => error);
  registrations[0]!.finish();
  await flush();
  acknowledge(emitted[0]!.payload.requestId, "selection failed");
  const error = await rejected;
  expect(error).toBeInstanceOf(Error);
  expect((error as Error).message).toBe("selection failed");
  expect(active.size).toBe(0);
});
