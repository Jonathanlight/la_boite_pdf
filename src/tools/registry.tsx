/**
 * Réglages de chaque outil traité par l'écran générique (`ToolScreen`) :
 * composant d'options, valeurs par défaut, suffixe et particularités.
 */
import type { ComponentType } from "react";

import { COMPRESS_DEFAULTS, CompressOptions } from "./compress/CompressOptions";
import { CROP_DEFAULTS, CropOptions } from "./crop/CropOptions";
import { IMAGES_DEFAULTS, ImagesOptions } from "./images/ImagesOptions";
import { OCR_DEFAULTS, OcrOptions } from "./ocr/OcrOptions";
import { OfficeInfo } from "./office/OfficeInfo";
import { MERGE_DEFAULTS, MergeOptions } from "./merge/MergeOptions";
import { ExcelOptions, FROM_PDF_DEFAULTS, MarkdownOptions, PowerPointOptions, WordOptions } from "./from_pdf/FromPdfOptions";
import { SUMMARIZE_DEFAULTS, SummarizeOptions, TRANSLATE_DEFAULTS, TranslateOptions } from "./intelligence/IntelligenceOptions";
import { PDFA_DEFAULTS, PdfaOptions } from "./pdfa/PdfaOptions";
import { PDF_TO_IMAGES_DEFAULTS, PdfToImagesOptions } from "./pdf_to_images/PdfToImagesOptions";
import { PAGE_NUMBER_DEFAULTS, PageNumberOptions } from "./page_numbers/PageNumberOptions";
import { PROTECT_DEFAULTS, ProtectOptions, RepairInfo, UnlockInfo } from "./protect/ProtectOptions";
import { ROTATE_DEFAULTS, RotateOptions } from "./rotate/RotateOptions";
import { SPLIT_DEFAULTS, SplitOptions } from "./split/SplitOptions";
import { WATERMARK_DEFAULTS, WatermarkOptions } from "./watermark/WatermarkOptions";

export interface OptionsProps<T> {
  value: T;
  onChange: (v: T) => void;
  /** Fichiers prêts, dans l'ordre. */
  files: string[];
}

export interface ToolUi {
  // Chaque outil a son propre type d'options : le registre les efface.
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  Options: ComponentType<OptionsProps<any>>;
  defaults: unknown;
  suffix: string;
  /** Tous les fichiers forment une seule exécution (fusion). */
  combined?: boolean;
  /** Plusieurs fichiers produits par document : propose le ZIP. */
  multiOutput?: boolean;
  /** Nombre minimal de fichiers. */
  minFiles?: number;
  /** Les réglages sont complets (ex. mot de passe saisi). */
  ready?: (options: unknown) => boolean;
  /** Extensions acceptées (par défaut : PDF). */
  accepts?: string[];
  /** Composant externe nécessaire. */
  requires?: "qpdf" | "libreoffice" | "tesseract";
}

export const IMAGE_EXT = ["jpg", "jpeg", "png", "webp", "tif", "tiff", "heic", "heif"];
/** Outils PDF qui acceptent aussi des images : le cœur les met d'abord en page (A4). */
export const PDF_OR_IMAGES = ["pdf", ...IMAGE_EXT];

export const isImagePath = (path: string) => IMAGE_EXT.includes(path.split(".").pop()?.toLowerCase() ?? "");

export const TOOL_UI: Record<string, ToolUi> = {
  rotate: { Options: RotateOptions, defaults: ROTATE_DEFAULTS, suffix: "_pivote", accepts: PDF_OR_IMAGES },
  merge: { Options: MergeOptions, defaults: MERGE_DEFAULTS, suffix: "_fusion", combined: true, minFiles: 2, accepts: PDF_OR_IMAGES },
  split: { Options: SplitOptions, defaults: SPLIT_DEFAULTS, suffix: "", multiOutput: true },
  page_numbers: { Options: PageNumberOptions, defaults: PAGE_NUMBER_DEFAULTS, suffix: "_numerote", accepts: PDF_OR_IMAGES },
  crop: { Options: CropOptions, defaults: CROP_DEFAULTS, suffix: "_rogne" },
  compress: { Options: CompressOptions, defaults: COMPRESS_DEFAULTS, suffix: "_compresse", requires: "qpdf", accepts: PDF_OR_IMAGES },
  repair: { Options: RepairInfo, defaults: {}, suffix: "_repare", requires: "qpdf" },
  protect: {
    Options: ProtectOptions,
    defaults: PROTECT_DEFAULTS,
    suffix: "_protege",
    requires: "qpdf",
    ready: (o) => {
      const v = o as { user_password: string; owner_password: string };
      return v.user_password.length >= 4 || v.owner_password.length >= 4;
    },
    accepts: PDF_OR_IMAGES,
  },
  unlock: { Options: UnlockInfo, defaults: {}, suffix: "_deverrouille", requires: "qpdf" },
  images_to_pdf: {
    Options: ImagesOptions,
    defaults: IMAGES_DEFAULTS,
    suffix: "",
    combined: true,
    multiOutput: true,
    accepts: IMAGE_EXT,
  },
  word_to_pdf: { Options: OfficeInfo, defaults: {}, suffix: "", accepts: ["doc", "docx", "odt", "rtf", "fodt"], requires: "libreoffice" },
  powerpoint_to_pdf: { Options: OfficeInfo, defaults: {}, suffix: "", accepts: ["ppt", "pptx", "odp", "fodp"], requires: "libreoffice" },
  excel_to_pdf: { Options: OfficeInfo, defaults: {}, suffix: "", accepts: ["xls", "xlsx", "ods", "csv", "fods"], requires: "libreoffice" },
  pdf_to_markdown: { Options: MarkdownOptions, defaults: FROM_PDF_DEFAULTS, suffix: "" },
  pdf_to_word: { Options: WordOptions, defaults: FROM_PDF_DEFAULTS, suffix: "" },
  pdf_to_powerpoint: { Options: PowerPointOptions, defaults: FROM_PDF_DEFAULTS, suffix: "" },
  pdf_to_excel: { Options: ExcelOptions, defaults: FROM_PDF_DEFAULTS, suffix: "" },
  summarize: { Options: SummarizeOptions, defaults: SUMMARIZE_DEFAULTS, suffix: "_resume", ready: (o) => (o as { model: string }).model !== "" },
  translate: { Options: TranslateOptions, defaults: TRANSLATE_DEFAULTS, suffix: "_traduit", ready: (o) => (o as { model: string }).model !== "" },
  pdf_to_pdfa: { Options: PdfaOptions, defaults: PDFA_DEFAULTS, suffix: "_pdfa", accepts: PDF_OR_IMAGES },
  pdf_to_images: {
    Options: PdfToImagesOptions,
    defaults: PDF_TO_IMAGES_DEFAULTS,
    suffix: "",
    multiOutput: true,
    ready: (o) => (o as { dpi: number }).dpi >= 36 && (o as { dpi: number }).dpi <= 600,
  },
  ocr: { Options: OcrOptions, defaults: OCR_DEFAULTS, suffix: "_ocr", multiOutput: true, requires: "tesseract", accepts: PDF_OR_IMAGES },
  watermark: {
    Options: WatermarkOptions,
    defaults: WATERMARK_DEFAULTS,
    suffix: "_filigrane",
    ready: (o) => {
      const m = (o as { mark: { type: string; path?: string; text?: string } }).mark;
      return m.type === "text" ? (m.text ?? "").trim() !== "" : (m.path ?? "") !== "";
    },
    accepts: PDF_OR_IMAGES,
  },
};
