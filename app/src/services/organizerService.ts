export interface IndexedFile {
  id: number;
  path: string;
  name: string;
  kind: "file" | "folder";
}

export interface Settings {
  compact: boolean;
  theme: "light" | "dark";
}

export type ProgressPhase = "idle" | "scanning" | "indexing";

export interface ProgressInfo {
  indexed: number;
  total: number;
  phase: ProgressPhase;
  error: string | null;
}

export interface IndexSummary {
  entries: number;
  removals: number;
}

export type KindFilter = "all" | "file" | "folder";

export interface OrganizerService {
  search(query: string, kind?: KindFilter): Promise<IndexedFile[]>;
  list(): Promise<IndexedFile[]>;
  indexFolder(root: string): Promise<IndexSummary>;
  getSettings(): Promise<Settings>;
  updateSettings(settings: Partial<Settings>): Promise<Settings>;
  getProgress(): Promise<ProgressInfo>;
  openFile(path: string): Promise<void>;
  revealFile(path: string): Promise<void>;
}
