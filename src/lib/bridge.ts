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
  zip?: boolean;
  keep_protection?: boolean;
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
  | { type: "task_succeeded"; job: string; task: number; outputs: string[]; warnings: string[]; reports: Record<string, unknown>[] }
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
  kind: "field" | "line" | "label" | "square";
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

export interface CertificateInfo {
  subject: string;
  common_name: string;
  issuer: string;
  serial: string;
  not_before: string;
  not_after: string;
  self_signed: boolean;
  test_certificate: boolean;
}

export interface SignatureReport {
  field: string;
  signer: CertificateInfo | null;
  signing_time: string | null;
  reason: string | null;
  location: string | null;
  sub_filter: string | null;
  intact: boolean;
  covers_whole_file: boolean;
  certificate_in_validity: boolean | null;
  algorithm: string | null;
  error: string | null;
}

export interface CertSignOptions {
  reason?: string | null;
  location?: string | null;
  contact?: string | null;
  appearance: unknown[];
}

export interface HtmlOptions {
  source: { kind: "file"; path: string } | { kind: "url"; url: string };
  paper: "a4" | "letter";
  landscape: boolean;
  margin_mm: number;
  viewport_width: number;
  hide_banners: boolean;
}

export type FieldKind = "text" | "checkbox" | "radio" | "list" | "combo" | "signature" | "button";

export interface FieldInfo {
  name: string;
  kind: FieldKind;
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
  value: string | null;
  options: string[];
  on_value: string | null;
  readonly: boolean;
  multiline: boolean;
}

export interface NewField {
  kind: FieldKind;
  name: string;
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
  options: string[];
  date: boolean;
}

export interface RedactZone {
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

export type RedactPattern =
  | { kind: "text"; value: string; ignore_case: boolean }
  | { kind: "regex"; value: string }
  | { kind: "email" }
  | { kind: "phone" }
  | { kind: "iban" };

export interface RedactMatch {
  page: number;
  text: string;
  zones: RedactZone[];
}

export interface Difference {
  kind: "added" | "removed" | "changed";
  old_text: string;
  new_text: string;
  old_page: number | null;
  new_page: number | null;
  old_zones: RedactZone[];
  new_zones: RedactZone[];
}

export interface Comparison {
  differences: Difference[];
  old_pages: number;
  new_pages: number;
  approximate: boolean;
}

export interface WorkflowStep {
  tool: string;
  options: unknown;
}

export interface SavedWorkflow {
  id: string;
  name: string;
  steps: WorkflowStep[];
  updated_at: number;
}

export type WatchEvent =
  | { type: "processed"; workflow: string; file: string; outputs: string[] }
  | { type: "failed"; workflow: string; file: string; message: string };

export interface ScanEnhance {
  crop: boolean;
  deskew: boolean;
  mode: "color" | "gray" | "black_white";
}

export interface OpenRequest {
  action: string | null;
  files: string[];
}

export interface Prefs {
  output_dir: string | null;
  language: "fr" | "en" | null;
  intelligence: boolean;
  auto_update: boolean;
}

export type AiProviderId = "anthropic" | "gemini" | "openai" | "qwen" | "mistral" | "deepseek" | "custom";

export interface AiProvider {
  id: AiProviderId;
  name: string;
  enabled: boolean;
  has_key: boolean;
  model: string;
  base_url: string | null;
  host: string;
}

export type AiTask = "improve" | "correct" | "rewrite" | "draft" | "summarize" | "translate";

export interface AiRequest {
  provider: AiProviderId;
  task: AiTask;
  instructions: string;
  language: string;
  text: string;
}

export interface AiPreview {
  provider: string;
  host: string;
  model: string;
  system: string;
  user: string;
  characters: number;
}

export interface TextBlock {
  page: number;
  rect: [number, number, number, number];
  size: number;
  heading: boolean;
  text: string;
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
  detectContentBox: (input: InputFile, page: number) =>
    invoke<[number, number, number, number] | null>("detect_content_box", { input, page }),
  findRedactions: (input: InputFile, patterns: RedactPattern[]) => invoke<RedactMatch[]>("find_redactions", { input, patterns }),
  comparePdfs: (old: InputFile, next: InputFile) => invoke<Comparison>("compare_pdfs", { old, new: next }),
  workflowList: () => invoke<SavedWorkflow[]>("workflow_list"),
  workflowSave: (id: string | null, workflow: { name: string; steps: WorkflowStep[] }) => invoke<SavedWorkflow>("workflow_save", { id, workflow }),
  workflowDelete: (id: string) => invoke<null>("workflow_delete", { id }),
  workflowExport: (id: string, path: string) => invoke<null>("workflow_export", { id, path }),
  workflowImport: (path: string) => invoke<SavedWorkflow>("workflow_import", { path }),
  workflowWatchStart: (id: string, folder: string) => invoke<string>("workflow_watch_start", { id, folder }),
  workflowWatchStop: (id: string) => invoke<boolean>("workflow_watch_stop", { id }),
  workflowWatching: () => invoke<string[]>("workflow_watching"),
  onWatchEvent: (cb: (e: WatchEvent) => void): Promise<UnlistenFn> =>
    listen<WatchEvent>("watch-event", (e) => {
      cb(e.payload);
    }),
  mobileStart: () => invoke<{ url: string; qr_svg: string }>("mobile_start"),
  mobileStop: () => invoke<null>("mobile_stop"),
  onMobileUpload: (cb: (path: string) => void): Promise<UnlistenFn> =>
    listen<string>("mobile-upload", (e) => {
      cb(e.payload);
    }),
  scanPreview: async (path: string, enhance: ScanEnhance) => new Uint8Array(await invoke<ArrayBuffer>("scan_preview", { path, enhance })),
  llmModels: () => invoke<{ name: string; size: number }[]>("llm_models", { port: null }),
  updateCheck: () => invoke<{ version: string; notes: string | null } | null>("update_check"),
  updateInstall: () => invoke<null>("update_install"),
  aiProviders: () => invoke<AiProvider[]>("ai_providers"),
  aiConfigure: (id: AiProviderId, config: { enabled: boolean; model: string; base_url: string | null }) => invoke<null>("ai_configure", { id, config }),
  aiSetKey: (id: AiProviderId, key: string) => invoke<null>("ai_set_key", { id, key }),
  aiForgetKey: (id: AiProviderId) => invoke<null>("ai_forget_key", { id }),
  aiModels: (id: AiProviderId) => invoke<string[]>("ai_models", { id }),
  aiPreview: (request: AiRequest) => invoke<AiPreview>("ai_preview", { request }),
  aiRun: (request: AiRequest) => invoke<string>("ai_run", { request }),
  aiRunLocal: (model: string, request: Omit<AiRequest, "provider"> & { provider: AiProviderId }) => invoke<string>("ai_run_local", { model, request }),
  pageBlocks: (input: InputFile) => invoke<TextBlock[]>("page_blocks", { input }),
  saveText: (path: string, text: string) => invoke<null>("save_text", { path, text }),
  prefsGet: () => invoke<Prefs>("prefs_get"),
  prefsSet: (prefs: Prefs) => invoke<Prefs>("prefs_set", { prefs }),
  launchRequest: () => invoke<OpenRequest | null>("launch_request"),
  onOpenFiles: (cb: (r: OpenRequest) => void): Promise<UnlistenFn> =>
    listen<OpenRequest>("open-files", (e) => {
      cb(e.payload);
    }),
  listFormFields: (input: InputFile) => invoke<FieldInfo[]>("list_form_fields", { input }),
  /** Image ouverte dans Signer ou Modifier : PDF temporaire (A4) à manipuler. */
  imageToPdf: (path: string) => invoke<string>("image_to_pdf", { path }),
  imagePreview: async (path: string) => new Uint8Array(await invoke<ArrayBuffer>("image_preview", { path })),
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
  certImport: (path: string, password: string) => invoke<ItemMeta>("cert_import", { path, password }),
  certCreateTest: (name: string, password: string) => invoke<ItemMeta>("cert_create_test", { name, password }),
  certSign: (input: InputFile, item: string, certPassword: string, options: CertSignOptions, output: OutputSettings) =>
    invoke<{ path: string }>("cert_sign", { request: { input, item, certPassword, options, output } }),
  verifySignatures: (input: InputFile) => invoke<SignatureReport[]>("verify_signatures", { input }),
  ocrLanguages: () => invoke<string[]>("ocr_languages"),
  htmlToPdf: (options: HtmlOptions, output: OutputSettings) => invoke<{ path: string }>("html_to_pdf", { options, output }),
  onVaultLocked: (cb: () => void): Promise<UnlistenFn> =>
    listen("vault-locked", () => {
      cb();
    }),
  onJobEvent: (cb: (e: JobEvent) => void): Promise<UnlistenFn> =>
    listen<JobEvent>("job-event", (e) => {
      cb(e.payload);
    }),
};
