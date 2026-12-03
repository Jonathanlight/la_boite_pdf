/**
 * Catalogue des outils affichés à l'accueil. `milestone` indique le jalon où
 * l'outil devient disponible ; un outil sans implémentation Rust est affiché
 * grisé, avec une mention « Bientôt ».
 */
import type { Category } from "@/lib/bridge";

export interface ToolEntry {
  id: string;
  category: Exclude<Category, "workflow"> | "workflow";
  /** Chemin SVG (trait, 24×24). */
  icon: string;
  milestone: number;
  featured?: boolean;
}

/** Outils réellement branchés (présents dans le registre Rust). */
export const IMPLEMENTED = new Set(["rotate", "sign", "merge", "split", "organize", "page_numbers", "crop", "compress", "repair", "protect", "unlock", "watermark", "images_to_pdf", "word_to_pdf", "powerpoint_to_pdf", "excel_to_pdf", "html_to_pdf", "ocr", "edit", "forms", "redact", "compare", "pdf_to_images", "pdf_to_pdfa", "pdf_to_markdown", "pdf_to_word", "pdf_to_powerpoint", "pdf_to_excel", "workflows", "scan", "summarize", "translate", "assistant"]);

export const CATALOG: ToolEntry[] = [
  { id: "sign", category: "security", milestone: 1, featured: true, icon: "M4 20h4L19 9l-4-4L4 16zM13 7l4 4M3 21h18" },
  { id: "workflows", category: "workflow", milestone: 8, icon: "M5 6h4v4H5zM15 14h4v4h-4zM9 8h4a2 2 0 0 1 2 2v4" },

  { id: "merge", category: "organize", milestone: 3, icon: "M4 6h7v12H4zM13 6h7v12h-7z" },
  { id: "split", category: "organize", milestone: 3, icon: "M6 3v18M18 3v18M6 12h12" },
  { id: "organize", category: "organize", milestone: 3, icon: "M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z" },
  { id: "rotate", category: "organize", milestone: 0, icon: "M20 12a8 8 0 1 1-3-6.2M20 4v5h-5" },
  { id: "page_numbers", category: "organize", milestone: 3, icon: "M6 3h9l4 4v14H6zM10 17h4M12 13v4" },
  { id: "crop", category: "organize", milestone: 3, icon: "M6 2v16h16M2 6h16v16" },
  { id: "scan", category: "organize", milestone: 8, icon: "M4 7V4h3M17 4h3v3M20 17v3h-3M7 20H4v-3M4 12h16" },

  { id: "compress", category: "optimize", milestone: 4, icon: "M8 3l4 4 4-4M8 21l4-4 4 4M4 12h16" },
  { id: "repair", category: "optimize", milestone: 4, icon: "M14.7 6.3a4 4 0 0 0-5.4 5.4L3 18l3 3 6.3-6.3a4 4 0 0 0 5.4-5.4l-2.5 2.5-2.4-.6-.6-2.4z" },
  { id: "ocr", category: "optimize", milestone: 5, icon: "M4 7V4h3M17 4h3v3M20 17v3h-3M7 20H4v-3M8 10h8M8 14h5" },

  { id: "images_to_pdf", category: "convert", milestone: 5, icon: "M4 5h16v14H4zM4 15l5-5 4 4 3-3 4 4" },
  { id: "word_to_pdf", category: "convert", milestone: 5, icon: "M6 3h9l4 4v14H6zM9 12l1.5 5 1.5-4 1.5 4 1.5-5" },
  { id: "powerpoint_to_pdf", category: "convert", milestone: 5, icon: "M6 3h9l4 4v14H6zM10 17v-6h2.5a2 2 0 0 1 0 4H10" },
  { id: "excel_to_pdf", category: "convert", milestone: 5, icon: "M6 3h9l4 4v14H6zM9.5 11l5 6M14.5 11l-5 6" },
  { id: "html_to_pdf", category: "convert", milestone: 5, icon: "M8 8l-4 4 4 4M16 8l4 4-4 4M13.5 6l-3 12" },
  { id: "pdf_to_images", category: "convert", milestone: 7, icon: "M4 5h16v14H4zM8.5 10.5a1.5 1.5 0 1 0 0-.01M20 15l-5-5-8 9" },
  { id: "pdf_to_word", category: "convert", milestone: 7, icon: "M6 3h9l4 4v14H6zM9 11h6M9 15h6" },
  { id: "pdf_to_powerpoint", category: "convert", milestone: 7, icon: "M3 5h18v12H3zM8 21h8M12 17v4" },
  { id: "pdf_to_excel", category: "convert", milestone: 7, icon: "M4 4h16v16H4zM4 10h16M4 15h16M10 4v16" },
  { id: "pdf_to_pdfa", category: "convert", milestone: 7, icon: "M6 3h9l4 4v14H6zM9 17l3-7 3 7M10 15h4" },
  { id: "pdf_to_markdown", category: "convert", milestone: 7, icon: "M4 7h16v10H4zM7 14V10l2 2 2-2v4M15 10v4M13.5 12.5L15 14l1.5-1.5" },

  { id: "edit", category: "edit", milestone: 6, icon: "M4 20h4L19 9l-4-4L4 16zM13 7l4 4" },
  { id: "watermark", category: "edit", milestone: 4, icon: "M12 3c4 5 6 8 6 11a6 6 0 0 1-12 0c0-3 2-6 6-11z" },
  { id: "forms", category: "edit", milestone: 6, icon: "M4 4h16v16H4zM8 9h8M8 13h4M15 13l1 1 2-2" },

  { id: "protect", category: "security", milestone: 4, icon: "M6 11h12v9H6zM9 11V8a3 3 0 0 1 6 0v3" },
  { id: "unlock", category: "security", milestone: 4, icon: "M6 11h12v9H6zM9 11V8a3 3 0 0 1 5.8-1" },
  { id: "redact", category: "security", milestone: 6, icon: "M4 6h16M4 12h10M4 18h16M16 10h4v4h-4z" },
  { id: "compare", category: "security", milestone: 7, icon: "M4 4h7v16H4zM13 4h7v16h-7zM7 9h1M16 12h1" },

  { id: "assistant", category: "intelligence", milestone: 10, icon: "M12 3l1.8 4.6L18 9.4l-4.2 1.8L12 16l-1.8-4.8L6 9.4l4.2-1.8zM18.5 15l.8 2 2 .8-2 .8-.8 2-.8-2-2-.8 2-.8zM5.5 15l.6 1.4 1.4.6-1.4.6-.6 1.4-.6-1.4L3.5 17l1.4-.6z" },
  { id: "summarize", category: "intelligence", milestone: 9, icon: "M4 6h16M4 10h12M4 14h16M4 18h8" },
  { id: "translate", category: "intelligence", milestone: 9, icon: "M4 5h8M8 3v2M5 13c3-2 5-5 5-8M7 9c1 2 3 3.5 5 4M13 21l4-9 4 9M14.5 18h5" },
];

export function isAvailable(id: string): boolean {
  return IMPLEMENTED.has(id);
}

export const CATEGORY_ORDER = [
  "all",
  "workflow",
  "organize",
  "optimize",
  "convert",
  "edit",
  "security",
  "intelligence",
] as const;

export type CategoryFilter = (typeof CATEGORY_ORDER)[number];
