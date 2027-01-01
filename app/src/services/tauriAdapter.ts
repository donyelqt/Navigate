import type {
  IndexedFile,
  KindFilter,
  OrganizerService,
  ProgressInfo,
  Settings,
} from "./organizerService";

type Invoke = (cmd: string, args?: Record<string, unknown>) => unknown;

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null;
}

function isIndexedFile(value: unknown): value is IndexedFile {
  if (!isRecord(value)) {
    return false;
  }
  return (
    typeof value.id === "number" &&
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
  return typeof value.indexed === "number" && typeof value.total === "number";
}

function expectIndexedFileList(value: unknown, command: string): IndexedFile[] {
  if (!isIndexedFileList(value)) {
    throw new Error(`${command} command returned an invalid result shape`);
  }
  return value;
}

function expectSettings(value: unknown): Settings {
  if (!isSettings(value)) {
    throw new Error("getSettings command returned an invalid result shape");
  }
  return value;
}

function expectProgressInfo(value: unknown): ProgressInfo {
  if (!isProgressInfo(value)) {
    throw new Error("getProgress command returned an invalid result shape");
  }
  return value;
}

export function createTauriOrganizerService(invoke: Invoke): OrganizerService {
  return {
    search(query: string, kind: KindFilter = "all"): IndexedFile[] {
      return expectIndexedFileList(invoke("search", { query, kind }), "search");
    },
    list(): IndexedFile[] {
      return expectIndexedFileList(invoke("list", {}), "list");
    },
    getSettings(): Settings {
      return expectSettings(invoke("getSettings", {}));
    },
    updateSettings(settings: Partial<Settings>): void {
      invoke("updateSettings", { settings });
    },
    getProgress(): ProgressInfo {
      return expectProgressInfo(invoke("getProgress", {}));
    },
  };
}
