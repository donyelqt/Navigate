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

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function requireString(
  record: Record<string, unknown>,
  key: string,
): string {
  const value = record[key];
  if (typeof value !== "string") {
    throw new Error(`missing string arg: ${key}`);
  }
  return value;
}

function requireKind(record: Record<string, unknown>): KindFilter {
  const value = record.kind;
  if (value === "all" || value === "file" || value === "folder") {
    return value;
  }
  throw new Error("missing kind arg");
}

function readSettingsPatch(
  record: Record<string, unknown>,
): Partial<Settings> {
  const raw = record.settings;
  if (!isRecord(raw)) {
    return {};
  }
  const patch: Partial<Settings> = {};
  if (typeof raw.compact === "boolean") {
    patch.compact = raw.compact;
  }
  if (raw.theme === "light" || raw.theme === "dark") {
    patch.theme = raw.theme;
  }
  return patch;
}

function createFakeInvoke() {
  const calls: Array<{ cmd: string; args: Record<string, unknown> }> = [];
  const invoke: Invoke = async (cmd, args) => {
    const argsRecord = args ?? {};
    calls.push({ cmd, args: argsRecord });
    switch (cmd) {
      case "search":
        return mockService.search(
          requireString(argsRecord, "query"),
          requireKind(argsRecord),
        );
      case "list":
        return mockService.list();
      case "indexFolder":
        return mockService.indexFolder(requireString(argsRecord, "root"));
      case "getSettings":
        return mockService.getSettings();
      case "updateSettings":
        return mockService.updateSettings(readSettingsPatch(argsRecord));
      case "getProgress":
        return mockService.getProgress();
      case "openFile":
      case "revealFile":
        requireString(argsRecord, "path");
        return null;
      default:
        throw new Error(`unexpected command: ${cmd}`);
    }
  };
  return { calls, invoke };
}

describe("OrganizerService contract", () => {
  it("mock and Tauri adapter return identical shapes and pass exact command args", async () => {
    const fake = createFakeInvoke();
    const tauri: OrganizerService = createTauriOrganizerService(fake.invoke);
    const mock: OrganizerService = mockService;

    const mockFiles = await mock.list();
    expect(mockFiles).toHaveLength(50);
    expect(mockFiles.every((file) => file.kind === "file")).toBe(true);
    expect(await mock.search("", "folder")).toEqual([]);

    expect(await tauri.search("file1", "file")).toEqual(
      await mock.search("file1", "file"),
    );
    expect(await tauri.search("", "folder")).toEqual(
      await mock.search("", "folder"),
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
    expect(fake.calls).toEqual([
      { cmd: "search", args: { query: "file1", kind: "file" } },
      { cmd: "search", args: { query: "", kind: "folder" } },
      { cmd: "list", args: {} },
      { cmd: "indexFolder", args: { root: "C:\\data" } },
      { cmd: "getSettings", args: {} },
      { cmd: "updateSettings", args: { settings: { compact: true } } },
      { cmd: "updateSettings", args: { settings: { compact: false } } },
      { cmd: "getSettings", args: {} },
      { cmd: "getProgress", args: {} },
      { cmd: "openFile", args: { path: "dir/file1.txt" } },
      { cmd: "revealFile", args: { path: "dir/file1.txt" } },
    ]);
  });

  it("adapter rejects mismatched result shapes for every command", async () => {
    const cases: Array<{
      cmd: string;
      result: unknown;
      run: (service: OrganizerService) => Promise<unknown>;
    }> = [
      {
        cmd: "search",
        result: [{ id: 1, path: "p", name: "n", kind: "symlink" }],
        run: (service) => service.search("x"),
      },
      {
        cmd: "list",
        result: { rows: [] },
        run: (service) => service.list(),
      },
      {
        cmd: "indexFolder",
        result: { entries: -1, removals: 0 },
        run: (service) => service.indexFolder("C:\\data"),
      },
      {
        cmd: "getSettings",
        result: { compact: "yes", theme: "light" },
        run: (service) => service.getSettings(),
      },
      {
        cmd: "updateSettings",
        result: { compact: true, theme: "blue" },
        run: (service) => service.updateSettings({ compact: true }),
      },
      {
        cmd: "getProgress",
        result: { indexed: 1, total: 2 },
        run: (service) => service.getProgress(),
      },
      {
        cmd: "openFile",
        result: "unexpected",
        run: (service) => service.openFile("dir/file1.txt"),
      },
      {
        cmd: "revealFile",
        result: { ok: true },
        run: (service) => service.revealFile("dir/file1.txt"),
      },
    ];

    for (const testCase of cases) {
      const tauri = createTauriOrganizerService(async (cmd) => {
        if (cmd !== testCase.cmd) {
          throw new Error(`unexpected command: ${cmd}`);
        }
        return testCase.result;
      });
      await expect(testCase.run(tauri)).rejects.toThrow(
        `${testCase.cmd} command returned an invalid result shape`,
      );
    }
  });
});
