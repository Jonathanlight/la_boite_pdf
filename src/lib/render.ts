/**
 * Documents ouverts et miniatures, avec des caches bornés : on peut faire
 * défiler un PDF de 1 000 pages sans garder 1 000 images en mémoire.
 */
import * as pdfjs from "pdfjs-dist";

import { usePasswords } from "@/stores/passwords";

import { openPdf, type PDFDocumentProxy, type PDFPageProxy } from "./pdf";

const MAX_DOCS = 6;
const MAX_THUMBS = 400;

const docs = new Map<string, Promise<PDFDocumentProxy>>();

export class PasswordDeclined extends Error {
  constructor(readonly path: string) {
    super("mot de passe non fourni");
  }
}

async function openWithPassword(path: string): Promise<PDFDocumentProxy> {
  let password = usePasswords.getState().get(path);
  for (;;) {
    try {
      return await openPdf(path, password !== undefined ? { password } : {});
    } catch (e) {
      if (!(e instanceof pdfjs.PasswordException)) throw e;
      const wrong = e.code === pdfjs.PasswordResponses.INCORRECT_PASSWORD;
      const answer = await usePasswords.getState().request(path, wrong);
      if (answer === null) throw new PasswordDeclined(path);
      password = answer;
    }
  }
}

/** Document partagé entre la visionneuse et les miniatures. */
export function getDocument(path: string): Promise<PDFDocumentProxy> {
  const cached = docs.get(path);
  if (cached) {
    // Remonte en tête de la file LRU.
    docs.delete(path);
    docs.set(path, cached);
    return cached;
  }
  const promise = openWithPassword(path);
  promise.catch(() => docs.delete(path));
  docs.set(path, promise);
  while (docs.size > MAX_DOCS) {
    const [oldest, p] = docs.entries().next().value as [string, Promise<PDFDocumentProxy>];
    docs.delete(oldest);
    void p.then((d) => d.loadingTask.destroy()).catch(() => undefined);
  }
  return promise;
}

export function forgetDocument(path: string) {
  const p = docs.get(path);
  docs.delete(path);
  void p?.then((d) => d.loadingTask.destroy()).catch(() => undefined);
  for (const key of thumbs.keys()) {
    if (key.startsWith(`${path}#`)) dropThumb(key);
  }
}

/** Rendu d'une page dans un canvas, à la largeur CSS demandée. */
export function renderPage(page: PDFPageProxy, canvas: HTMLCanvasElement, cssWidth: number) {
  const base = page.getViewport({ scale: 1 });
  const ratio = window.devicePixelRatio || 1;
  const viewport = page.getViewport({ scale: (cssWidth / base.width) * ratio });
  canvas.width = Math.floor(viewport.width);
  canvas.height = Math.floor(viewport.height);
  canvas.style.width = `${cssWidth}px`;
  canvas.style.height = `${(viewport.height / ratio).toFixed(1)}px`;
  return page.render({ canvas, viewport });
}

const thumbs = new Map<string, Promise<string>>();

function dropThumb(key: string) {
  const p = thumbs.get(key);
  thumbs.delete(key);
  void p?.then((url) => {
    URL.revokeObjectURL(url);
  });
}

/** URL d'une miniature (objet blob), mise en cache. */
export function getThumbnail(path: string, pageNumber: number, width: number): Promise<string> {
  const key = `${path}#${pageNumber}@${width}`;
  const cached = thumbs.get(key);
  if (cached) return cached;
  const promise = (async () => {
    const doc = await getDocument(path);
    const page = await doc.getPage(pageNumber);
    const canvas = document.createElement("canvas");
    await renderPage(page, canvas, width).promise;
    page.cleanup();
    const blob = await new Promise<Blob | null>((r) => {
      canvas.toBlob(r, "image/png");
    });
    if (!blob) throw new Error("miniature vide");
    return URL.createObjectURL(blob);
  })();
  promise.catch(() => thumbs.delete(key));
  thumbs.set(key, promise);
  while (thumbs.size > MAX_THUMBS) {
    const oldest = thumbs.keys().next().value as string;
    dropThumb(oldest);
  }
  return promise;
}
