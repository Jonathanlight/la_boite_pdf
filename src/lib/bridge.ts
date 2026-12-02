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
  onJobEvent: (cb: (e: JobEvent) => void): Promise<UnlistenFn> =>
    listen<JobEvent>("job-event", (e) => {
      cb(e.payload);
    }),
};
