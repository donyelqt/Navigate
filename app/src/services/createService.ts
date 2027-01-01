import { invoke } from "@tauri-apps/api/core";
import { mockService } from "./mock";
import type { OrganizerService } from "./organizerService";
import { createTauriOrganizerService } from "./tauriAdapter";

function hasTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function createDefaultOrganizerService(): OrganizerService {
  if (!hasTauriRuntime()) {
    return mockService;
  }
  return createTauriOrganizerService((cmd, args) => invoke(cmd, args));
}
