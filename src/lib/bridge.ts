/**
 * Pont typé vers les commandes Rust (src-tauri/src/commands.rs).
 * Les types reflètent la sérialisation serde côté Rust.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";

export type Category =
  | "workflow"
  | "organize"
  | "optimize"
  | "convert"
  | "edit"
  | "security"
  | "intelligence";

export interface ToolInfo {
  id: string;
  category: Category;
  input_mode: "per_file" | "all";
  accepts: string[];
  default_suffix: string;
  default_options: unknown;
}

export interface InputFile {
  path: string;
  /** Transmis à Rust uniquement ; jamais persisté côté interface. */
  password?: string;
}

export interface OutputSettings {
  dir?: string | null;
  suffix?: string | null;
}

export interface ErrorPayload {
  code: string;
  message: string;
}

export interface PdfInfo {
  page_count: number;
  version: string;
  encrypted: boolean;
  has_digital_signature: boolean;
  has_acroform: boolean;
}

export interface SidecarStatus {
  id: "qpdf" | "tesseract" | "libreoffice";
  found: boolean;
  path: string | null;
  version: string | null;
  bundled: boolean;
  used_by: string[];
}

export type JobEvent =
  | { type: "task_started"; job: string; task: number }
  | { type: "task_progress"; job: string; task: number; done: number; total: number }
  | { type: "task_succeeded"; job: string; task: number; outputs: string[]; warnings: string[] }
  | { type: "task_failed"; job: string; task: number; error: ErrorPayload }
  | {
      type: "job_finished";
      job: string;
      succeeded: number;
      failed: number;
      cancelled: boolean;
      elapsed_ms: number;
    };

export type ItemKind = "signature" | "initials" | "stamp" | "certificate";

export interface ItemMeta {
  id: string;
  kind: ItemKind;
  name: string;
  created_at: number;
  last_used_at: number | null;
  favorite: boolean;
  attrs: { ink?: string; [k: string]: unknown };
}

export type LockMode = "none" | "password" | "biometric";

export interface VaultStatus {
  mode: LockMode;
  locked: boolean;
  auto_lock_minutes: number;
  biometric_available: boolean;
}

export interface Anchor {
  kind: "field" | "line" | "label";
  x: number;
  y: number;
  width: number;
  height: number;
  text?: string;
}

export interface Vectorized {
  svg: string;
  threshold: number;
  paths: number;
  preview_png?: string;
}

export interface VectorizeOptions {
  threshold?: number | null;
  crop?: [number, number, number, number] | null;
  preview?: boolean;
}

export function isErrorPayload(e: unknown): e is ErrorPayload {
  return typeof e === "object" && e !== null && "code" in e && "message" in e;
}

export const bridge = {
  listTools: () => invoke<ToolInfo[]>("list_tools"),
  sidecarStatus: () => invoke<SidecarStatus[]>("sidecar_status"),
  inspectPdf: (input: InputFile) => invoke<PdfInfo>("inspect_pdf", { input }),
  submitJob: (toolId: string, inputs: InputFile[], options: unknown, output: OutputSettings) =>
    invoke<string>("submit_job", { toolId, inputs, options, output }),
  cancelJob: (job: string) => invoke<boolean>("cancel_job", { job }),
  pdfSize: (path: string) => invoke<number>("pdf_size", { path }),
  readPdfRange: async (path: string, offset: number, length: number) =>
    new Uint8Array(await invoke<ArrayBuffer>("read_pdf_range", { path, offset, length })),
  revealInFolder: (path: string) => invoke<null>("reveal_in_folder", { path }),
  pickFiles: (extensions: string[], multiple = true) =>
    invoke<string[]>("pick_files", { extensions, multiple }),
  pickFolder: () => invoke<string | null>("pick_folder"),
  pickSavePath: (defaultName: string, extension: string) =>
    invoke<string | null>("pick_save_path", { defaultName, extension }),
  recentFiles: () => invoke<string[]>("recent_files"),
  addRecent: (path: string) => invoke<null>("add_recent", { path }),
  detectAnchors: (input: InputFile, page: number) => invoke<Anchor[]>("detect_anchors", { input, page }),
  vectorize: (path: string, options: VectorizeOptions) =>
    invoke<Vectorized>("vectorize_signature", { path, options }),

  vaultStatus: () => invoke<VaultStatus>("vault_status"),
  vaultUnlock: (password?: string) => invoke<null>("vault_unlock", { password: password ?? null }),
  vaultLock: () => invoke<null>("vault_lock"),
  vaultActivity: () => invoke<null>("vault_activity"),
  vaultList: () => invoke<ItemMeta[]>("vault_list"),
  vaultGet: (id: string) => invoke<string>("vault_get", { id }),
  vaultAdd: (item: { kind: ItemKind; name: string; svg: string; attrs: Record<string, unknown>; favorite: boolean }) =>
    invoke<ItemMeta>("vault_add", { item }),
  vaultUpdate: (
    id: string,
    patch: { name?: string; favorite?: boolean; kind?: ItemKind; attrs?: Record<string, unknown> },
  ) => invoke<ItemMeta>("vault_update", { id, patch }),
  vaultTouch: (id: string) => invoke<null>("vault_touch", { id }),
  vaultDuplicate: (id: string, suffix: string) => invoke<ItemMeta>("vault_duplicate", { id, suffix }),
  vaultDelete: (id: string) => invoke<null>("vault_delete", { id }),
  vaultReorder: (order: string[]) => invoke<null>("vault_reorder", { order }),
  vaultSetLock: (mode: LockMode, password: string | null, autoLockMinutes: number) =>
    invoke<null>("vault_set_lock", { mode, password, autoLockMinutes }),
  vaultExport: (path: string, password: string) => invoke<null>("vault_export", { path, password }),
  vaultImport: (path: string, password: string) => invoke<number>("vault_import", { path, password }),
  onVaultLocked: (cb: () => void): Promise<UnlistenFn> =>
    listen("vault-locked", () => {
      cb();
    }),
  onJobEvent: (cb: (e: JobEvent) => void): Promise<UnlistenFn> =>
    listen<JobEvent>("job-event", (e) => {
      cb(e.payload);
    }),
};
