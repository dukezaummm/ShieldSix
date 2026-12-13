import { useCallback, useEffect, useRef, useState } from "react";
import { ArrowUpCircle, Copy, FolderOpen, RefreshCw, RotateCcw, ShieldAlert, ShieldCheck, Undo2 } from "lucide-react";
import {
  api, type CompFile, type CompOrigin, type CompPackage, type CompPlan, type CompPlanItem, type CompRelease, type CompRestoreReport, type CompState, type CompUpStatus, type ComponentsStatus,
} from "../api";
import { Badge, type BadgeKind } from "../components/Badge";
import { kitSay } from "../lib/result";
import { Modal } from "../components/Modal";
import { PageHead, Pane } from "../components/Panel";
import { Skeleton, Spinner } from "../components/Skeleton";
import { Tooltip } from "../components/Tooltip";
import { tpl, useI18n, type Dict } from "../i18n";
import { profileShortName } from "../lib/tech";
import { useStore, type Tab } from "../state/store";
import "../styles/components.css";

const KIND: Record<CompState, BadgeKind> = { verified: "ok", extra: "cyan", tuned: "muted", unverified: "muted", different: "warn", missing: "bad" };
const UP_KIND: Record<CompUpStatus, BadgeKind | null> = { current: "ok", update: "warn", published: "cyan", unknown: null };
const short = (h: string | null) => (h ? h.slice(0, 12) : "-");
const bad = (s: CompState) => s === "missing" || s === "different";

/** Para onde o aviso manda quem nao tem copia local (so abre a aba). */
const GO: Record<string, Tab> = { official_release: "kit", native_build: "kit", kit_profile: "kit", mod: "mods" };

/** Sem o nome da base (so a versao): origens so nos creditos do Sobre. */
const noUpstream = (s: string) => s.replace(/LarpCity\s*/gi, "").trim();

/** A origem em palavras, no idioma da tela (o backend manda codigo + valores). */
export function originText(c: Dict["comp"], o: CompOrigin): string {
  const s = tpl(c.origin[o.code], {
    release: noUpstream(o.release ?? "?"), stage: o.stage ?? "?", folder: o.folder ?? "?", name: o.name ?? "?", version: o.version ?? "", detail: o.detail ?? "-", app: __APP_VERSION__,
  });
  return s.replace(/\s+,/g, ",").replace(/\s{2,}/g, " ").trim();
}

function exeText(c: Dict["comp"], st: ComponentsStatus): string | null {
  const e = st.exe;
  if (!e) return null;
  return tpl(c.exe[e.kind], { v: e.version ?? "?", s: e.stage ?? "?", f: e.features ?? "-", h: e.short ?? "?", a: __APP_VERSION__ });
}

export function Components() {
  const { t, f } = useI18n();
  const c = t.comp;
  const { toast, setTab, profiles, track, refreshKit, refreshProfiles } = useStore();
  // o backend manda o id do perfil ("7-intel-nativo"); na tela vai o nome curto, como na aba Tecnologias
  const profName = (id: string) => {
    const p = profiles?.find((x) => x.id === id);
    return p ? profileShortName(p, t.tech.names as Record<string, string>) : id;
  };
  const [st, setSt] = useState<ComponentsStatus | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState(false);
  // restauracao: os caminhos pedidos, o plano lido, e se esta gravando
  const [ask, setAsk] = useState<string[] | null>(null);
  const [plan, setPlan] = useState<CompPlan | null>(null);
  const [running, setRunning] = useState(false);
  const [report, setReport] = useState<CompRestoreReport | null>(null);
  const [askUndo, setAskUndo] = useState(false);
  // atualizar um pacote pelo caminho do kit
  const [upd, setUpd] = useState<{ pkg: CompPackage; r: CompRelease } | null>(null);

  const load = useCallback(async () => {
    setBusy(true);
    try { setSt(await api.componentsStatus()); setErr(false); } catch { setErr(true); }
    setBusy(false);
  }, []);
  useEffect(() => { void load(); }, [load]);
  // GitHub: no maximo 1x por dia, em silencio (sem toast); so rele o status quando algo mudou
  useEffect(() => {
    let live = true;
    void api.componentsUpstream().then((changed) => { if (live && changed) void load(); }, () => undefined);
    return () => { live = false; };
  }, [load]);

  const copy = (h: string) => {
    void navigator.clipboard?.writeText(h).then(() => toast(c.copied, "ok"), () => undefined);
  };
  const open = (folder: string) => { void api.componentsOpen(folder).catch(() => undefined); };

  // so o plano do ultimo pedido vale (fechar e pedir outro antes do primeiro voltar nao mistura os dois)
  const planSeq = useRef(0);
  const startRestore = (paths: string[]) => {
    const seq = ++planSeq.current;
    setAsk(paths);
    setPlan(null);
    void api.componentsRestorePlan(paths).then(
      (p) => { if (planSeq.current === seq) setPlan(p); },
      () => { if (planSeq.current === seq) setAsk(null); },
    );
  };
  const doRestore = async () => {
    if (!ask) return;
    setRunning(true);
    // track: JOGAR e as acoes do kit ficam travados enquanto os arquivos sao trocados
    const r = await track(() => api.componentsRestore(ask));
    if (r) {
      setAsk(null);
      if (r.refused) toast(c.refused[r.refused], "error");
      else { setReport(r); toast(r.ok ? c.doneOk : c.doneWarn, r.ok ? "ok" : "error"); }
    }
    setRunning(false);
    // os arquivos da pasta mudaram: o estado do kit e os perfis (Tecnologias, Inicio) acompanham
    await Promise.all([load(), refreshKit(), refreshProfiles()]);
  };
  const doUndo = async () => {
    if (!st?.undo) return;
    setRunning(true);
    const id = st.undo.id;
    const r = await track(() => api.componentsUndo(id));
    if (r) {
      setAskUndo(false);
      if (r.refused) toast(c.refused[r.refused], "error");
      else { setReport(r); toast(r.ok ? c.undoOk : c.doneWarn, r.ok ? "ok" : "error"); }
    }
    setRunning(false);
    // os arquivos da pasta mudaram: o estado do kit e os perfis (Tecnologias, Inicio) acompanham
    await Promise.all([load(), refreshKit(), refreshProfiles()]);
  };

  const doUpdate = async () => {
    if (!upd) return;
    setRunning(true);
    const r = await track(() => api.componentsUpdate(upd.pkg.id, upd.r.id));
    if (r) {
      setUpd(null);
      if (r.refused) toast(c.refused[r.refused], "error");
      else { setReport(r); toast(r.ok ? tpl(c.up.done, { t: upd.r.title, v: upd.r.validated ?? "" }) : c.doneWarn, r.ok ? "ok" : "error"); }
    }
    setRunning(false);
    // os arquivos da pasta mudaram: o estado do kit e os perfis (Tecnologias, Inicio) acompanham
    await Promise.all([load(), refreshKit(), refreshProfiles()]);
  };

  const problems = (st?.packages ?? []).flatMap((p) => p.files.filter((x) => bad(x.state)).map((x) => ({ p, x })));
  const routes = [...new Set(problems.map(({ x }) => x.restore))];
  const time = st ? f.datetime(st.checked_at) : "";
  const exe = st ? exeText(c, st) : null;
  const can = plan ? plan.items.filter((i) => i.action !== "none") : [];

  return (
    <div className="stack comp-page">
      <PageHead
        title={c.title}
        sub={c.sub}
        actions={
          <>
            {st?.undo && (
              <button type="button" className="btn sub" onClick={() => setAskUndo(true)} disabled={running}>
                <Undo2 size={14} aria-hidden />{c.undoBtn}
              </button>
            )}
            <button type="button" className="btn sub" onClick={() => void load()} disabled={busy}>
              {busy ? <Spinner /> : <RefreshCw size={14} aria-hidden />}{busy ? c.checking : c.recheck}
            </button>
          </>
        }
      />

      {!st && !err && <Skeleton h={220} />}
      {err && !st && <p className="warn">{c.loadError}</p>}

      {st && (
        <>
          <div className="comp-head">
            <span className={`comp-count${st.missing + st.different > 0 ? " bad" : ""}`}>{tpl(c.header, { n: st.verified, m: st.total })}</span>
            <span className="comp-meta">
              {st.reference ? tpl(c.reference, { r: noUpstream(st.reference) }) : c.noReference}
              {exe && <> · exe: {exe}</>}
              {st.profile && <> · {tpl(c.profile, { p: profName(st.profile) })}</>}
              <> · {tpl(c.checkedAt, { t: time })}</>
            </span>
          </div>

          {problems.length > 0 ? (
            <div className="comp-alert" role="alert">
              <ShieldAlert size={18} aria-hidden />
              <div>
                <b>{c.warnTitle}</b>
                <p>{c.warnBody}</p>
                <ul>
                  {problems.map(({ p, x }) => (
                    <li key={x.path}><code>{x.path}</code> ({p.name}): {c.state[x.state]}. {c.restore[x.restore]}</li>
                  ))}
                </ul>
                <p className="comp-safe">{c.warnSafe}</p>
                <div className="comp-go">
                  <button type="button" className="btn primary sm" onClick={() => startRestore([])} disabled={running}>
                    <RotateCcw size={13} aria-hidden />{c.restoreAll}
                  </button>
                  {routes.map((r) => GO[r]).filter((v, i, a): v is Tab => !!v && a.indexOf(v) === i).map((tab) => (
                    <button key={tab} type="button" className="btn sub sm" onClick={() => setTab(tab)}>
                      {tab === "updates" ? c.goUpdates : tab === "kit" ? c.goKit : c.goMods}
                    </button>
                  ))}
                </div>
              </div>
            </div>
          ) : (
            <div className="comp-ok"><ShieldCheck size={18} aria-hidden /><div><b>{c.okTitle}</b><p>{c.okBody}</p></div></div>
          )}

          <Pane className="comp-list">
            {st.packages.map((p) => <Pkg key={p.id} p={p} onCopy={copy} onOpen={open} onRestore={startRestore} onUpdate={(r) => setUpd({ pkg: p, r })} disabled={running} />)}
          </Pane>
        </>
      )}

      {ask && (
        <Modal
          title={c.planTitle}
          onClose={() => { if (!running) setAsk(null); }}
          onConfirm={plan && !plan.game_running && !plan.busy && can.length ? () => void doRestore() : undefined}
          confirmLabel={tpl(c.planConfirm, { n: can.length })}
          tone="warn"
          busy={running}
        >
          {!plan ? <p className="comp-modal-p"><Spinner /> {c.planLoading}</p> : <PlanBody plan={plan} c={c} />}
        </Modal>
      )}

      {askUndo && st?.undo && (
        <Modal title={c.undoTitle} onClose={() => { if (!running) setAskUndo(false); }} onConfirm={() => void doUndo()} confirmLabel={c.undoConfirm} tone="warn" busy={running}>
          <p className="comp-modal-p">{tpl(c.undoBody, { t: f.datetime(st.undo.at) })}</p>
          <ul className="comp-plan">{st.undo.files.map((p) => <li key={p}><code>{p}</code></li>)}</ul>
        </Modal>
      )}

      {upd && (
        <Modal
          title={tpl(c.up.askTitle, { t: upd.r.title, v: upd.r.validated ?? "" })}
          onClose={() => { if (!running) setUpd(null); }}
          onConfirm={() => void doUpdate()}
          confirmLabel={c.up.btn}
          tone="warn"
          busy={running}
        >
          <p className="comp-modal-p">{upd.r.flow ? c.up.how[upd.r.flow] : ""}</p>
          <p className="comp-modal-p">{c.up.askSafe}</p>
          <ul className="comp-plan">{upd.pkg.files.filter((x) => x.sha256).map((x) => <li key={x.path}><code>{x.path}</code>{x.version ? ` (${x.version})` : ""}</li>)}</ul>
        </Modal>
      )}

      {report && (
        <Modal title={report.items.some((i) => i.code === "updated") ? c.up.reportTitle : c.planTitle} onClose={() => setReport(null)}>
          <ul className="comp-plan">
            {report.items.map((i) => (
              <li key={i.path} className={i.ok ? "ok" : "bad"}>
                <code>{i.path}</code>: {c.result[i.code]}{i.detail ? ` (${kitSay(i.detail, t)})` : ""}
              </li>
            ))}
          </ul>
        </Modal>
      )}
    </div>
  );
}

function PlanBody({ plan, c }: { plan: CompPlan; c: Dict["comp"] }) {
  const { t } = useI18n();
  const { profiles } = useStore();
  const profName = (id: string) => {
    const p = profiles?.find((x) => x.id === id);
    return p ? profileShortName(p, t.tech.names as Record<string, string>) : id;
  };
  const line = (i: CompPlanItem) => tpl(c.action[i.action], { from: i.from ? c.from[i.from] : "", target: i.target ? (i.action === "profile" || i.action === "native" ? profName(i.target) : i.target) : "?" });
  const ok = plan.items.filter((i) => i.action !== "none");
  const none = plan.items.filter((i) => i.action === "none");
  return (
    <>
      {plan.game_running && <p className="comp-modal-p bad">{c.planGame}</p>}
      {plan.busy && <p className="comp-modal-p bad">{c.planBusy}</p>}
      <p className="comp-modal-p">{c.planIntro}</p>
      {ok.length > 0 && (
        <ul className="comp-plan">
          {ok.map((i) => <li key={i.path}><code>{i.path}</code> ({c.state[i.state]}): {line(i)}</li>)}
        </ul>
      )}
      {none.length > 0 && (
        <>
          <p className="comp-modal-p">{c.planNone}</p>
          <ul className="comp-plan">
            {none.map((i) => <li key={i.path} className="bad"><code>{i.path}</code>: {c.action.none} {c.restore[i.restore]}</li>)}
          </ul>
        </>
      )}
    </>
  );
}

function Pkg({ p, onCopy, onOpen, onRestore, onUpdate, disabled }: {
  p: CompPackage; onCopy: (h: string) => void; onOpen: (folder: string) => void; onRestore: (paths: string[]) => void; onUpdate: (r: CompRelease) => void; disabled: boolean;
}) {
  const { t } = useI18n();
  const c = t.comp;
  const broken = p.files.filter((x) => bad(x.state)).map((x) => x.path);
  return (
    <section className={`comp-pkg ${p.state}`} aria-label={p.name}>
      <header className="comp-pkg-h">
        <div className="comp-pkg-t">
          <b>{p.name}</b>
          <Tooltip text={c.pkg[p.id]} label={`${c.help}: ${p.name}`} />
          {p.version && <span className="comp-ver">v{p.version.replace(/^v/, "")}</span>}
          <Badge kind={KIND[p.state]}>{c.state[p.state]}</Badge>
          <span className="comp-n">{p.files.length === 1 ? c.file : tpl(c.files, { n: p.files.length })}</span>
        </div>
        <div className="comp-pkg-a">
          {broken.length > 1 && (
            <button type="button" className="btn sub sm" onClick={() => onRestore(broken)} disabled={disabled}>
              <RotateCcw size={13} aria-hidden />{c.restorePkg}
            </button>
          )}
          <button type="button" className="btn sub sm" onClick={() => onOpen(p.folder)}>
            <FolderOpen size={13} aria-hidden />{c.openFolder}
          </button>
        </div>
      </header>
      {p.releases.length > 0 && (
        <div className="comp-rels">
          {p.releases.map((r) => <Rel key={r.id} r={r} onUpdate={() => onUpdate(r)} disabled={disabled} />)}
        </div>
      )}
      <ul className="comp-files">
        {p.files.map((x) => <FileRow key={x.path} x={x} onCopy={onCopy} onRestore={onRestore} disabled={disabled} />)}
      </ul>
    </section>
  );
}

/** "XeSS SDK 3.0.2 · SR 2.0.2 · FG 1.3.1 · XeLL 1.3.2": a versao do pacote e a de cada DLL dele. */
export function relLine(r: CompRelease): string {
  const head = r.installed ? `${r.title} ${r.installed}` : r.title;
  return [head, ...r.parts.map((x) => `${x.label} ${x.version}`)].join(" · ");
}

function Rel({ r, onUpdate, disabled }: { r: CompRelease; onUpdate: () => void; disabled: boolean }) {
  const { t } = useI18n();
  const c = t.comp;
  const kind = UP_KIND[r.status];
  const latest = r.latest ? r.latest.replace(/^[^0-9]*/, "") : "";
  return (
    <div className={`comp-rel ${r.status}`}>
      <div className="comp-rel-l">
        <span className="comp-rel-v" title={c.up.help}>{relLine(r)}</span>
        {kind && <Badge kind={kind}>{c.up.state[r.status]}</Badge>}
      </div>
      {r.status === "update" && (
        <p className="comp-rel-n">
          {tpl(r.flow ? c.up.updBody : c.up.updKit, { t: r.title, v: r.validated ?? "" })}
          {r.flow && (
            <button type="button" className="btn primary sm comp-fix" onClick={onUpdate} disabled={disabled}>
              <ArrowUpCircle size={12} aria-hidden />{c.up.btn}
            </button>
          )}
        </p>
      )}
      {r.status === "published" && <p className="comp-rel-n">{tpl(c.up.pubBody, { t: r.title, v: latest, val: r.validated ?? "" })}</p>}
      {r.status === "unknown" && !r.validated && r.parts.length > 0 && <p className="comp-rel-n muted">{c.up.noPkg}</p>}
    </div>
  );
}

function FileRow({ x, onCopy, onRestore, disabled }: { x: CompFile; onCopy: (h: string) => void; onRestore: (paths: string[]) => void; disabled: boolean }) {
  const { t } = useI18n();
  const c = t.comp;
  const hash = x.sha256 ?? x.expected_sha256;
  const origin = x.state === "extra" && x.owner ? tpl(c.fromMod, { m: x.owner }) : originText(c, x.origin);
  return (
    <li className={`comp-file ${x.state}`}>
      <span className="comp-file-p" title={x.path}>{x.path}</span>
      <span className="comp-file-v">{x.version ?? (x.expected_version ? `${c.expected} ${x.expected_version}` : "-")}</span>
      <Badge kind={KIND[x.state]}>{c.state[x.state]}</Badge>
      <span className="comp-file-h">
        <code title={hash ? `SHA-256 ${hash}` : undefined}>{short(hash)}</code>
        {hash && (
          <button type="button" className="comp-copy" onClick={() => onCopy(hash)} aria-label={`${c.copy}: ${x.name}`} title={c.copy}>
            <Copy size={12} aria-hidden />
          </button>
        )}
      </span>
      <span className="comp-file-o">
        {origin}
        {x.state === "different" && x.expected_sha256 && <> · {c.expected} <code title={`SHA-256 ${x.expected_sha256}`}>{short(x.expected_sha256)}</code></>}
        {(bad(x.state) || x.state === "tuned") && (
          <button type="button" className="btn sub sm comp-fix" onClick={() => onRestore([x.path])} disabled={disabled}>
            <RotateCcw size={12} aria-hidden />{c.restoreBtn}
          </button>
        )}
      </span>
    </li>
  );
}
