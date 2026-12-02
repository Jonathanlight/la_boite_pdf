/**
 * Chargement des PDF dans pdf.js, par plages d'octets lues via Rust :
 * un fichier de plusieurs centaines de Mo n'est jamais chargé en entier
 * dans la webview. Les ressources (polices, CMaps, WASM) sont locales.
 */
import * as pdfjs from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";

import { bridge } from "./bridge";

pdfjs.GlobalWorkerOptions.workerSrc = workerUrl;

/** Taille des blocs demandés à Rust. */
const CHUNK = 1 << 20;
/** En dessous de ce seuil, on lit le fichier d'un coup. */
const SMALL_FILE = 4 << 20;

class TauriRangeTransport extends pdfjs.PDFDataRangeTransport {
  constructor(
    private readonly path: string,
    length: number,
  ) {
    super(length, null);
  }

  override requestDataRange(begin: number, end: number): void {
    bridge
      .readPdfRange(this.path, begin, end - begin)
      .then((chunk) => {
        this.onDataRange(begin, chunk);
      })
      .catch((err: unknown) => {
        console.error("lecture du PDF impossible", err);
        this.abort();
      });
  }
}

export interface OpenOptions {
  password?: string;
}

export async function openPdf(path: string, opts: OpenOptions = {}) {
  const length = await bridge.pdfSize(path);
  const common = {
    cMapUrl: "/pdfjs/cmaps/",
    cMapPacked: true,
    standardFontDataUrl: "/pdfjs/standard_fonts/",
    wasmUrl: "/pdfjs/wasm/",
    iccUrl: "/pdfjs/iccs/",
    isEvalSupported: false,
    ...(opts.password !== undefined ? { password: opts.password } : {}),
  };
  if (length <= SMALL_FILE) {
    const data = await bridge.readPdfRange(path, 0, length);
    return pdfjs.getDocument({ ...common, data }).promise;
  }
  return pdfjs.getDocument({
    ...common,
    range: new TauriRangeTransport(path, length),
    rangeChunkSize: CHUNK,
    disableAutoFetch: true,
    disableStream: true,
  }).promise;
}

export function isPasswordError(e: unknown): boolean {
  return e instanceof pdfjs.PasswordException;
}

export type { PDFDocumentProxy, PDFPageProxy } from "pdfjs-dist";
