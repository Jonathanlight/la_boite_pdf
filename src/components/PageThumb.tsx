import { useEffect, useState } from "react";

import { getThumbnail } from "@/lib/render";

/**
 * Miniature d'une page, rendue à la demande. Elle n'est montée que si elle
 * est visible (virtualisation assurée par le parent).
 */
export function PageThumb({
  path,
  page,
  width,
  ratio = 1.414,
  label,
}: {
  path: string;
  page: number;
  width: number;
  /** Hauteur / largeur attendue, pour réserver la place avant le rendu. */
  ratio?: number;
  label?: string;
}) {
  const key = `${path}#${page}@${width}`;
  // L'état est rattaché à sa clé : pas besoin de le réinitialiser quand la
  // page change, on ignore simplement un résultat qui n'est plus le bon.
  const [state, setState] = useState<{ key: string; url?: string; failed?: boolean }>({ key });

  useEffect(() => {
    let alive = true;
    getThumbnail(path, page, width).then(
      (url) => {
        if (alive) setState({ key, url });
      },
      () => {
        if (alive) setState({ key, failed: true });
      },
    );
    return () => {
      alive = false;
    };
  }, [key, path, page, width]);

  const url = state.key === key ? state.url : undefined;
  const failed = state.key === key && state.failed === true;

  return (
    <div
      className="relative overflow-hidden rounded-[3px] bg-white shadow-[0_1px_3px_rgb(0_0_0/0.18)]"
      style={{ width, height: url ? undefined : Math.round(width * ratio) }}
    >
      {url ? (
        <img src={url} alt={label ?? ""} width={width} className="animate-in block" draggable={false} />
      ) : (
        <div
          className={`absolute inset-0 ${failed ? "bg-danger-soft" : "animate-pulse bg-[#EDEDEA]"}`}
          aria-hidden="true"
        />
      )}
    </div>
  );
}
