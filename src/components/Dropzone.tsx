/**
 * Zone de dépôt. Le glisser-déposer passe par la webview Tauri, qui fournit
 * les chemins réels des fichiers. Une seule zone est active à la fois.
 */
import { open } from "@tauri-apps/plugin-dialog";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "./Icon";

function hasExtension(path: string, accepts: string[]) {
  const ext = path.split(".").pop()?.toLowerCase() ?? "";
  return accepts.includes(ext);
}

export function useFileDrop(accepts: string[], onFiles: (paths: string[]) => void) {
  const [hovering, setHovering] = useState(false);
  const [rejected, setRejected] = useState(0);
  const key = accepts.join(",");

  useEffect(() => {
    const allowed = key.split(",");
    const unlisten = getCurrentWebview().onDragDropEvent((event) => {
      const p = event.payload;
      if (p.type === "enter" || p.type === "over") setHovering(true);
      else if (p.type === "leave") setHovering(false);
      else {
        setHovering(false);
        const ok = p.paths.filter((f) => hasExtension(f, allowed));
        setRejected(p.paths.length - ok.length);
        if (ok.length > 0) onFiles(ok);
      }
    });
    return () => {
      void unlisten.then((f) => {
        f();
      });
    };
  }, [key, onFiles]);

  const choose = async () => {
    const picked = await open({
      multiple: true,
      filters: [{ name: accepts.map((a) => a.toUpperCase()).join(", "), extensions: accepts }],
    });
    if (picked && picked.length > 0) {
      setRejected(0);
      onFiles(picked);
    }
  };

  return { hovering, rejected, choose };
}

export function Dropzone({
  accepts,
  hovering,
  rejected,
  onChoose,
  compact = false,
  children,
}: {
  accepts: string[];
  hovering: boolean;
  rejected: number;
  onChoose: () => void;
  compact?: boolean;
  children?: ReactNode;
}) {
  const { t } = useTranslation();
  return (
    <div
      className={`relative flex flex-col items-center justify-center gap-3 rounded-2xl border-2 border-dashed text-center transition-colors ${
        hovering ? "border-accent bg-accent-soft" : "border-line-strong bg-surface-2"
      } ${compact ? "px-4 py-5" : "min-h-[320px] flex-1 px-8 py-12"}`}
    >
      {!compact && (
        <span className="flex size-14 items-center justify-center rounded-2xl bg-accent-soft text-accent-text">
          <Icon d={ICONS.upload} size={26} />
        </span>
      )}
      <p className={`font-semibold ${compact ? "text-sm" : "text-lg"}`}>
        {hovering ? t("dropzone.release") : t("dropzone.title")}
      </p>
      {!hovering && (
        <>
          <span className="text-xs text-subtle">{t("dropzone.or")}</span>
          <button
            type="button"
            onClick={onChoose}
            className="h-10 rounded-[10px] bg-accent px-5 text-sm font-semibold text-on-accent transition-colors hover:bg-accent-hover"
          >
            {t("dropzone.choose")}
          </button>
          <p className="text-xs text-subtle">
            {t("dropzone.accepts", { formats: accepts.map((a) => a.toUpperCase()).join(", ") })}
          </p>
        </>
      )}
      {rejected > 0 && (
        <p role="status" className="text-xs font-medium text-danger">
          {t("dropzone.rejected", { count: rejected })}
        </p>
      )}
      {children}
    </div>
  );
}
