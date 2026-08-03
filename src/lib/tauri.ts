import { invoke as rawInvoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export interface AuthState {
  hasKey: boolean;
  prefix: string | null;
  apiUrl: string;
}

export interface FdaStatus {
  granted: boolean;
  reason?: string;
}

export interface ImportProgress {
  source: "imessage" | "whatsapp" | "telegram";
  phase: "scanning" | "decoding" | "transcribing" | "uploading" | "done" | "error";
  read: number;
  uploaded: number;
  processed?: number; // batches sent to server — moves even when all dupes
  errors: number;
  detail?: string;
}

export interface ImportResult {
  source: string;
  total: number;
  uploaded: number;
  skipped: number;
  errors: string[];
}

export interface ImportStat {
  count: number;
  lastImport: string | null;
}

export type ImportStats = Record<string, ImportStat>;

// ─── Tauri command wrappers ─────────────────────────────────────────────

export const tauri = {
  // Auth
  getAuthState: () => rawInvoke<AuthState>("get_auth_state"),
  getImportStats: () => rawInvoke<ImportStats>("get_import_stats"),
  setApiKey: (key: string, apiUrl?: string) => rawInvoke<AuthState>("set_api_key", { key, apiUrl }),
  clearApiKey: () => rawInvoke<void>("clear_api_key"),

  // Permissions
  fdaCheck: () => rawInvoke<FdaStatus>("fda_check"),
  openFdaSettings: () => rawInvoke<void>("open_fda_settings"),

  // Imports
  importImessage: (since: string | null, maxGroupSize: number) => rawInvoke<ImportResult>("import_imessage", { since, maxGroupSize }),
  importWhatsappDb: (since?: string | null, maxGroupSize?: number) => rawInvoke<ImportResult>("import_whatsapp_db", { since, maxGroupSize }),
  importWhatsappTxt: (paths: string[]) => rawInvoke<ImportResult>("import_whatsapp_txt", { paths }),
  importTelegram: (jsonPath: string) => rawInvoke<ImportResult>("import_telegram", { jsonPath }),
};

// ─── Event listeners ────────────────────────────────────────────────────

export function onImportProgress(handler: (p: ImportProgress) => void): Promise<UnlistenFn> {
  return listen<ImportProgress>("import:progress", (e) => handler(e.payload));
}
