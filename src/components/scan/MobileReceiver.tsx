/**
 * Réception de photos depuis le téléphone : QR code vers un serveur local
 * temporaire. Le serveur s'arrête quand le composant disparaît.
 */
import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";

import { bridge, isErrorPayload } from "@/lib/bridge";

export function MobileReceiver({ onFile, onClose }: { onFile: (path: string) => void; onClose: () => void }) {
  const { t } = useTranslation();
  const [info, setInfo] = useState<{ url: string; qr_svg: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [count, setCount] = useState(0);

  useEffect(() => {
    let alive = true;
    bridge.mobileStart().then(
      (i) => {
        if (alive) setInfo(i);
      },
      (e: unknown) => {
        if (alive) setError(isErrorPayload(e) ? e.message : String(e));
      },
    );
    const un = bridge.onMobileUpload((path) => {
      setCount((c) => c + 1);
      onFile(path);
    });
    return () => {
      alive = false;
      void bridge.mobileStop();
      void un.then((f) => { f(); });
    };
  }, [onFile]);

  return (
    <div className="flex flex-col items-center gap-3 rounded-xl border border-line bg-surface p-4 text-center text-[13px]">
      {error ? (
        <p role="alert" className="text-danger">{t("scan.mobile_error", { message: error })}</p>
      ) : !info ? (
        <p className="text-muted">…</p>
      ) : (
        <>
          <img src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(info.qr_svg)}`} alt={t("scan.qr_alt")} className="size-44 rounded-lg bg-white p-1" />
          <p className="font-medium">{t("scan.mobile_steps")}</p>
          <code className="max-w-full break-all rounded bg-sunken px-2 py-1 text-[11px] text-muted" data-selectable>{info.url}</code>
          <p className="text-xs text-subtle">{t("scan.mobile_security")}</p>
          {count > 0 && <p className="text-success">{t("scan.received", { count })}</p>}
        </>
      )}
      <button type="button" onClick={onClose} className="h-8 rounded-lg border border-line-strong px-3 hover:bg-sunken">{t("scan.mobile_stop")}</button>
    </div>
  );
}
