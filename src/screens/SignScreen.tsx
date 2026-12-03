/**
 * Écran « Signer » : visionneuse avec calques, bibliothèque, éléments
 * associés (date, nom, texte, « Lu et approuvé », case), inspecteur,
 * enregistrement d'une copie signée et signature par lots.
 */
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useTranslation } from "react-i18next";

import { Icon, ICONS } from "@/components/Icon";
import { JobQueue } from "@/components/JobQueue";
import { PageGrid } from "@/components/PageGrid";
import { LockPanel } from "@/components/signature/LockPanel";
import { InkPicker, SignatureCreator, signerName } from "@/components/signature/SignatureCreator";
import { CertBadge } from "@/components/signature/Certificates";
import { DRAG_MIME, pageSize, SignOverlay } from "@/components/signature/SignOverlay";
import { SignatureThumb } from "@/components/signature/SignatureThumb";
import { VerifyPanel } from "@/components/signature/VerifyPanel";
import { Viewer, type OverlayArgs } from "@/components/Viewer";
import { bridge, isErrorPayload, type Anchor, type ItemMeta, type PdfInfo, type SignatureReport } from "@/lib/bridge";
import { getDocument } from "@/lib/render";
import { HAND_FONTS, textToSvg } from "@/lib/signature/fonts";
import { suggest } from "@/lib/signature/snap";
import { aspectOf, checkboxSvg } from "@/lib/signature/svg";
import { useJobs } from "@/stores/jobs";
import { usePasswords } from "@/stores/passwords";
import { newId, toSignOptions, useSigning, type ElementRole, type PlacedElement } from "@/stores/signing";
import { baseName, useUi } from "@/stores/ui";
import { useVault } from "@/stores/vault";
import { PDF_OR_IMAGES } from "@/tools/registry";

const DATE_FORMATS = ["dd/MM/yyyy", "d MMMM yyyy", "yyyy-MM-dd"] as const;

function formatDate(format: string, locale: string): string {
  const d = new Date();
  if (format === "yyyy-MM-dd") return d.toISOString().slice(0, 10);
  if (format === "d MMMM yyyy") return d.toLocaleDateString(locale, { day: "numeric", month: "long", year: "numeric" });
  return d.toLocaleDateString(locale, { day: "2-digit", month: "2-digit", year: "numeric" });
}

function parsePages(s: string): number[] {
  return s
    .split(/[,;\s]+/)
    .map((x) => Number.parseInt(x, 10))
    .filter((n) => Number.isInteger(n) && n > 0);
}

export function SignScreen({ path }: { path: string }) {
  const { t, i18n } = useTranslation();
  const go = useUi((s) => s.go);
  const vault = useVault();
  const signing = useSigning();
  const addJob = useJobs((s) => s.add);
  const [pages, setPages] = useState(0);
  const [current, setCurrent] = useState(1);
  const [goTo, setGoTo] = useState<{ page: number; seq: number }>();
  const [info, setInfo] = useState<PdfInfo | null>(null);
  const [incremental, setIncremental] = useState(false);
  const [ink, setInk] = useState("#2440C9");
  const [creating, setCreating] = useState(false);
  const [message, setMessage] = useState<{ ok: boolean; text: string; path?: string } | null>(null);
  const [mode, setMode] = useState<"visual" | "cert">("visual");
  const [certId, setCertId] = useState<string>("");
  const [reason, setReason] = useState("");
  const [location, setLocation] = useState("");
  const [contact, setContact] = useState("");
  const [visibleAppearance, setVisibleAppearance] = useState(true);
  const [certPassword, setCertPassword] = useState("");
  const [signingCert, setSigningCert] = useState(false);
  const [reports, setReports] = useState<SignatureReport[] | null>(null);
  const [verifyOpen, setVerifyOpen] = useState(false);
  const anchors = useRef(new Map<number, Promise<Anchor[]>>());
  const [anchorCache, setAnchorCache] = useState<Record<number, Anchor[]>>({});

  const input = useCallback(() => {
    const password = usePasswords.getState().get(path);
    return password !== undefined ? { path, password } : { path };
  }, [path]);

  useEffect(() => {
    useSigning.getState().reset();
    void vault.refresh();
    void bridge.inspectPdf(input()).then(
      (i) => {
        setInfo(i);
        setIncremental(i.has_digital_signature || i.encrypted);
      },
      () => undefined,
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [path]);

  const anchorsFor = useCallback(
    (page: number) => {
      let p = anchors.current.get(page);
      if (!p) {
        p = bridge.detectAnchors(input(), page).catch(() => [] as Anchor[]);
        anchors.current.set(page, p);
        void p.then((a) => {
          setAnchorCache((c) => ({ ...c, [page]: a }));
        });
      }
      return p;
    },
    [input],
  );

  const selected = signing.elements.find((e) => e.id === signing.selected) ?? null;

  /** Ajoute un élément sur une page, à l'emplacement proposé ou au centre. */
  const place = useCallback(
    async (role: ElementRole, content: PlacedElement["content"], width: number, height: number, opts: { page?: number; at?: { x: number; y: number }; itemId?: string; dateFormat?: string } = {}) => {
      const page = opts.page ?? current;
      const doc = await getDocument(path);
      const size = await pageSize(doc, page);
      let left = size.w / 2 - width / 2;
      let top = size.h / 2 - height / 2;
      if (opts.at) {
        left = opts.at.x - width / 2;
        top = opts.at.y - height / 2;
      } else if (role === "signature" || role === "initials" || role === "stamp") {
        const s = suggest(await anchorsFor(page), width, height, size.w, size.h);
        if (s) {
          left = s.left;
          top = s.top;
          width = s.width;
          height = s.height;
        }
      }
      signing.add({
        id: newId(),
        role,
        page,
        allPages: role === "initials",
        exclude: [],
        x: left / size.w,
        y: top / size.h,
        width,
        height,
        rotation: 0,
        content,
        ...(opts.itemId ? { itemId: opts.itemId } : {}),
        ...(opts.dateFormat ? { dateFormat: opts.dateFormat } : {}),
      });
    },
    [anchorsFor, current, path, signing],
  );

  const placeItem = useCallback(
    async (item: ItemMeta, opts: { page?: number; at?: { x: number; y: number } } = {}) => {
      const svg = await vault.svg(item.id);
      const height = item.kind === "initials" ? 28 : item.kind === "stamp" ? 56 : 42;
      const width = Math.min(240, height * aspectOf(svg));
      const color = item.attrs.ink ?? ink;
      const role: ElementRole = item.kind === "certificate" ? "signature" : item.kind;
      vault.markUsed(item.id);
      await place(role, { type: "svg", svg, color }, width, width / aspectOf(svg), { ...opts, itemId: item.id });
    },
    [ink, place, vault],
  );

  const onDropItem = useCallback(
    (id: string, page: number, x: number, y: number) => {
      const item = vault.items.find((m) => m.id === id);
      if (item) void placeItem(item, { page, at: { x, y } });
    },
    [placeItem, vault.items],
  );

  // Raccourcis : S (dernière signature), Suppr, flèches, ⌘Z / ⇧⌘Z, Échap.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;
      const s = useSigning.getState();
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) s.redo();
        else s.undo();
        return;
      }
      if (e.key.toLowerCase() === "s" && !mod) {
        const last = vault.items.find((m) => m.id === vault.lastUsed) ?? vault.items[0];
        if (last) {
          e.preventDefault();
          void placeItem(last);
        }
        return;
      }
      const sel = s.elements.find((x) => x.id === s.selected);
      if (!sel) return;
      if (e.key === "Delete" || e.key === "Backspace") {
        e.preventDefault();
        s.remove(sel.id);
      } else if (e.key === "Escape") {
        s.select(null);
      } else if (e.key.startsWith("Arrow")) {
        e.preventDefault();
        const step = (e.shiftKey ? 10 : 1) / 600;
        const dx = e.key === "ArrowLeft" ? -step : e.key === "ArrowRight" ? step : 0;
        const dy = e.key === "ArrowUp" ? -step : e.key === "ArrowDown" ? step : 0;
        s.patch(sel.id, { x: sel.x + dx, y: sel.y + dy });
      }
    };
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
    };
  }, [placeItem, vault.items, vault.lastUsed]);

  const addDate = (format = DATE_FORMATS[0]) => {
    const text = formatDate(format, i18n.language);
    void place("date", { type: "text", text, color: "#17181C" }, Math.max(60, text.length * 6.4), 14, { dateFormat: format });
  };
  const addName = () => {
    const text = signerName() || t("sign.your_name");
    void place("name", { type: "text", text, color: "#17181C" }, Math.max(60, text.length * 6.4), 14);
  };
  const addText = () => {
    void place("text", { type: "text", text: t("sign.free_text"), color: "#17181C" }, 120, 14);
  };
  const addApproved = async () => {
    const svg = await textToSvg(t("sign.approved_text"), HAND_FONTS[0]?.id ?? "caveat");
    if (svg) void place("approved", { type: "svg", svg, color: ink }, 26 * aspectOf(svg), 26);
  };
  const addCheckbox = () => {
    void place("checkbox", { type: "svg", svg: checkboxSvg(true), color: "#17181C" }, 13, 13);
  };

  const setColor = (c: string) => {
    setInk(c);
    if (selected) signing.patch(selected.id, { content: { ...selected.content, color: c } });
  };

  const errorText = (e: unknown) => (isErrorPayload(e) ? t(`errors.${e.code}`, { defaultValue: e.message }) : String(e));

  const save = async (extra: string[] = []) => {
    setMessage(null);
    try {
      const inputs = [input(), ...extra.map((p) => ({ path: p }))];
      const id = await bridge.submitJob("sign", inputs, toSignOptions(signing.elements, incremental), { suffix: "_signe" });
      addJob(id, "sign", inputs.map((i) => i.path), true);
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const batch = async () => {
    const files = await bridge.pickFiles(PDF_OR_IMAGES, true);
    const others = files.filter((f) => f !== path);
    if (others.length === 0) return;
    setMessage(null);
    try {
      const id = await bridge.submitJob("sign", others.map((p) => ({ path: p })), toSignOptions(signing.elements, incremental), { suffix: "_signe" });
      addJob(id, "sign", others, true);
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  // Détection des emplacements de la page courante et des voisines.
  useEffect(() => {
    if (pages === 0) return;
    for (const p of [current, current + 1, current - 1]) {
      if (p >= 1 && p <= pages) void anchorsFor(p);
    }
  }, [current, pages, anchorsFor]);

  const certificates = vault.items.filter((m) => m.kind === "certificate");
  const chosenCert = certificates.find((c) => c.id === certId) ?? certificates[0];

  const verify = async (path_: string = path) => {
    setReports(null);
    setVerifyOpen(true);
    try {
      setReports(await bridge.verifySignatures(path_ === path ? input() : { path: path_ }));
    } catch (e) {
      setVerifyOpen(false);
      setMessage({ ok: false, text: errorText(e) });
    }
  };

  const signWithCertificate = async () => {
    if (!chosenCert) return;
    setMessage(null);
    const appearance = visibleAppearance ? toSignOptions(signing.elements, false).placements : [];
    const pagesUsed = new Set(signing.elements.map((e) => (e.allPages ? -1 : e.page)));
    if (appearance.length > 0 && (pagesUsed.size > 1 || pagesUsed.has(-1))) {
      setMessage({ ok: false, text: t("cert.appearance_one_page") });
      return;
    }
    setSigningCert(true);
    try {
      const out = await bridge.certSign(input(), chosenCert.id, certPassword, { reason: reason || null, location: location || null, contact: contact || null, appearance }, { suffix: "_signe" });
      setCertPassword("");
      setMessage({ ok: true, text: t("cert.signed", { name: baseName(out.path) }), path: out.path });
    } catch (e) {
      setMessage({ ok: false, text: errorText(e) });
    } finally {
      setSigningCert(false);
    }
  };

  const overlay = useCallback(
    ({ doc, page, width }: OverlayArgs) => (
      <SignOverlay doc={doc} page={page} width={width} anchors={anchorCache[page] ?? []} onDropItem={onDropItem} />
    ),
    [anchorCache, onDropItem],
  );

  const locked = vault.status?.locked ?? false;
  const canSave = signing.elements.length > 0;
  const onLoaded = useCallback((n: number) => {
    setPages(n);
  }, []);
  const onPageChange = useCallback((n: number) => {
    setCurrent(n);
  }, []);
  const excludeText = useMemo(() => selected?.exclude.join(", ") ?? "", [selected]);

  return (
    <div className="flex min-w-0 flex-1 flex-col">
      <header className="flex h-14 shrink-0 items-center gap-3 border-b border-line bg-surface px-4">
        <button type="button" aria-label={t("nav.back")} onClick={() => { go({ name: "home" }); }} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken">
          <Icon d={ICONS.back} />
        </button>
        <div className="flex min-w-0 flex-col">
          <h1 className="truncate text-sm font-semibold" title={path}>{baseName(path)}</h1>
          <p className="text-xs text-subtle">{t("tools.sign.name")}{pages > 0 && ` · ${t("files.pages", { count: pages })}`}</p>
        </div>
        <div className="ml-4 flex gap-1">
          <button type="button" aria-label={t("sign.undo")} title={`${t("sign.undo")} (⌘Z)`} disabled={signing.past.length === 0} onClick={signing.undo} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-35">
            <Icon d="M9 14L4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3" />
          </button>
          <button type="button" aria-label={t("sign.redo")} title={`${t("sign.redo")} (⇧⌘Z)`} disabled={signing.future.length === 0} onClick={signing.redo} className="flex size-9 items-center justify-center rounded-lg hover:bg-sunken disabled:opacity-35">
            <Icon d="M15 14l5-5-5-5M20 9H9a5 5 0 0 0 0 10h3" />
          </button>
        </div>
        <div className="ml-2 border-l border-line pl-4 text-[13px]">
          <InkPicker value={selected?.content.color ?? ink} onChange={setColor} />
        </div>
        <span className="ml-auto hidden text-xs text-subtle lg:inline">
          {t("sign.shortcut_hint")} <kbd className="rounded border border-line-strong px-1.5 py-0.5 font-sans">S</kbd>
        </span>
        <button type="button" onClick={() => void verify()} className="flex h-9 items-center gap-1.5 rounded-[10px] px-3 text-[13px] font-medium hover:bg-sunken">
          <Icon d={ICONS.shield} size={15} />
          {t("verify.button")}
        </button>
        {mode === "visual" && <><button type="button" disabled={!canSave} onClick={() => void batch()} className="h-9 rounded-[10px] border border-line-strong px-3 text-[13px] font-medium hover:bg-sunken disabled:opacity-40">
          {t("sign.batch")}
        </button>
        <button type="button" disabled={!canSave} onClick={() => void save()} className="h-9 rounded-[10px] bg-accent px-4 text-[13px] font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">
          {t("sign.save")}
        </button></>}
      </header>

      {info?.has_digital_signature && (
        <div role="alert" className="flex items-center gap-3 border-b border-line bg-warning-soft px-5 py-2.5 text-[13px] text-warning">
          <Icon d={ICONS.alert} size={16} />
          <span className="flex-1">{t("sign.digital_warning")}</span>
          <button type="button" onClick={() => void verify()} className="font-semibold underline">{t("verify.see")}</button>
          <label className="flex items-center gap-2 font-medium">
            <input type="checkbox" checked={incremental} onChange={(e) => { setIncremental(e.target.checked); }} className="size-4" />
            {t("sign.incremental")}
          </label>
        </div>
      )}

      <div className="flex min-h-0 flex-1">
        <aside aria-label={t("viewer.pages")} className="w-[168px] shrink-0 border-r border-line bg-sidebar">
          {pages > 0 && (
            <PageGrid
              path={path}
              pageCount={pages}
              thumbWidth={96}
              selected={current}
              onSelect={(p) => { setGoTo({ page: p, seq: Date.now() }); }}
            />
          )}
        </aside>
        <section className="min-w-0 flex-1">
          <Viewer path={path} onLoaded={onLoaded} renderOverlay={overlay} onPageChange={onPageChange} {...(goTo ? { goTo } : {})} />
        </section>

        <aside aria-label={t("sign.panel")} className="flex w-[300px] shrink-0 flex-col gap-5 overflow-y-auto border-l border-line bg-surface p-[18px]">
          <div role="tablist" aria-label={t("cert.mode")} className="grid grid-cols-2 gap-1 rounded-[10px] bg-sunken p-1 text-[13px]">
            {(["visual", "cert"] as const).map((m) => (
              <button key={m} type="button" role="tab" aria-selected={mode === m} onClick={() => { setMode(m); }} className={`h-8 rounded-[7px] ${mode === m ? "bg-surface font-semibold shadow-card" : "text-muted hover:text-ink"}`}>
                {t(`cert.mode_${m}`)}
              </button>
            ))}
          </div>

          {mode === "cert" && (
            <section aria-label={t("cert.mode_cert")} className="animate-in flex flex-col gap-3 text-[13px]">
              {locked ? (
                <LockPanel compact />
              ) : certificates.length === 0 ? (
                <div className="flex flex-col gap-2 rounded-xl border border-dashed border-line-strong p-3 text-center">
                  <p className="text-muted">{t("cert.none_yet")}</p>
                  <button type="button" onClick={() => { go({ name: "library" }); }} className="font-semibold text-accent-text hover:underline">{t("cert.go_library")}</button>
                </div>
              ) : (
                <>
                  <label className="flex flex-col gap-1">
                    <span className="font-semibold">{t("cert.certificate")}</span>
                    <select value={chosenCert?.id ?? ""} onChange={(e) => { setCertId(e.target.value); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2">
                      {certificates.map((c) => (<option key={c.id} value={c.id}>{c.name}</option>))}
                    </select>
                  </label>
                  {chosenCert && <div><CertBadge item={chosenCert} /></div>}
                  {[
                    ["reason", reason, setReason],
                    ["location", location, setLocation],
                    ["contact", contact, setContact],
                  ].map(([key, value, set]) => (
                    <label key={key as string} className="flex flex-col gap-1">
                      <span className="text-muted">{t(`cert.${key as string}`)}</span>
                      <input value={value as string} maxLength={120} onChange={(e) => { (set as (v: string) => void)(e.target.value); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2.5 outline-none focus:border-accent" />
                    </label>
                  ))}
                  <label className="flex items-start gap-2">
                    <input type="checkbox" checked={visibleAppearance} onChange={(e) => { setVisibleAppearance(e.target.checked); }} className="mt-0.5 size-4" />
                    <span>{t("cert.visible")}<span className="block text-xs text-muted">{t("cert.visible_hint")}</span></span>
                  </label>
                  <label className="flex flex-col gap-1">
                    <span className="font-semibold">{t("cert.password")}</span>
                    <input type="password" autoComplete="off" value={certPassword} onChange={(e) => { setCertPassword(e.target.value); }} className="h-9 rounded-lg border border-line-strong bg-surface px-2.5 outline-none focus:border-accent" />
                    <span className="text-xs text-subtle">{t("cert.password_each_time")}</span>
                  </label>
                  <button type="button" disabled={signingCert || certPassword.length === 0} onClick={() => void signWithCertificate()} className="h-10 rounded-[10px] bg-accent text-sm font-semibold text-on-accent hover:bg-accent-hover disabled:opacity-40">
                    {signingCert ? "…" : t("cert.sign")}
                  </button>
                  <p className="rounded-lg bg-sunken p-2.5 text-xs leading-relaxed text-muted">{t("cert.level_note")}</p>
                </>
              )}
            </section>
          )}

          <section className="flex flex-col gap-2.5">
            <div className="flex items-center">
              <h2 className="text-sm font-semibold">{t("sign.my_signatures")}</h2>
              <button type="button" onClick={() => { go({ name: "library" }); }} className="ml-auto text-[13px] text-accent-text hover:underline">{t("sign.manage")}</button>
            </div>
            {locked ? (
              <LockPanel compact />
            ) : (
              <div className="grid grid-cols-2 gap-2.5">
                {vault.items.filter((m) => m.kind !== "certificate").map((item) => (
                  <button
                    key={item.id}
                    type="button"
                    draggable
                    onDragStart={(e) => {
                      e.dataTransfer.setData(DRAG_MIME, item.id);
                      e.dataTransfer.effectAllowed = "copy";
                    }}
                    onClick={() => void placeItem(item)}
                    title={item.name}
                    aria-label={t("sign.place_item", { name: item.name })}
                    className={`flex h-[72px] items-center justify-center rounded-[10px] border bg-white px-2 transition-colors hover:border-accent ${vault.lastUsed === item.id ? "border-accent" : "border-line"}`}
                  >
                    <SignatureThumb id={item.id} color={item.attrs.ink ?? ink} className="max-h-12 max-w-full" />
                  </button>
                ))}
                <button type="button" onClick={() => { setCreating(true); }} className="col-span-2 h-12 rounded-[10px] border border-dashed border-line-strong text-[13px] text-muted hover:border-accent hover:text-ink">
                  + {t("sign.new_signature")}
                </button>
              </div>
            )}
          </section>

          <section className="flex flex-col gap-2">
            <h2 className="text-sm font-semibold">{t("sign.add")}</h2>
            <div className="grid grid-cols-2 gap-2">
              <button type="button" onClick={() => { addDate(); }} className="h-10 rounded-lg border border-line bg-surface-2 px-3 text-left text-[13px] hover:border-line-strong">{t("sign.role_date")}</button>
              <button type="button" onClick={addName} className="h-10 rounded-lg border border-line bg-surface-2 px-3 text-left text-[13px] hover:border-line-strong">{t("sign.role_name")}</button>
              <button type="button" onClick={addText} className="h-10 rounded-lg border border-line bg-surface-2 px-3 text-left text-[13px] hover:border-line-strong">{t("sign.role_text")}</button>
              <button type="button" onClick={() => void addApproved()} className="h-10 rounded-lg border border-line bg-surface-2 px-3 text-left text-[13px] hover:border-line-strong">{t("sign.role_approved")}</button>
              <button type="button" onClick={addCheckbox} className="h-10 rounded-lg border border-line bg-surface-2 px-3 text-left text-[13px] hover:border-line-strong">{t("sign.role_checkbox")}</button>
            </div>
          </section>

          {selected && (
            <section aria-label={t("sign.selection")} className="animate-in flex flex-col gap-3 border-t border-line pt-4 text-[13px]">
              <div className="flex items-center">
                <h2 className="text-sm font-semibold">{t(`sign.role_${selected.role}`)}</h2>
                <button type="button" onClick={() => { signing.remove(selected.id); }} className="ml-auto text-danger hover:underline">{t("vault.delete")}</button>
              </div>
              {selected.content.type === "text" && (
                <label className="flex flex-col gap-1">
                  <span className="text-muted">{t("sign.text")}</span>
                  <input
                    value={selected.content.text}
                    maxLength={200}
                    onChange={(e) => {
                      const text = e.target.value;
                      signing.patch(selected.id, { content: { type: "text", text, color: selected.content.color }, width: Math.max(40, text.length * selected.height * 0.46) });
                    }}
                    className="h-9 rounded-lg border border-line-strong bg-surface px-2.5 outline-none focus:border-accent"
                  />
                </label>
              )}
              {selected.role === "date" && (
                <label className="flex flex-col gap-1">
                  <span className="text-muted">{t("sign.date_format")}</span>
                  <select
                    value={selected.dateFormat ?? DATE_FORMATS[0]}
                    onChange={(e) => {
                      const text = formatDate(e.target.value, i18n.language);
                      signing.patch(selected.id, { dateFormat: e.target.value, content: { type: "text", text, color: selected.content.color }, width: Math.max(60, text.length * 6.4) });
                    }}
                    className="h-9 rounded-lg border border-line-strong bg-surface px-2"
                  >
                    {DATE_FORMATS.map((f) => (
                      <option key={f} value={f}>{formatDate(f, i18n.language)}</option>
                    ))}
                  </select>
                </label>
              )}
              {selected.role === "checkbox" && (
                <label className="flex items-center gap-2">
                  <input
                    type="checkbox"
                    checked={selected.content.type === "svg" && selected.content.svg === checkboxSvg(true)}
                    onChange={(e) => { signing.patch(selected.id, { content: { type: "svg", svg: checkboxSvg(e.target.checked), color: selected.content.color } }); }}
                    className="size-4"
                  />
                  {t("sign.checked")}
                </label>
              )}
              <label className="flex items-center gap-2">
                {t("sign.rotation")}
                <input
                  type="number"
                  value={selected.rotation}
                  step={15}
                  onChange={(e) => { signing.patch(selected.id, { rotation: ((Number(e.target.value) % 360) + 360) % 360 }); }}
                  className="h-8 w-20 rounded-lg border border-line-strong bg-surface px-2"
                />
                °
              </label>
              <label className="flex items-center gap-2">
                <input type="checkbox" checked={selected.allPages} onChange={(e) => { signing.patch(selected.id, { allPages: e.target.checked }); }} className="size-4" />
                {t("sign.all_pages")}
              </label>
              {selected.allPages && (
                <label className="flex flex-col gap-1">
                  <span className="text-muted">{t("sign.except_pages")}</span>
                  <input
                    defaultValue={excludeText}
                    key={selected.id}
                    placeholder="1, 5"
                    onBlur={(e) => { signing.patch(selected.id, { exclude: parsePages(e.target.value) }); }}
                    className="h-9 rounded-lg border border-line-strong bg-surface px-2.5 outline-none focus:border-accent"
                  />
                </label>
              )}
            </section>
          )}

          {!info?.has_digital_signature && (
            <label className="flex items-start gap-2 text-xs text-muted">
              <input type="checkbox" checked={incremental} onChange={(e) => { setIncremental(e.target.checked); }} className="mt-0.5 size-3.5" />
              {t("sign.incremental_hint")}
            </label>
          )}
          {message && (
            <div role="status" className={`flex flex-col gap-1 text-xs ${message.ok ? "text-success" : "text-danger"}`}>
              <p>{message.text}</p>
              {message.path && (
                <span className="flex gap-3">
                  <button type="button" onClick={() => void bridge.revealInFolder(message.path ?? "")} className="font-semibold underline">{t("jobs.reveal")}</button>
                  <button type="button" onClick={() => void verify(message.path)} className="font-semibold underline">{t("verify.button")}</button>
                </span>
              )}
            </div>
          )}
          <JobQueue toolId="sign" />

          <p className="mt-auto rounded-[10px] bg-sunken p-3 text-xs leading-relaxed text-muted">
            <strong className="text-ink">{t("sign.visual_title")}</strong> {t("sign.visual_body")}
          </p>
        </aside>
      </div>

      <VerifyPanel open={verifyOpen} reports={reports} onClose={() => { setVerifyOpen(false); }} />
      <SignatureCreator open={creating} onClose={() => { setCreating(false); }} onCreated={(m) => void placeItem(m)} />
    </div>
  );
}
