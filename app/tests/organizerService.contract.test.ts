import { describe, expect, it } from "vitest";
import { mockService } from "../src/services/mock";
import { createTauriOrganizerService } from "../src/services/tauriAdapter";
import type { KindFilter, OrganizerService, Settings } from "../src/services/organizerService";

type Invoke = (cmd: string, args?: Record<string, unknown>) => unknown;

function createFakeInvoke() {
  const calls: Array<{ cmd: string; args: Record<string, unknown> }> = [];
  const invoke: Invoke = (cmd, args) => {
    const argsRecord = args ?? {};
    calls.push({ cmd, args: argsRecord });
    switch (cmd) {
      case "search":
        return mockService.search(
          (argsRecord.query as string) ?? "",
          (argsRecord.kind as KindFilter) ?? "all",
        );
      case "list":
        return mockService.list();
      case "getSettings":
        return mockService.getSettings();
      case "updateSettings":
        mockService.updateSettings((argsRecord.settings as Partial<Settings>) ?? {});
        return undefined;
      case "getProgress":
        return mockService.getProgress();
      default:
        throw new Error(`unexpected command: ${cmd}`);
    }
  };
  return { calls, invoke };
}

describe("OrganizerService contract", () => {
  it("mock and Tauri adapter return identical shapes for the same calls", () => {
    const fake = createFakeInvoke();
    const tauri: OrganizerService = createTauriOrganizerService(fake.invoke);
    const mock: OrganizerService = mockService;

    expect(tauri.search("file1", "file")).toEqual(mock.search("file1", "file"));
    expect(tauri.list()).toEqual(mock.list());
    expect(tauri.getSettings()).toEqual(mock.getSettings());
    tauri.updateSettings({ compact: true });
    expect(tauri.getSettings()).toEqual(mock.getSettings());
    expect(tauri.getProgress()).toEqual(mock.getProgress());
    expect(fake.calls.map((c) => c.cmd)).toEqual([
      "search",
      "list",
      "getSettings",
      "updateSettings",
      "getSettings",
      "getProgress",
    ]);
  });
});
