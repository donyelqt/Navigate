export type {
  IndexedFile,
  IndexSummary,
  Settings,
  ProgressInfo,
  ProgressPhase,
  KindFilter,
} from "./organizerService";
import type {
  IndexedFile,
  IndexSummary,
  KindFilter,
  OrganizerService,
  ProgressInfo,
  Settings,
} from "./organizerService";

const TOTAL = 50;

const FILES: IndexedFile[] = [
  ...Array.from({ length: 48 }, (_, i) => ({
    id: i + 1,
    path: `dir/file${i + 1}.txt`,
    name: `file${i + 1}.txt`,
    kind: "file" as const,
  })),
  { id: 49, path: "docs", name: "docs", kind: "folder" as const },
  { id: 50, path: "assets", name: "assets", kind: "folder" as const },
];

let settings: Settings = { compact: false, theme: "light" };

export const mockService: OrganizerService = {
  async search(query: string, kind: KindFilter = "all"): Promise<IndexedFile[]> {
    const q = query.trim().toLowerCase();
    return FILES.filter((f) => {
      if (kind !== "all" && f.kind !== kind) {
        return false;
      }
      if (q.length === 0) {
        return true;
      }
      return f.name.toLowerCase().includes(q) || f.path.toLowerCase().includes(q);
    });
  },
  async list(): Promise<IndexedFile[]> {
    return FILES;
  },
  async indexFolder(root: string): Promise<IndexSummary> {
    if (root.trim().length === 0) {
      throw new Error("enter a valid folder path");
    }
    return { entries: FILES.length, removals: 0 };
  },
  async getSettings(): Promise<Settings> {
    return { ...settings };
  },
  async updateSettings(next: Partial<Settings>): Promise<Settings> {
    settings = { ...settings, ...next };
    return { ...settings };
  },
  async getProgress(): Promise<ProgressInfo> {
    return { indexed: 12, total: TOTAL, phase: "idle", error: null };
  },
  openFile(): Promise<void> {
    return Promise.resolve();
  },
  revealFile(): Promise<void> {
    return Promise.resolve();
  },
};
