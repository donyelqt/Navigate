import { describe, expect, it } from "vitest";
import { mockService } from "../src/services/mock";
import { createTauriOrganizerService } from "../src/services/tauriAdapter";
import type {
  KindFilter,
  OrganizerService,
  Settings,
} from "../src/services/organizerService";

type Invoke = (
  cmd: string,
  args?: Record<string, unknown>,
) => unknown | Promise<unknown>;

function createFakeInvoke() {
  const calls: Array<{ cmd: string; args: Record<string, unknown> }> = [];
  const invoke: Invoke = async (cmd, args) => {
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
      case "indexFolder":
        return mockService.indexFolder((argsRecord.root as string) ?? "");
      case "getSettings":
        return mockService.getSettings();
      case "updateSettings":
        return mockService.updateSettings(
          (argsRecord.settings as Partial<Settings>) ?? {},
        );
      case "getProgress":
        return mockService.getProgress();
      case "openFile":
      case "revealFile":
        return null;
      default:
        throw new Error(`unexpected command: ${cmd}`);
    }
  };
  return { calls, invoke };
}

describe("OrganizerService contract", () => {
  it("mock and Tauri adapter return identical shapes for the same calls", async () => {
    const fake = createFakeInvoke();
    const tauri: OrganizerService = createTauriOrganizerService(fake.invoke);
    const mock: OrganizerService = mockService;

    expect(await tauri.search("file1", "file")).toEqual(
      await mock.search("file1", "file"),
    );
    expect(await tauri.list()).toEqual(await mock.list());
    expect(await tauri.indexFolder("C:\\data")).toEqual(
      await mock.indexFolder("C:\\data"),
    );
    expect(await tauri.getSettings()).toEqual(await mock.getSettings());
    expect(await tauri.updateSettings({ compact: true })).toEqual(
      await mock.updateSettings({ compact: true }),
    );
    expect(await tauri.updateSettings({ compact: false })).toEqual(
      await mock.updateSettings({ compact: false }),
    );
    expect(await tauri.getSettings()).toEqual(await mock.getSettings());
    expect(await tauri.getProgress()).toEqual(await mock.getProgress());
    await tauri.openFile("dir/file1.txt");
    await tauri.revealFile("dir/file1.txt");
    expect(fake.calls.map((c) => c.cmd)).toEqual([
      "search",
      "list",
      "indexFolder",
      "getSettings",
      "updateSettings",
      "updateSettings",
      "getSettings",
      "getProgress",
      "openFile",
      "revealFile",
    ]);
  });

  it("adapter rejects a mismatched result shape", async () => {
    const tauri = createTauriOrganizerService(async (cmd) => {
      if (cmd === "getProgress") {
        return { indexed: 1, total: 2 };
      }
      if (cmd === "search") {
        return [{ id: 1, path: "p", name: "n", kind: "symlink" }];
      }
      return null;
    });

    await expect(tauri.getProgress()).rejects.toThrow(
      "getProgress command returned an invalid result shape",
    );
    await expect(tauri.search("x")).rejects.toThrow(
      "search command returned an invalid result shape",
    );
  });
});
