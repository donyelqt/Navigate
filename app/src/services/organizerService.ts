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

export interface ProgressInfo {
  indexed: number;
  total: number;
}

export type KindFilter = "all" | "file" | "folder";

export interface OrganizerService {
  search(query: string, kind?: KindFilter): IndexedFile[];
  list(): IndexedFile[];
  getSettings(): Settings;
  updateSettings(settings: Partial<Settings>): void;
  getProgress(): ProgressInfo;
}
