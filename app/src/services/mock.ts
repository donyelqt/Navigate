export type { IndexedFile, Settings, ProgressInfo, KindFilter } from "./organizerService";
import type {
  IndexedFile,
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
  search(query: string, kind: KindFilter = "all"): IndexedFile[] {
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
  list(): IndexedFile[] {
    return FILES;
  },
  getSettings(): Settings {
    return { ...settings };
  },
  updateSettings(next: Partial<Settings>): void {
    settings = { ...settings, ...next };
  },
  getProgress(): ProgressInfo {
    return { indexed: 12, total: TOTAL };
  },
};
