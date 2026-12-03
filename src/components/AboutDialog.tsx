/** « À propos » : version, principe 100 % local et mentions de licence. */
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { getVersion } from "@tauri-apps/api/app";

import { Logo } from "./Logo";
import { Modal } from "./Modal";

/** Composants tiers distribués avec l'app (voir docs/DEPENDENCIES.md). */
const COMPONENTS: [string, string, string?][] = [
  ["PDFium", "BSD-3-Clause"],
  ["pdf.js", "Apache-2.0"],
  ["qpdf", "Apache-2.0"],
  ["Tesseract OCR + tessdata", "Apache-2.0"],
  ["LibreOffice", "MPL-2.0", "processus séparé, non modifié / separate, unmodified process"],
  ["lopdf, pdfium-render, image, RustCrypto…", "MIT / Apache-2.0"],
  ["mozjpeg / libjpeg", "IJG / BSD / zlib", "This software is based in part on the work of the Independent JPEG Group."],
  ["Polices Liberation (PDF/A, traduction)", "SIL OFL 1.1"],
  ["Polices manuscrites (Caveat, Dancing Script, Great Vibes, Allura, Kalam, Homemade Apple, Mrs Saint Delafield, Sacramento)", "SIL OFL 1.1 / Apache-2.0"],
  ["Inter", "SIL OFL 1.1"],
  ["Tauri, React, Zustand, i18next, perfect-freehand", "MIT / Apache-2.0"],
];

export function AboutDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { t } = useTranslation();
  const [version, setVersion] = useState("");
  useEffect(() => {
    if (open) void getVersion().then(setVersion, () => undefined);
  }, [open]);
  return (
    <Modal open={open} onClose={onClose} title={t("about.title")} width={520}>
      <div className="flex flex-col gap-4 text-[13px]">
        <div className="flex items-center gap-3">
          <Logo size={44} />
          <div>
            <p className="text-base font-bold">{t("app.name")}</p>
            <p className="text-muted">{t("about.version", { version })}</p>
          </div>
        </div>
        <p className="leading-relaxed text-muted">{t("about.principle")}</p>
        <section className="flex flex-col gap-1.5">
          <h3 className="font-semibold">{t("about.licenses")}</h3>
          <ul className="max-h-64 overflow-y-auto rounded-lg border border-line" data-selectable>
            {COMPONENTS.map(([name, license, note]) => (
              <li key={name} className="flex flex-col gap-0.5 border-b border-line px-3 py-2 last:border-b-0">
                <span className="flex gap-2"><span className="font-medium">{name}</span><span className="ml-auto shrink-0 text-subtle">{license}</span></span>
                {note && <span className="text-xs text-muted">{note}</span>}
              </li>
            ))}
          </ul>
          <p className="text-xs text-subtle">{t("about.license_files")}</p>
        </section>
      </div>
    </Modal>
  );
}
