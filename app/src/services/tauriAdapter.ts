import type {
  IndexSummary,
  IndexedFile,
  KindFilter,
  OrganizerService,
  ProgressInfo,
  Settings,
} from "./organizerService";

type Invoke = (
  cmd: string,
  args?: Record<string, unknown>,
) => unknown | Promise<unknown>;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isNonNegativeInteger(value: unknown): value is number {
  return typeof value === "number" && Number.isInteger(value) && value >= 0;
}

function isIndexedFile(value: unknown): value is IndexedFile {
  if (!isRecord(value)) {
    return false;
  }
  return (
    isNonNegativeInteger(value.id) &&
    typeof value.path === "string" &&
    typeof value.name === "string" &&
    (value.kind === "file" || value.kind === "folder")
  );
}

function isIndexedFileList(value: unknown): value is IndexedFile[] {
  return Array.isArray(value) && value.every(isIndexedFile);
}

function isSettings(value: unknown): value is Settings {
  if (!isRecord(value)) {
    return false;
  }
  return (
    typeof value.compact === "boolean" &&
    (value.theme === "light" || value.theme === "dark")
  );
}

function isProgressInfo(value: unknown): value is ProgressInfo {
  if (!isRecord(value)) {
    return false;
  }
  return (
    isNonNegativeInteger(value.indexed) &&
    isNonNegativeInteger(value.total) &&
    (value.phase === "idle" ||
      value.phase === "scanning" ||
      value.phase === "indexing") &&
    (value.error === null || typeof value.error === "string")
  );
}

function isIndexSummary(value: unknown): value is IndexSummary {
  if (!isRecord(value)) {
    return false;
  }
  return (
    isNonNegativeInteger(value.entries) && isNonNegativeInteger(value.removals)
  );
}

function expectIndexedFileList(value: unknown, command: string): IndexedFile[] {
  if (!isIndexedFileList(value)) {
    throw new Error(`${command} command returned an invalid result shape`);
  }
  return value;
}

function expectSettings(value: unknown, command: string): Settings {
  if (!isSettings(value)) {
    throw new Error(`${command} command returned an invalid result shape`);
  }
  return value;
}

function expectProgressInfo(value: unknown): ProgressInfo {
  if (!isProgressInfo(value)) {
    throw new Error("getProgress command returned an invalid result shape");
  }
  return value;
}

function expectIndexSummary(value: unknown): IndexSummary {
  if (!isIndexSummary(value)) {
    throw new Error("indexFolder command returned an invalid result shape");
  }
  return value;
}

function expectVoid(value: unknown, command: string): void {
  if (value !== null && value !== undefined) {
    throw new Error(`${command} command returned an invalid result shape`);
  }
}

export function createTauriOrganizerService(invoke: Invoke): OrganizerService {
  return {
    async search(query: string, kind: KindFilter = "all"): Promise<IndexedFile[]> {
      return expectIndexedFileList(
        await invoke("search", { query, kind }),
        "search",
      );
    },
    async list(): Promise<IndexedFile[]> {
      return expectIndexedFileList(await invoke("list", {}), "list");
    },
    async indexFolder(root: string): Promise<IndexSummary> {
      return expectIndexSummary(await invoke("indexFolder", { root }));
    },
    async getSettings(): Promise<Settings> {
      return expectSettings(await invoke("getSettings", {}), "getSettings");
    },
    async updateSettings(settings: Partial<Settings>): Promise<Settings> {
      return expectSettings(
        await invoke("updateSettings", { settings }),
        "updateSettings",
      );
    },
    async getProgress(): Promise<ProgressInfo> {
      return expectProgressInfo(await invoke("getProgress", {}));
    },
    async openFile(path: string): Promise<void> {
      expectVoid(await invoke("openFile", { path }), "openFile");
    },
    async revealFile(path: string): Promise<void> {
      expectVoid(await invoke("revealFile", { path }), "revealFile");
    },
  };
}
