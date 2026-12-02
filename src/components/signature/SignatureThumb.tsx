import { useEffect, useState } from "react";

import { svgDataUrl } from "@/lib/signature/svg";
import { useVault } from "@/stores/vault";

/** Aperçu d'un élément de la bibliothèque, à l'encre voulue. */
export function SignatureThumb({ id, color, className }: { id: string; color: string; className?: string }) {
  const svgOf = useVault((s) => s.svg);
  const cached = useVault((s) => s.svgs[id]);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    if (!cached) {
      svgOf(id).catch(() => {
        setFailed(true);
      });
    }
  }, [id, cached, svgOf]);

  if (!cached) {
    return <div className={`animate-pulse rounded bg-sunken ${failed ? "bg-danger-soft" : ""} ${className ?? ""}`} />;
  }
  return <img src={svgDataUrl(cached, color)} alt="" draggable={false} className={`object-contain ${className ?? ""}`} />;
}
