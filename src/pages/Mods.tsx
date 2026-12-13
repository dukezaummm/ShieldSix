import { createContext, useCallback, useContext, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent as RKey, type ReactNode } from "react";
import {
  Circle, Cpu, Database, Download, FolderOpen, Gamepad2, Keyboard, Languages, LayoutList, PackageMinus, PackagePlus, Palette,
  Puzzle, RefreshCw, RotateCcw, Square, Triangle, TriangleAlert, Trophy, Type, Undo2, Webhook, X, type LucideIcon,
} from "lucide-react";
import { api, quietApi, type ModCatalogStatus, type ModControl, type ModFile, type ModPackage, type ModRemote, type ModState, type ModsList } from "../api";
import type { DistStatus, KitBundle, LafyView, Lang } from "../api/types";
import { Badge, type BadgeKind } from "../components/Badge";
import { Modal, modalHost } from "../components/Modal";
import { createPortal } from "react-dom";
import { Label, PageHead, Pane } from "../components/Panel";
import { NotReady } from "../components/NotReady";
import { KitPlaceNote } from "../components/KitPlaceNote";
import { Skeleton, Spinner } from "../components/Skeleton";
import { tpl, useI18n, type Dict } from "../i18n";
import { kitSay, resultToast } from "../lib/result";
import { kitFilesChanged, onKitFilesChanged } from "../lib/kitEvents";
import { isTopModal, pushModal } from "../lib/modalStack";
import { useStore } from "../state/store";
import { padKindOf, psKey, type PadKind, type PsFace } from "../lib/padKeys";
import "../styles/mods.css";

type T = Dict["mods"];
type Kind = "install" | "reinstall" | "remove" | "update" | "rollback";
type Ask = { kind: Kind; pkg: ModPackage };
type Filter = "all" | "installed" | "available";

const STATE_KIND: Record<ModState, BadgeKind> = { installed: "cyan", not_installed: "muted", modified: "warn", partial: "warn" };

function stateText(s: ModState, t: T): string {
  return s === "installed" ? t.stInstalled : s === "modified" ? t.stModified : s === "partial" ? t.stPartial : t.stNot;
}

function StatePill({ s, m }: { s: ModState; m: T }) {
  return <Badge kind={STATE_KIND[s]} icon={s !== "not_installed"}>{stateText(s, m)}</Badge>;
}

/** Mod so do catalogo (ainda nao esta no kit): "Disponivel". */
function PkgPill({ p, m }: { p: ModPackage; m: T }) {
  if (p.remote_only && p.state === "not_installed") return <Badge kind="cyan">{m.stAvailable}</Badge>;
  return <StatePill s={p.state} m={m} />;
}

/** Notas da versao do catalogo no idioma da tela (cai no outro idioma quando falta). */
export function notesOf(r: ModRemote, lang: Lang): string[] {
  const text = lang === "en" ? r.notes_en ?? r.notes_pt : r.notes_pt ?? r.notes_en;
  return (text ?? "").split("\n").map((x) => x.trim()).filter(Boolean);
}

/** Instalar baixa do catalogo quando ele tem versao mais nova que o kit (ou o mod nao esta no kit). */
const fromCatalog = (p: ModPackage) => p.state === "not_installed" && !!p.remote?.newer_than_kit;
/** A versao que o card mostra: a do catalogo quando instalar baixa ela. */
const shownVersion = (p: ModPackage) => (fromCatalog(p) && p.remote ? p.remote.version : p.version);

/** A acao unica do card: instalar, atualizar (catalogo), reinstalar (mudou, incompleto ou versao nova) ou remover. */
function actionOf(p: ModPackage): Kind {
  if (p.state === "not_installed") return "install";
  if (p.remote?.update) return "update";
  if (p.state === "modified" || p.state === "partial" || p.installed_version !== p.version) return "reinstall";
  return "remove";
}

const ROLE_ICON: Record<string, LucideIcon> = {
  menu: LayoutList, probe: Trophy, hook: Webhook, scripthook: Cpu, theme: Palette, font: Type, data: Database, locale: Languages,
};
const SUPPORT = new Set(["scripthook", "loader", "license", "doc"]);

/** Icone pelo papel principal do pacote (o primeiro arquivo que nao e suporte). */
function ModIcon({ p, size = 18 }: { p: ModPackage; size?: number }) {
  const main = p.files.find((x) => x.installs && !SUPPORT.has(x.role)) ?? p.files[0];
  const I = (main && ROLE_ICON[main.role]) || Puzzle;
  return <span className="mod-ico" aria-hidden><I size={size} /></span>;
}

const ARROWS: Record<string, string> = { left: "←", right: "→", up: "↑", down: "↓" };

/** "RB + d-pad left" -> ["RB", "←"]; "F5" -> ["F5"]. */
export function keyCaps(combo: string | null): string[] {
  if (!combo) return [];
  return combo.split("+").map((k) => k.trim()).filter(Boolean).map((k) => {
    const m = /^(?:d-?pad|dpad|direcional)\s+(left|right|up|down)$/i.exec(k);
    return m ? ARROWS[m[1].toLowerCase()] : /^d-?pad$/i.test(k) ? "D-pad" : k;
  });
}

/** O controle ligado agora (PlayStation, Xbox ou nenhum): os atalhos de controle saem nos botoes dele. */
const PadCtx = createContext<PadKind>(null);

/** Lafy Music: o release do autor (versao, instalador, zip) e o pedido de baixar o instalador. */
type LafyCtxT = { view: LafyView | null; busy: boolean; ask: () => void };
const LafyCtx = createContext<LafyCtxT>({ view: null, busy: false, ask: () => undefined });
/** Sem zip do mod no release do autor e com o instalador dele: o card oferece o instalador. */
const offersInstaller = (p: ModPackage, v: LafyView | null) => p.id === "lafy" && !!v && !v.has_zip && v.has_installer;
/** Atalhos de teclado do Lafy Music 1.3.0 (o pacote do catalogo nao traz a tabela). */
const LAFY_CONTROLS = (m: T): ModControl[] => [
  { action: m.lafyKeys.radio, keys: ["T"], pad: [] },
  { action: m.lafyKeys.track, keys: ["B", "M"], pad: [] },
  { action: m.lafyKeys.pause, keys: ["N"], pad: [] },
  { action: m.lafyKeys.volume, keys: [",", "."], pad: [] },
  { action: m.lafyKeys.source, keys: ["O", "P"], pad: [] },
  { action: m.lafyKeys.shuffle, keys: ["Y"], pad: [] },
];

function LafyBtn({ small, cls = "primary" }: { small?: boolean; cls?: string }) {
  const { t } = useI18n();
  const l = useContext(LafyCtx);
  return (
    <button type="button" className={`btn ${cls}${small ? " sm" : ""}`} disabled={l.busy}
      onClick={(e) => { e.stopPropagation(); l.ask(); }}>
      {l.busy ? <Spinner /> : <Download size={15} aria-hidden />}{t.mods.lafyGet}
    </button>
  );
}
const FACE_ICON: Record<PsFace, LucideIcon> = { cross: X, circle: Circle, square: Square, triangle: Triangle };

function Caps({ combo, pad = false }: { combo: string | null; pad?: boolean }) {
  const kind = useContext(PadCtx);
  const faces = useI18n().t.mods.psFace as Record<string, string>;
  const caps = keyCaps(combo).map((c) => (pad && kind === "playstation" ? psKey(c) : { text: c, face: undefined as PsFace | undefined }));
  if (!caps.length) return null;
  const label = caps.map((c) => (c.face ? faces[c.face] : c.text)).join(" + ");
  return (
    <span className="mod-keys" aria-label={label}>
      {caps.map((c, i) => {
        const I = c.face ? FACE_ICON[c.face] : null;
        return (
          <span key={i} className="mod-keys-i">
            {i > 0 && <span className="mod-plus" aria-hidden>+</span>}
            <kbd className={`kcap${I ? ` ps ps-${c.face}` : ""}`} aria-hidden title={I && c.face ? faces[c.face] : undefined}>{I ? <I size={12} strokeWidth={2.6} /> : c.text}</kbd>
          </span>
        );
      })}
    </span>
  );
}

/** Alternativas ("F5" ou "↑ ↓ ← →") lado a lado. */
function Alts({ list, pad = false }: { list: string[]; pad?: boolean }) {
  if (!list.length) return <span className="mod-none">-</span>;
  return <span className="mod-alts">{list.map((k, i) => <Caps key={i} combo={k} pad={pad} />)}</span>;
}

const short = (h: string) => h.slice(0, 8);
/** Tamanho do download: KB abaixo de 1 MB. */
const sizeText = (b: number, mbFmt: (b: number) => string) => (b < 1024 ** 2 ? `${Math.max(1, Math.round(b / 1024))} KB` : mbFmt(b));

/** Linha discreta do catalogo de mods (nunca um erro): verificado, ou o motivo da falha (sem conexao, nao
 *  encontrado, pausa do GitHub) com a copia guardada ou a lista que vem com o launcher. */
export function catalogLine(c: ModCatalogStatus | undefined, m: T, dt: (iso: string) => string): string | null {
  if (!c?.configured) return null;
  const kind = c.stale ? c.error_kind ?? "offline" : null;
  if (c.seeded) return kind === "offline" ? m.catalogSeedOffline : kind === "not_found" ? m.catalogSeedMissing : m.catalogSeed;
  if (kind) {
    const [withD, never] = kind === "offline" ? [m.catalogStale, m.catalogStaleNever] : kind === "not_found" ? [m.catalogNotFound, m.catalogNotFoundNever]
      : kind === "rate" ? [m.catalogRate, m.catalogRateNever] : [m.catalogBad, m.catalogBadNever];
    return c.checked_at ? tpl(withD, { d: dt(c.checked_at) }) : never;
  }
  return c.checked_at ? tpl(m.catalogOk, { d: dt(c.checked_at) }) : null;
}
const nFiles = (n: number, m: T) => (n === 1 ? m.fileOne : tpl(m.filesHint, { n }));

/** Uma linha da lista: um arquivo, ou um grupo grande do mesmo papel (as 189 fontes viram uma linha). */
type FileRow = { key: string; path: string; count: number; role: string; origin: string; sha: string | null; state: ModFile["state"]; optional: boolean; shared: string[] };
const GROUP_MIN = 7;

function commonDir(paths: string[]): string {
  const parts = paths.map((p) => p.split("/").slice(0, -1));
  const first = parts[0] ?? [];
  let n = 0;
  while (n < first.length && parts.every((q) => q[n] === first[n])) n++;
  return first.slice(0, n).join("/");
}

export function fileRows(files: ModFile[]): FileRow[] {
  const byRole = new Map<string, ModFile[]>();
  files.forEach((x) => byRole.set(x.role, [...(byRole.get(x.role) ?? []), x]));
  const rows: FileRow[] = [];
  const done = new Set<string>();
  for (const x of files) {
    const g = byRole.get(x.role) ?? [];
    if (g.length >= GROUP_MIN) {
      if (done.has(x.role)) continue;
      done.add(x.role);
      const st = g.some((y) => y.state === "differs") ? "differs" : g.some((y) => y.state === "missing") ? "missing" : "ok";
      rows.push({ key: `g:${x.role}`, path: `${commonDir(g.map((y) => y.path)) || "."}/`, count: g.length, role: x.role, origin: x.origin, sha: null, state: st, optional: false, shared: [] });
    } else {
      rows.push({ key: x.path, path: x.path, count: 1, role: x.role, origin: x.origin, sha: x.sha256, state: x.state, optional: x.optional, shared: x.shared_with });
    }
  }
  return rows;
}

/** Arquivos agrupados por papel, na ordem em que aparecem no manifesto. */
function byRole(files: ModFile[]): [string, ModFile[]][] {
  const out = new Map<string, ModFile[]>();
  files.forEach((x) => out.set(x.role, [...(out.get(x.role) ?? []), x]));
  return [...out.entries()];
}

function compatLine(p: ModPackage, m: T, b: Dict["build"]): string {
  const list = [...p.compat.larp, ...p.compat.tested].join(", ");
  if (p.compat.custom) return b.modsCustom;
  if (p.compat.status === "listed") return tpl(m.compatOk, { v: p.compat.installed ?? "" });
  if (p.compat.any) return (p.compat.game_build ? tpl(m.compatAny, { g: p.compat.game_build }) : m.compatAnyNoBuild);
  return p.compat.status === "untested" ? tpl(m.compatUntested, { list, v: p.compat.installed ?? "?" }) : tpl(m.compatUnknown, { list });
}

/** No maximo uma linha ambar no card. */
function cardNote(p: ModPackage, m: T, b: Dict["build"]): string | null {
  if (!p.package_ok) return m.packageBad;
  // conflito na pasta agora (outro mod que nao fica junto, arquivo de outro): o motivo da recusa no card
  const clash = p.conflicts.find((c) => c.present);
  if (clash && p.installed_version === null) return clash.path ? `${clash.path}: ${clash.text}` : clash.text;
  if (p.compat.custom && !p.remote_only) return b.modsCustomShort;
  if (p.remote && !p.remote.launcher_ok && (p.remote.update || fromCatalog(p))) return tpl(m.needsLauncher, { v: p.remote.min_launcher ?? "?" });
  if (p.remote_only) return null;
  // sem aviso de "rascunho" / "não testado" no card: o dono decide pelo uso
  return null;
}

const KIND_ICON: Record<Kind, LucideIcon> = { install: PackagePlus, reinstall: RotateCcw, remove: PackageMinus, update: Download, rollback: Undo2 };

function kindLabel(kind: Kind, p: ModPackage, m: T): string {
  return kind === "install" ? m.install : kind === "reinstall" ? m.reinstall : kind === "update" ? m.update
    : kind === "rollback" ? tpl(m.rollbackTo, { v: p.prev_version ?? "?" }) : m.remove;
}

function ActBtn({ kind, p, busy, disabled, cls, onAsk, m, small }: {
  kind: Kind; p: ModPackage; busy: Kind | null; disabled: boolean; cls: string; onAsk: (a: Ask) => void; m: T; small?: boolean;
}) {
  const I = KIND_ICON[kind];
  return (
    <button type="button" className={`btn ${cls}${small ? " sm" : ""}`} disabled={disabled}
      onClick={(e) => { e.stopPropagation(); onAsk({ kind, pkg: p }); }}>
      {busy === kind ? <Spinner /> : <I size={15} aria-hidden />}{kindLabel(kind, p, m)}
    </button>
  );
}

/** Desligado: jogo aberto, outra acao, pacote que nao confere ou conflito na pasta. */
function canRun(kind: Kind, p: ModPackage, busy: Kind | null, locked: boolean): boolean {
  if (busy || locked) return false;
  if (kind === "remove") return p.installed_version !== null && !p.remote_only;
  if (kind === "rollback") return p.prev_version !== null;
  if (kind === "update" || fromCatalog(p)) return !!p.remote?.launcher_ok;
  return p.package_ok && !p.conflicts.some((c) => c.present);
}

function ModTile({ p, busy, locked, onAsk, onOpen }: {
  p: ModPackage; busy: Kind | null; locked: boolean; onAsk: (a: Ask) => void; onOpen: () => void;
}) {
  const { t, lang } = useI18n();
  const m = t.mods;
  const desc = (m.desc as Record<string, string>)[p.id] ?? p.description ?? (p.remote_only && p.remote ? notesOf(p.remote, lang)[0] : null);
  const kind = actionOf(p);
  const note = cardNote(p, m, t.build);
  // sem controle ligado: so o teclado
  const padKind = useContext(PadCtx);
  const padHk = padKind ? p.hotkeys.controller : null;
  const lafy = useContext(LafyCtx);
  const installer = offersInstaller(p, lafy.view);
  // o Lafy do catalogo nao traz atalhos: o de ligar a radio do 1.3.0
  const keyHk = p.hotkeys.keyboard ?? (p.id === "lafy" ? "T" : null);
  const hk = keyHk || padHk;
  return (
    <article className={`mod-card ${p.state}`} tabIndex={0} aria-haspopup="dialog" aria-label={tpl(m.openDetails, { name: p.title })}
      onClick={onOpen} onKeyDown={(e) => { if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) { e.preventDefault(); onOpen(); } }}>
      <div className="mod-card-h">
        <ModIcon p={p} />
        <div className="mod-card-t">
          <h3>{p.title}</h3>
          <span className="mod-ver">v{installer && kind === "install" && lafy.view ? lafy.view.version : kind === "update" ? p.installed_version ?? p.version : shownVersion(p)}</span>
        </div>
        <PkgPill p={p} m={m} />
      </div>
      <p className="mod-card-d">{desc ?? ""}</p>
      {hk ? (
        <div className="mod-card-k">
          {keyHk && <span className="mod-card-kk"><Keyboard size={13} aria-hidden /><Caps combo={keyHk} /></span>}
          {padHk && <span className="mod-card-kk"><Gamepad2 size={13} aria-hidden /><Caps combo={padHk} pad /></span>}
        </div>
      ) : <div className="mod-card-k nokeys" aria-hidden />}
      <div className="mod-card-n">{note && <><span className="mod-dot warn" aria-hidden /><span>{note}</span></>}</div>
      <div className="mod-card-f">
        {installer && kind === "install" ? <LafyBtn /> : (
          <ActBtn kind={kind} p={p} busy={busy} m={m} onAsk={onAsk} disabled={!canRun(kind, p, busy, locked)}
            cls={kind === "remove" ? "sub" : "primary"} />
        )}
        {kind === "update" && p.remote && (
          <span className="mod-upd-line">{tpl(m.fromTo, { from: p.installed_version ?? p.version, to: p.remote.version })}</span>
        )}
      </div>
    </article>
  );
}

type TabId = "overview" | "use" | "controls" | "files" | "credits";
const TABS: TabId[] = ["overview", "use", "controls", "files", "credits"];
// lembra a ultima aba aberta enquanto o launcher estiver aberto
let lastTab: TabId = "overview";

function Kv({ rows }: { rows: [string, ReactNode][] }) {
  return (
    <dl className="mod-kv">
      {rows.map(([k, v]) => <div key={k}><dt>{k}</dt><dd>{v}</dd></div>)}
    </dl>
  );
}

function FileList({ files, installed, m, pack }: { files: ModFile[]; installed: boolean; m: T; pack?: boolean }) {
  const origins = m.origins as Record<string, string>;
  return (
    <ul className={`mod-files${pack ? " pack" : ""}`}>
      {fileRows(files).map((x) => (
        <li key={x.key} className={`mod-file ${pack ? "pack" : x.state}`}>
          <span className="mod-file-p" title={x.path}>{x.path}{x.count > 1 && <span className="mod-file-n"> ({x.count})</span>}</span>
          <span className="mod-file-x">
            {x.optional && <span className="chip">{m.optional}</span>}
            {x.shared.map((w) => <span key={w} className="chip cyan">{tpl(m.alsoUsedBy, { x: w })}</span>)}
            <span className="mod-file-o">{origins[x.origin] ?? x.origin}</span>
            {x.sha ? <code className="mod-file-h" title={`SHA-256 ${x.sha}`}>{short(x.sha)}</code> : <code className="mod-file-h">{m.perFile}</code>}
            {installed && !pack && (
              <span className={`mod-file-s ${x.state}`}>{x.state === "ok" ? m.fileOk : x.state === "missing" ? m.fileMissing : m.fileDiffers}</span>
            )}
          </span>
        </li>
      ))}
    </ul>
  );
}

function ModDetails({ p, paused, busy, locked, onAsk, onClose, onLicenses }: {
  p: ModPackage; paused: boolean; busy: Kind | null; locked: boolean; onAsk: (a: Ask) => void; onClose: () => void;
  onLicenses: (id: string) => void;
}) {
  const { t, f, lang } = useI18n();
  const { run } = useStore();
  const m = t.mods;
  const roles = m.roles as Record<string, string>;
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const [tab, setTabState] = useState<TabId>(lastTab);
  const setTab = (x: TabId) => { lastTab = x; setTabState(x); };
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const pausedRef = useRef(paused);
  pausedRef.current = paused;

  // mesmo padrao do Modal: foco preso, Esc fecha, foco volta para o card ao fechar
  useEffect(() => {
    const me = Symbol("mod-details");
    const pop = pushModal(me);
    const prev = document.activeElement;
    tabRefs.current[TABS.indexOf(lastTab)]?.focus();
    const onKey = (e: KeyboardEvent) => {
      if (pausedRef.current || !box.current || !isTopModal(me)) return;
      if (e.key === "Escape") { e.preventDefault(); closeRef.current(); }
      if (e.key === "Tab") {
        const els = Array.from(box.current.querySelectorAll<HTMLElement>("button:not([disabled]), [href], input, [tabindex]:not([tabindex='-1'])"));
        if (!els.length) return;
        const a = els[0];
        const z = els[els.length - 1];
        if (e.shiftKey && document.activeElement === a) { e.preventDefault(); z.focus(); }
        else if (!e.shiftKey && document.activeElement === z) { e.preventDefault(); a.focus(); }
      }
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      pop();
      if (prev instanceof HTMLElement) prev.focus();
    };
  }, []);

  const onTabKey = (e: RKey<HTMLDivElement>) => {
    // parte da aba com foco (roving tabindex), nao so da selecionada
    const at = tabRefs.current.findIndex((el) => el === document.activeElement);
    const i = at >= 0 ? at : TABS.indexOf(tab);
    const n = e.key === "ArrowRight" ? (i + 1) % TABS.length : e.key === "ArrowLeft" ? (i - 1 + TABS.length) % TABS.length
      : e.key === "Home" ? 0 : e.key === "End" ? TABS.length - 1 : -1;
    if (n < 0) return;
    e.preventDefault();
    setTab(TABS[n]);
    tabRefs.current[n]?.focus();
  };

  const desc = (m.desc as Record<string, string>)[p.id] ?? p.description;
  const installed = p.state !== "not_installed";
  const kind = actionOf(p);
  const listed = p.compat.status === "listed";
  const goesIn = p.files.filter((x) => x.installs);
  const packOnly = p.files.filter((x) => !x.installs);
  const hasLoader = p.files.some((x) => x.role === "loader" && x.optional);
  const lafy = p.id === "lafy";
  // os nomes dos projetos de origem ficam so em Sobre; aqui a licenca e o botao com os textos dela
  const credits = m.creditsOpen;
  // origem na tela: so os campos para o jogador (codigo, binarios, dados), nunca os tecnicos (toolchain, data da compilacao)
  const originKeys = m.originKeys as Record<string, string>;
  const shownOrigin = p.origin.filter((o) => o.key in originKeys);
  const labels: Record<TabId, string> = { overview: m.tabOverview, use: m.tabUse, controls: m.tabControls, files: m.tabFiles, credits: m.tabCredits };
  // sem tabela no manifesto: a linha do atalho de abrir vira a tabela
  const lafyCtx = useContext(LafyCtx);
  const installer = offersInstaller(p, lafyCtx.view);
  const controls: ModControl[] = p.controls.length ? p.controls
    : lafy ? LAFY_CONTROLS(m)
    : p.hotkeys.keyboard || p.hotkeys.controller ? [{ action: m.hotkeysHint, keys: p.hotkeys.keyboard ? [p.hotkeys.keyboard] : [], pad: p.hotkeys.controller ? [p.hotkeys.controller] : [] }] : [];
  const padKind = useContext(PadCtx);
  const hasPad = !!padKind && controls.some((c) => c.pad.length > 0);

  return createPortal(
    <div className="modal-bg" onMouseDown={(e) => { if (e.target === e.currentTarget && !paused) onClose(); }}>
      <div className="modal mod-dlg" role="dialog" aria-modal="true" aria-labelledby={`${id}-t`} ref={box}>
        <header className="mod-dlg-h">
          <ModIcon p={p} size={22} />
          <div className="mod-dlg-t">
            <h2 id={`${id}-t`}>{p.title}</h2>
            <span className="mod-dlg-sub"><span className="mod-ver">v{installer && kind === "install" && lafyCtx.view ? lafyCtx.view.version : kind === "update" ? p.installed_version ?? p.version : shownVersion(p)}</span><PkgPill p={p} m={m} /></span>
          </div>
          <div className="mod-dlg-act">
            {installer && kind === "install" ? <LafyBtn /> : <ActBtn kind={kind} p={p} busy={busy} m={m} onAsk={onAsk} disabled={!canRun(kind, p, busy, locked)} cls={kind === "remove" ? "sub" : "primary"} />}
            {(kind === "reinstall" || kind === "update") && <ActBtn kind="remove" p={p} busy={busy} m={m} onAsk={onAsk} disabled={!canRun("remove", p, busy, locked)} cls="sub" />}
            {p.prev_version && <ActBtn kind="rollback" p={p} busy={busy} m={m} onAsk={onAsk} disabled={!canRun("rollback", p, busy, locked)} cls="sub" />}
            <button type="button" className="mod-x" onClick={onClose} aria-label={t.common.close} title={t.common.close}><X size={18} aria-hidden /></button>
          </div>
        </header>
        {locked && <div className="warn small mod-dlg-lock"><TriangleAlert size={12} aria-hidden /> {t.common.gameOpenBlocked}</div>}

        <div className="mod-tabs" role="tablist" aria-label={tpl(m.detailsOf, { name: p.title })} onKeyDown={onTabKey}>
          {TABS.map((x, i) => (
            <button key={x} type="button" role="tab" id={`${id}-tab-${x}`} aria-selected={tab === x} aria-controls={`${id}-panel`}
              tabIndex={tab === x ? 0 : -1} className={tab === x ? "on" : ""} ref={(el) => { tabRefs.current[i] = el; }} onClick={() => setTab(x)}>
              {labels[x]}
            </button>
          ))}
        </div>

        <div className="mod-dlg-b" role="tabpanel" id={`${id}-panel`} aria-labelledby={`${id}-tab-${tab}`} tabIndex={0}>
          {tab === "overview" && (
            <>
              {desc && <p className="mod-desc">{desc}</p>}
              {installer && lafyCtx.view ? <p className="help-p">{tpl(m.lafyHint, { v: lafyCtx.view.version })}</p>
                : p.remote_only && <p className="help-p">{m.remoteOnlyHint}</p>}
              {p.remote && (p.remote.update || p.remote.newer_than_kit || p.remote_only) && (
                <section className="mod-news">
                  <Label hint={p.remote.update && p.installed_version ? tpl(m.fromTo, { from: p.installed_version, to: p.remote.version }) : `v${p.remote.version}`}>{m.news}</Label>
                  {notesOf(p.remote, lang).length ? (
                    <ul className="mod-news-l">{notesOf(p.remote, lang).map((x, i) => <li key={i}><span className="mod-dot" aria-hidden /><span>{x}</span></li>)}</ul>
                  ) : <p className="help-p">{m.noNotes}</p>}
                  {!p.remote.launcher_ok && <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /><span>{tpl(m.needsLauncher, { v: p.remote.min_launcher ?? "?" })}</span></div>}
                </section>
              )}
              {p.state === "modified" && <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /><span>{m.modifiedHint}</span></div>}
              {p.state === "partial" && <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /><span>{m.partialHint}</span></div>}
              {!p.package_ok && <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /><span>{m.packageBad}{p.package_error ? ` (${p.package_error})` : ""}</span></div>}
              {p.left.length > 0 && !installed && <p className="help-p">{tpl(m.left, { list: p.left.join(", ") })}</p>}

              <Label>{m.state}</Label>
              <Kv rows={[
                [m.state, <StatePill key="s" s={p.state} m={m} />],
                ...(p.installed_version ? [[m.version, p.installed_version !== p.version ? tpl(m.versionInstalled, { v: p.installed_version }) : `v${p.installed_version}`] as [string, ReactNode]] : []),
                ...(p.installed_at ? [[m.installedOn.replace(/\s*\{d\}/, ""), f.datetime(p.installed_at)] as [string, ReactNode]] : []),
                [m.license, p.license || "-"],
              ]} />

              {(p.remote || p.prev_version) && (
                <>
                  <Label>{m.versions}</Label>
                  <Kv rows={[
                    ...(p.installed_version ? [[m.verInstalled, `v${p.installed_version}`] as [string, ReactNode]] : []),
                    ...(!p.remote_only ? [[m.verKit, `v${p.version}`] as [string, ReactNode]] : []),
                    ...(p.remote ? [[m.verCatalog, <span key="c">v{p.remote.version}{p.remote.update && <span className="chip cyan mod-chip-new">{m.update}</span>}</span>] as [string, ReactNode]] : []),
                    ...(p.prev_version ? [[m.verPrev, `v${p.prev_version}`] as [string, ReactNode]] : []),
                    ...(p.remote && (p.remote.update || fromCatalog(p)) ? [[m.download, sizeText(p.remote.bytes, f.bytes)] as [string, ReactNode]] : []),
                  ]} />
                </>
              )}

              <Label>{m.compatibility}</Label>
              <div className={`mod-compat${listed ? " ok" : " bad"}`}>
                <TriangleAlert size={14} aria-hidden className={listed ? "hide" : ""} />
                <span>{compatLine(p, m, t.build)}</span>
              </div>
              <Kv rows={[
                [m.larpLabel, p.compat.any ? m.larpAny : p.compat.larp.join(", ") || "-"],
                ...(p.compat.tested.length ? [[m.testedIn, p.compat.tested.join(", ")] as [string, ReactNode]] : []),
                [m.yourLarp, p.compat.installed ?? m.unknown],
                ...(p.compat.game_build ? [[m.gameBuild, p.compat.game_build] as [string, ReactNode]] : []),
                ...(p.compat.notes ? [[m.notesLabel, p.compat.notes] as [string, ReactNode]] : []),
              ]} />
              {hasLoader && p.builtin_loader !== null && <p className="help-p">{p.builtin_loader ? m.loaderBuiltin : m.loaderNeeded}</p>}

              <Label>{m.conflicts}</Label>
              {p.id === "menu" && <div className="mod-conf-key"><TriangleAlert size={13} aria-hidden /><span>{m.keyOverlap}</span></div>}
              {p.conflicts.length === 0 ? <p className="help-p">{m.noConflicts}</p> : (
                <ul className="mod-conf">
                  {p.conflicts.map((c, i) => (
                    <li key={i} className={c.present ? "here" : ""}>
                      {c.present ? <TriangleAlert size={13} aria-hidden /> : <span className="mod-dot" aria-hidden />}
                      <span>{c.text}{c.present && <b> · {m.conflictHere}</b>}</span>
                    </li>
                  ))}
                </ul>
              )}
            </>
          )}

          {tab === "use" && (
            <>
              {p.guide.length ? (
                <ol className="mod-guide">{p.guide.map((g, i) => <li key={i}><span className="mod-guide-n" aria-hidden>{i + 1}</span><span>{g}</span></li>)}</ol>
              ) : <p className="help-p">{m.noGuide}</p>}
              {lafy && installer && kind !== "install" && (
                <div className="trow">
                  <div className="trow-t"><span>{tpl(m.lafyHint, { v: lafyCtx.view?.version ?? "" })}</span></div>
                  <div className="trow-c"><LafyBtn small cls="sub" /></div>
                </div>
              )}
              {lafy && (
                <div className="trow">
                  <div className="trow-t"><span>{m.ytNote}</span></div>
                  <div className="trow-c">
                    <button type="button" className="btn sub sm" disabled={!installed} onClick={() => void run(() => api.openPath("music"))}><FolderOpen size={14} aria-hidden />{m.musicDir}</button>
                  </div>
                </div>
              )}
            </>
          )}

          {tab === "controls" && (
            <>
              {controls.length ? (
                <table className="mod-ctl">
                  <thead>
                    <tr><th scope="col">{m.colAction}</th><th scope="col"><Keyboard size={13} aria-hidden />{m.keyboard}</th>{hasPad && <th scope="col"><Gamepad2 size={13} aria-hidden />{padKind === "playstation" ? m.controllerPs : m.controller}</th>}</tr>
                  </thead>
                  <tbody>
                    {controls.map((c, i) => (
                      <tr key={i}><th scope="row">{c.action}</th><td><Alts list={c.keys} /></td>{hasPad && <td><Alts list={c.pad} pad /></td>}</tr>
                    ))}
                  </tbody>
                </table>
              ) : !p.controls_note && <p className="help-p">{m.noControls}</p>}
              {p.controls_note && <p className="help-p mod-ctl-note">{p.controls_note}</p>}
              {p.id === "menu" && <div className="mod-conf-key"><TriangleAlert size={13} aria-hidden /><span>{m.keyOverlap}</span></div>}
            </>
          )}

          {tab === "files" && (
            <>
              {byRole(goesIn).map(([role, xs]) => (
                <section key={role} className="mod-fgroup">
                  <Label hint={nFiles(xs.length, m)}>{roles[role] ?? role}</Label>
                  <FileList files={xs} installed={installed} m={m} />
                </section>
              ))}
              {packOnly.length > 0 && (
                <section className="mod-fgroup">
                  <Label hint={nFiles(packOnly.length, m)}>{m.packOnly}</Label>
                  <FileList files={packOnly} installed={installed} m={m} pack />
                </section>
              )}
            </>
          )}

          {tab === "credits" && lafy && <p className="help-p">{m.creditsAbout}</p>}
          {tab === "credits" && !lafy && (
            <>
              <Label>{m.credits}</Label>
              <div className="trow">
                <div className="trow-t"><b>{credits}</b><span>{p.license}</span></div>
                {p.has_licenses && (
                  <div className="trow-c">
                    <button type="button" className="btn sub sm" onClick={() => onLicenses(p.id)}><FolderOpen size={14} aria-hidden />{m.licenses}</button>
                  </div>
                )}
              </div>
              {shownOrigin.length > 0 && (
                <>
                  <Label>{m.origin}</Label>
                  <Kv rows={shownOrigin.map((o) => [originKeys[o.key], o.value])} />
                </>
              )}
            </>
          )}
        </div>
      </div>
    </div>,
    modalHost(),
  );
}

export function Mods() {
  const { t, f, lang } = useI18n();
  const m = t.mods;
  const { game, kitBusy, track, toast, checkMods, refreshKit, refreshProfiles } = useStore();
  const [data, setData] = useState<ModsList | null>(null);
  const [failed, setFailed] = useState(false);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState<Ask | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const [filter, setFilter] = useState<Filter>("all");

  // abrir a aba le o catalogo de mods (respeita "Procurar atualizacoes" e o intervalo); Atualizar a lista forca
  const load = useCallback(async (force = false) => {
    setLoading(true);
    // sem a build no lugar a lista nao le: estado vazio calmo, sem toast
    try { await checkMods(force); setData(await quietApi.modsList()); setFailed(false); } catch { setFailed(true); } finally { setLoading(false); }
  }, [checkMods]);
  useEffect(() => { void load(); }, [load]);
  // a build ou o kit postos de novo (dist-synced, kit instalado em outra aba): a lista rele
  useEffect(() => onKitFilesChanged(() => { void load(); }), [load]);

  // Lafy Music: o release do autor (com zip instala pelo catalogo; sem zip, o instalador dele)
  const [lafyView, setLafyView] = useState<LafyView | null>(null);
  const [lafyAsk, setLafyAsk] = useState(false);
  const [lafyBusy, setLafyBusy] = useState(false);
  const hasLafy = !!data?.packages.some((p) => p.id === "lafy");
  const readLafy = useCallback((force: boolean) => {
    quietApi.lafyUpstream(force).then(setLafyView, () => {});
  }, []);
  useEffect(() => { if (hasLafy) readLafy(false); }, [hasLafy, readLafy]);
  const openLafy = async () => {
    setLafyAsk(false);
    setLafyBusy(true);
    const r = await track(() => api.lafyInstallerOpen());
    setLafyBusy(false);
    if (r) toast(m.lafyOpened, "ok");
  };
  const lafyCtx = useMemo<LafyCtxT>(() => ({ view: lafyView, busy: lafyBusy || game.running || kitBusy, ask: () => setLafyAsk(true) }), [lafyView, lafyBusy, game.running, kitBusy]);

  // o controle ligado agora: atalhos no tipo dele (PlayStation traduz RB->R1, A->Cruz); sem controle, so teclado
  const [padKind, setPadKind] = useState<PadKind>(null);
  useEffect(() => {
    let live = true;
    const read = () => quietApi.padsNow().then((p) => { if (live) setPadKind(padKindOf(p)); }, () => {});
    void read();
    // controle ligado ou desligado com a aba aberta: rele quando a janela volta ao foco
    window.addEventListener("focus", read);
    return () => { live = false; window.removeEventListener("focus", read); };
  }, []);

  // sem kit: o kit que vem com o launcher (mesmo fluxo da aba Kit) e o motivo da abertura
  const [bundle, setBundle] = useState<KitBundle | null>(null);
  const [place, setPlace] = useState<DistStatus["kit_place"]>(null);
  const [askKit, setAskKit] = useState(false);
  const [kitInstalling, setKitInstalling] = useState(false);
  const noKit = !!data && !data.kit_found;
  useEffect(() => {
    if (!noKit) return;
    let live = true;
    quietApi.kitBundleInfo().then((b) => { if (live) setBundle(b); }, () => { if (live) setBundle(null); });
    quietApi.distStatus().then((d) => { if (live) setPlace(d.kit_place ?? null); }, () => {});
    return () => { live = false; };
  }, [noKit]);
  const kitUsable = !!bundle?.bundled && !!bundle.has_sha;
  const installKit = async () => {
    setAskKit(false);
    setKitInstalling(true);
    const r = await track(() => api.kitInstall(null, true));
    setKitInstalling(false);
    if (r) toast(r.ok ? tpl(t.kitv.installed, { added: r.added, replaced: r.replaced, same: r.same }) : r.note ? kitSay(r.note, t) : t.kitv.installFail, r.ok ? "ok" : "error");
    if (r?.ok) {
      setPlace(null);
      kitFilesChanged();
      await Promise.all([refreshKit(), refreshProfiles()]);
    }
    await load(true);
  };

  const run = async (a: Ask) => {
    setAsk(null);
    setBusy(a);
    const id = a.pkg.id;
    const call = a.kind === "remove" ? () => api.modsRemove(id) : a.kind === "rollback" ? () => api.modsRollback(id)
      : a.kind === "update" || (a.kind === "install" && fromCatalog(a.pkg)) ? () => api.modsUpdate(id) : () => api.modsInstall(id);
    const r = await track(call);
    setBusy(null);
    if (r) {
      const v = r.mod?.installed_version ?? r.mod?.version ?? "";
      const okText = a.kind === "remove" ? m.doneRemove : a.kind === "update" ? tpl(m.doneUpdate, { v }) : a.kind === "rollback" ? tpl(m.doneRollback, { v })
        : r.copied.length ? tpl(m.doneInstall, { n: r.copied.length }) : m.doneSame;
      const msg = resultToast(r, t, a.pkg.title, okText);
      const extra = (r.backed_up.length ? ` ${tpl(m.backedUp, { list: r.backed_up.join(", ") })}` : "")
        + (r.preserved?.length ? ` ${tpl(m.preservedCfg, { list: r.preserved.join(", ") })}` : "")
        + r.shared.map((x) => ` ${tpl(m.sharedStays, { name: x.path.split("/").pop() ?? x.path, with: x.with.join(", ") })}`).join("");
      toast(msg.text + extra, msg.kind);
      // o mod pos ou tirou DLLs no bin: o estado do kit e os perfis (Tecnologias, Inicio) acompanham
      void refreshKit();
      void refreshProfiles();
    }
    await load();
  };

  const locked = game.running || kitBusy;
  // larp.exe personalizado: a compatibilidade de cada mod fica "nao verificada nesta build" (aviso, nunca bloqueio)
  const pkgs = useMemo(() => (data?.packages ?? []).map((p) => (data?.build_custom ? { ...p, compat: { ...p.compat, custom: true } } : p)), [data]);
  const counts = { all: pkgs.length, installed: pkgs.filter((p) => p.state !== "not_installed").length, available: pkgs.filter((p) => p.state === "not_installed").length };
  const shown = pkgs.filter((p) => filter === "all" || (filter === "installed" ? p.state !== "not_installed" : p.state === "not_installed"));
  const detail = open ? pkgs.find((p) => p.id === open) ?? null : null;

  // atualizar e instalar do catalogo baixam o pacote: o modal mostra as novidades, nao a lista de arquivos do kit
  const remoteAsk = !!ask && (ask.kind === "update" || (ask.kind === "install" && fromCatalog(ask.pkg)));
  const lead = !ask ? "" : ask.kind === "remove" ? m.removeLead : ask.kind === "update" ? m.updateLead : ask.kind === "rollback" ? m.rollbackLead
    : remoteAsk ? m.installRemoteLead : m.installLead;
  const safe = !ask ? "" : ask.kind === "remove" ? m.removeSafe : ask.kind === "rollback" ? m.rollbackSafe : remoteAsk ? m.updateSafe : m.installSafe;
  const title = ask ? tpl(ask.kind === "remove" ? m.removeTitle : ask.kind === "reinstall" ? m.reinstallTitle : ask.kind === "update" ? m.updateTitle
    : ask.kind === "rollback" ? m.rollbackTitle : m.installTitle, { name: ask.pkg.title, v: ask.pkg.prev_version ?? "" }) : "";
  const askFiles = ask && !remoteAsk && ask.kind !== "rollback" ? ask.pkg.files.filter((x) => x.installs && (ask.kind === "reinstall" ? x.state !== "ok" : true)) : [];
  const askNotes = remoteAsk && ask?.pkg.remote ? notesOf(ask.pkg.remote, lang) : [];
  const catLine = catalogLine(data?.catalog, m, f.datetime);
  const busyFor = (p: ModPackage) => (busy?.pkg.id === p.id ? busy.kind : null);
  const lockedFor = (p: ModPackage) => locked || (busy !== null && busy.pkg.id !== p.id);
  const filters: [Filter, string][] = [["all", m.filterAll], ["installed", m.filterInstalled], ["available", m.filterAvailable]];

  return (
    <PadCtx.Provider value={padKind}>
    <LafyCtx.Provider value={lafyCtx}>
    <div className="stack">
      <PageHead title={m.title} sub={m.sub} actions={(
        <button type="button" className="btn sub" disabled={loading} onClick={() => { void load(true); if (hasLafy) readLafy(true); }}>
          <RefreshCw size={14} aria-hidden className={loading ? "spinning" : ""} />{t.common.refresh}
        </button>
      )} />

      {pkgs.length > 0 && (
        <div className="pills mod-filter" role="group" aria-label={m.title}>
          {filters.map(([k, label]) => (
            <button key={k} type="button" className={filter === k ? "on" : ""} aria-pressed={filter === k} onClick={() => setFilter(k)}>
              {label}<span className="seg-n">{counts[k]}</span>
            </button>
          ))}
        </div>
      )}

      {catLine && <p className={`help-p mod-cat${data?.catalog.stale ? " stale" : ""}`}>{catLine}</p>}
      {data?.build_custom && <p className="warn small mod-custom" role="note"><TriangleAlert size={12} aria-hidden /> {t.build.modsCustom}</p>}

      {!data && failed && !loading && (
        <div className="panes"><Pane className="span"><NotReady /></Pane></div>
      )}

      {!data && (!failed || loading) && (
        <div className="mod-grid">
          {[0, 1, 2].map((i) => <div key={i} className="mod-card skel"><Skeleton h={22} w="60%" /><Skeleton h={14} /><Skeleton h={14} w="80%" /><Skeleton h={38} /></div>)}
        </div>
      )}

      {noKit && (
        <div className="panes">
          <Pane className="span">
            <div className="empty mod-nokit">
              <Puzzle size={28} aria-hidden />
              <span className="empty-h">{m.noKit}</span>
              <span className="sub">{kitUsable || !bundle ? m.noKitD : m.noKitNoBundle}</span>
              <KitPlaceNote place={place} />
              {kitUsable && (
                <button type="button" className="btn primary" disabled={locked || kitInstalling} onClick={() => setAskKit(true)}>
                  {kitInstalling ? <Spinner /> : <PackagePlus size={15} aria-hidden />}{m.noKitBtn}
                </button>
              )}
            </div>
          </Pane>
        </div>
      )}

      {data && !noKit && pkgs.length === 0 && (
        <div className="panes">
          <Pane className="span">
            <div className="empty">
              <Puzzle size={28} aria-hidden />
              <span className="empty-h">{m.none}</span>
              <span className="sub">{m.noneD}</span>
            </div>
          </Pane>
        </div>
      )}

      {pkgs.length > 0 && (shown.length ? (
        <div className="mod-grid">
          {shown.map((p) => (
            <ModTile key={p.id} p={p} busy={busyFor(p)} locked={lockedFor(p)} onAsk={setAsk} onOpen={() => setOpen(p.id)} />
          ))}
        </div>
      ) : <p className="help-p mod-nofilter">{m.noneFilter}</p>)}

      {data && data.errors.length > 0 && (
        <div className="panes">
          <Pane className="span" label={m.skipped}>
            <ul className="mod-conf">{data.errors.map((e) => <li key={e} className="here"><TriangleAlert size={13} aria-hidden /><span>{e}</span></li>)}</ul>
          </Pane>
        </div>
      )}

      {detail && (
        <ModDetails p={detail} paused={ask !== null} busy={busyFor(detail)} locked={lockedFor(detail)} onAsk={setAsk} onClose={() => setOpen(null)}
          onLicenses={(id) => void api.modsOpenLicenses(id).catch(() => undefined)} />
      )}

      {lafyAsk && lafyView && (
        <Modal title={m.lafyAskTitle} onClose={() => setLafyAsk(false)} onConfirm={() => void openLafy()} confirmLabel={m.lafyGet} busy={lafyBusy}>
          <p className="sub">{tpl(m.lafyAskLead, { v: lafyView.version, size: sizeText(lafyView.installer_bytes, f.bytes) })}</p>
          <div className="rec">{lafyView.installer_checked ? m.lafyAskSha : m.lafyAskNoSha}</div>
          <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /><span>{m.lafyAskWin}</span></div>
        </Modal>
      )}

      {askKit && (
        <Modal title={`${t.kit.confirmTitle}: ${t.kitv.install}`} onClose={() => setAskKit(false)} onConfirm={() => void installKit()} confirmLabel={t.kitv.install}>
          <p className="sub">{t.kit.confirmLead}</p>
          <div className="rec">{t.kitv.installD}</div>
        </Modal>
      )}

      {ask && (
        <Modal title={title} onClose={() => setAsk(null)} onConfirm={() => void run(ask)}
          confirmLabel={kindLabel(ask.kind, ask.pkg, m)} busy={busy !== null}>
          <p className="sub">{lead}</p>
          {ask.kind !== "remove" && ask.kind !== "rollback" && ask.pkg.draft !== null && (
            <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /><span>{m.draftAsk}{ask.pkg.draft ? ` ${ask.pkg.draft}` : ""}</span></div>
          )}
          {remoteAsk && ask.pkg.remote && (
            <div className="mod-news ask">
              <b className="mod-upd-big">{ask.kind === "update" && ask.pkg.installed_version ? tpl(m.fromTo, { from: ask.pkg.installed_version, to: ask.pkg.remote.version }) : `v${ask.pkg.remote.version}`}</b>
              <span className="mod-file-n"> · {m.download} {sizeText(ask.pkg.remote.bytes, f.bytes)}</span>
              {askNotes.length > 0 && <ul className="mod-news-l">{askNotes.map((x, i) => <li key={i}><span className="mod-dot" aria-hidden /><span>{x}</span></li>)}</ul>}
            </div>
          )}
          {askFiles.length > 0 && <ul className="mod-files modal-files">
            {fileRows(askFiles).map((x) => (
              <li key={x.key} className="mod-file">
                <span className="mod-file-p">{x.path}{x.count > 1 && <span className="mod-file-n"> ({x.count})</span>}</span>
                <span className="mod-file-x">
                  {ask.kind !== "remove" && x.state === "differs" && <span className="chip cyan">{m.willBackup}</span>}
                  {ask.kind === "remove" && x.shared.length > 0 && <span className="chip cyan">{tpl(m.staysFor, { with: x.shared.join(", ") })}</span>}
                  <code className="mod-file-h">{x.sha ? short(x.sha) : m.perFile}</code>
                </span>
              </li>
            ))}
          </ul>}
          <div className="rec">{safe}</div>
        </Modal>
      )}
    </div>
    </LafyCtx.Provider>
    </PadCtx.Provider>
  );
}
