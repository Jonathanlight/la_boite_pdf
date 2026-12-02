/**
 * Réglages de chaque outil traité par l'écran générique (`ToolScreen`) :
 * composant d'options, valeurs par défaut, suffixe et particularités.
 */
import type { ComponentType } from "react";

import { CROP_DEFAULTS, CropOptions } from "./crop/CropOptions";
import { MERGE_DEFAULTS, MergeOptions } from "./merge/MergeOptions";
import { PAGE_NUMBER_DEFAULTS, PageNumberOptions } from "./page_numbers/PageNumberOptions";
import { ROTATE_DEFAULTS, RotateOptions } from "./rotate/RotateOptions";
import { SPLIT_DEFAULTS, SplitOptions } from "./split/SplitOptions";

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
}

export const TOOL_UI: Record<string, ToolUi> = {
  rotate: { Options: RotateOptions, defaults: ROTATE_DEFAULTS, suffix: "_pivote" },
  merge: { Options: MergeOptions, defaults: MERGE_DEFAULTS, suffix: "_fusion", combined: true, minFiles: 2 },
  split: { Options: SplitOptions, defaults: SPLIT_DEFAULTS, suffix: "", multiOutput: true },
  page_numbers: { Options: PageNumberOptions, defaults: PAGE_NUMBER_DEFAULTS, suffix: "_numerote" },
  crop: { Options: CropOptions, defaults: CROP_DEFAULTS, suffix: "_rogne" },
};
