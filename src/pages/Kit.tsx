import { useCallback, useEffect, useState, type ComponentType, type ReactNode } from "react";
import {
  ChevronRight, Eraser, FileArchive, FolderArchive, FileDown, FolderOpen, History, PackageCheck, PackageMinus, PackagePlus, RefreshCw, ScrollText, ShieldCheck, Stethoscope, TriangleAlert, Wrench, Zap,
} from "lucide-react";
import { api, type KitAction, type KitBundle, type ShaderCacheInfo } from "../api";
import { Badge, type BadgeKind } from "../components/Badge";
import { LogBox } from "../components/LogBox";
import { Modal } from "../components/Modal";
import { nativeGateText, useNativeOffer } from "../components/NativeOffer";
import { PageHead, Pane, Row } from "../components/Panel";
import { RebuildPanel } from "../components/Rebuild";
import { Tooltip } from "../components/Tooltip";
import { VaultSection } from "../components/Vault";
import { Skeleton, Spinner } from "../components/Skeleton";
import { Switch } from "../components/Switch";
import { tpl, useI18n } from "../i18n";
import { kitSay, resultToast } from "../lib/result";
import { humanizeKit } from "../lib/kitText";
import { kitFilesChanged } from "../lib/kitEvents";
import { useLive, useStore } from "../state/store";
import "../styles/kit.css";

type Icon = ComponentType<{ size?: number; "aria-hidden"?: boolean }>;
/** Acoes do duke.ps1 que mudam arquivos na pasta do LARP: sempre pedem confirmacao. */
const CHANGES: Record<KitAction, boolean> = {
  check: false, update: true, native_install: true, native_remove: true, diag: false, export: false, restore: false, rebuild: true,
};
const ICON: Partial<Record<KitAction, Icon>> = {
  check: ShieldCheck, update: RefreshCw, native_install: PackagePlus, native_remove: PackageMinus, diag: Stethoscope, export: FileDown, restore: History,
};
const LEVEL: Record<string, BadgeKind> = { ok: "ok", warn: "warn", fail: "bad", info: "muted" };
const ORDER: Record<string, number> = { fail: 0, warn: 1, info: 2, ok: 3 };
type Tone = "ok" | "warn" | "bad" | "muted";
/** Botao do cartao de estado: um so e o principal (muda com o estado); os outros ficam discretos. */
type Act = { key: string; label: string; icon: Icon; run: () => void; disabled: boolean; spin?: boolean };

export function Kit() {
  const { t, f } = useI18n();
  const k = t.kitv;
  const { info, kit, game, track, run, kitBusy, setTab, refreshKit, refreshProfiles, refreshInfo, refreshRebuild, rebuild, rebuilding, rebuildResult, toast, kitAsk, setKitAsk, kitReapply: reapply, setKitReapply: setReapply } = useStore();
  const { kitLog, clearKitLog } = useLive();
  const [busy, setBusy] = useState<KitAction | null>(null);
  const [ask, setAsk] = useState<KitAction | null>(null);
  const [shown, setShown] = useState<KitAction | "zip_logs" | "shader_cache" | "shader_prepare" | null>(null);
  const [outOpen, setOutOpen] = useState(false);
  const [showAll, setShowAll] = useState(false);
  // arquivos novos copiados e o perfil ainda nao reaplicado: Reaplicar vira a acao principal (fica no store:
  // sobrevive a troca de aba). Pedido de fora (o "Reaplicar" do toast em outra aba): abre a confirmacao aqui.
  useEffect(() => {
    if (!kitAsk) return;
    setAsk(kitAsk);
    setKitAsk(null);
  }, [kitAsk, setKitAsk]);

  const go = async (a: KitAction) => {
    setAsk(null);
    setBusy(a);
    setShown(a);
    setOutOpen(true);
    const r = await track(() => api.kitAction(a));
    setBusy(null);
    if (r) {
      void refreshRebuild();
      if (a === "update" && r.ok) setReapply(false);
      const m = resultToast(r, t, t.kit[a]);
      toast(m.text, m.kind);
      await Promise.all([refreshKit(), refreshProfiles(), refreshInfo()]);
    }
  };
  const start = (a: KitAction) => (CHANGES[a] ? setAsk(a) : void go(a));

  // kit que vem com o launcher x kit instalado (versao), e "Atualizar arquivos do kit" quando o do launcher e mais novo
  const [bundle, setBundle] = useState<KitBundle | null>(null);
  const [askUpd, setAskUpd] = useState(false);
  const [updating, setUpdating] = useState(false);
  const loadBundle = useCallback(async () => {
    try { setBundle(await api.kitBundleInfo()); } catch { setBundle(null); }
  }, []);
  useEffect(() => { void loadBundle(); }, [loadBundle, kit, info?.kit_found]);
  const updateKit = async () => {
    setAskUpd(false);
    setUpdating(true);
    setShown(null);
    setOutOpen(true);
    // so os arquivos (setup false): o perfil e as escolhas deste PC ficam como estao
    const r = await track(() => api.kitInstall(null, false));
    setUpdating(false);
    if (r) {
      // arquivos novos so valem depois de reaplicar: o toast ja oferece a acao (com a confirmacao de sempre)
      if (r.ok) {
        kitFilesChanged();
        setReapply(true);
        // o Kit pode ja ter sido desmontado quando o clique vier: o pedido passa pelo store e a aba volta
        toast(tpl(t.kit.kitUpdated, { added: r.added, replaced: r.replaced, same: r.same }), "ok", { label: t.kit.update, run: () => { setKitAsk("update"); setTab("kit"); } });
      } else toast(r.note ? kitSay(r.note, t) : t.kit.kitUpdate, "error");
      await Promise.all([refreshKit(), refreshProfiles(), refreshInfo()]);
    }
    await loadBundle();
  };

  // kit ausente: instala o do launcher (ou um zip escolhido) com o setup junto, como o assistente
  const [askInst, setAskInst] = useState<"bundle" | "zip" | null>(null);
  const [installing, setInstalling] = useState(false);
  const installKit = async (fromZip: boolean) => {
    setAskInst(null);
    let zip: string | null = null;
    if (fromZip) {
      zip = (await run(() => api.pickFile(t.onboard.kitPickTitle, t.onboard.kitZipFilter, ["zip"]))) ?? null;
      if (!zip) return;
    }
    setInstalling(true);
    setShown(null);
    setOutOpen(true);
    const r = await track(() => api.kitInstall(zip, true));
    setInstalling(false);
    if (r) toast(r.ok ? tpl(k.installed, { added: r.added, replaced: r.replaced, same: r.same }) : r.note ? kitSay(r.note, t) : k.installFail, r.ok ? "ok" : "error");
    await refreshInfo();
    if (r?.ok) {
      kitFilesChanged();
      await Promise.all([refreshKit(), refreshProfiles(), refreshRebuild()]);
    }
    await loadBundle();
  };

  // ferramentas fora do duke.ps1: larp zip-logs, limpar e preparar o cache de shaders (<Larp>\cache)
  const [tool, setTool] = useState<"zip" | "cache" | "prep" | null>(null);
  const [askTool, setAskTool] = useState<"zip" | "cache" | "prep" | null>(null);
  const [cache, setCache] = useState<ShaderCacheInfo | null>(null);
  const loadCache = useCallback(async () => {
    try { setCache(await api.shaderCacheInfo()); } catch { setCache(null); }
  }, []);
  useEffect(() => { if (info?.larp_found) void loadCache(); }, [loadCache, info?.larp_found]);
  // "Preparar automaticamente apos atualizar" (autoprep.rs): so a preferencia aqui; a contagem e a barra ficam no Inicio
  const [prepAuto, setPrepAuto] = useState<boolean | null>(null);
  useEffect(() => {
    if (!info?.larp_found) return;
    api.autoprepStatus().then((st) => setPrepAuto(st.enabled), () => setPrepAuto(null));
  }, [info?.larp_found]);
  const savePrepAuto = async (on: boolean) => {
    const st = await run(() => api.autoprepSetEnabled(on));
    if (st) setPrepAuto(st.enabled);
  };
  const zipLogs = async () => {
    setAskTool(null);
    setTool("zip");
    setShown("zip_logs");
    setOutOpen(true);
    const r = await run(api.zipLogs);
    setTool(null);
    if (r) toast(r.ok ? tpl(k.zipped, { kb: r.kb ?? 0, n: r.files }) : k.zipFail, r.ok ? "ok" : "error");
  };
  const clearCache = async () => {
    setAskTool(null);
    setTool("cache");
    setShown("shader_cache");
    setOutOpen(true);
    const r = await track(api.shaderCacheClear);
    setTool(null);
    if (r) toast(r.ok ? tpl(k.cacheCleared, { size: f.bytes(r.freed) }) : tpl(k.cachePartial, { size: f.bytes(r.freed), n: r.failed }), r.ok ? "ok" : "warn");
    await loadCache();
  };
  // o jogo abre so para compilar os shaders das partidas anteriores e fecha sozinho (espera fechar)
  const prepShaders = async () => {
    setAskTool(null);
    setTool("prep");
    setShown("shader_prepare");
    setOutOpen(true);
    const r = await run(api.shaderPrepare);
    setTool(null);
    if (r) {
      if (r.state === "done") toast(tpl(k.prepDone, { time: f.dur(r.secs) }), "ok");
      else if (r.state === "no_list") toast(k.prepNone, "info");
      else if (r.pipelines_done && r.made !== null && r.code_text) toast(tpl(k.prepErrorAfter, { n: r.made, code: r.code_text }), "warn");
      else if (r.code_text) toast(tpl(k.prepUnfinishedCode, { code: r.code_text }), "warn");
      else toast(k.prepUnfinished, "warn");
    }
    await loadCache();
  };

  const usable = !!bundle?.bundled && !!bundle.has_sha;
  const shippedNote = !usable ? t.kit.shippedMissing
    : !bundle?.kit_found ? null
    : bundle.dev ? t.kit.shippedDev
    : bundle.update_available ? (bundle.installed_version ? t.kit.shippedNewer : t.kit.shippedUnknown)
    : t.kit.shippedSame;

  const lines = kitLog.filter((e) => !shown || e.action === shown || (shown === "update" && e.action === "profile") || (shown === null && e.action === "kit_install")).map((e) => e.line).join("\n");
  const label = (a: KitAction) => t.kit[a];
  const desc = (a: KitAction) => t.kit[`${a}D` as const];
  const working = busy !== null || updating || installing || tool !== null;
  const locked = working || kitBusy;
  // mesmas travas de antes: qualquer acao rodando, kit ocupado, e jogo aberto para o que muda arquivos
  const noLarp = !!info && !info.larp_found;
  const noKit = !!info && info.larp_found && !info.kit_found;
  // sem kit nao ha duke.ps1 para rodar: as acoes do kit ficam travadas ate instalar
  const dis = (a: KitAction) => locked || noLarp || noKit || (CHANGES[a] && game.running);
  const act = (a: KitAction): Act => ({ key: a, label: label(a), icon: ICON[a] ?? Wrench, run: () => start(a), disabled: dis(a), spin: busy === a });

  // a pasta e a da build do ShieldSix (veio com o launcher): nada de instalar, voltar ou recompilar.
  // Enquanto o estado do kit carrega (ou falha), vale o mesmo: nenhuma troca de build aparece nem fica habilitada.
  const distRoot = kit ? kit.dist : true;

  // ---------- cartao de estado: um veredito, uma acao principal ----------
  let tone: Tone = "muted";
  let verdict = k.vLoading;
  let vsub: ReactNode = null;
  let primary: Act | null = null;
  let extra: Act[] = [];
  if (noLarp) {
    tone = "bad"; verdict = k.vNoLarp; vsub = t.home.larpMissing;
    primary = { key: "about", label: k.goAbout, icon: FolderOpen, run: () => setTab("about"), disabled: false };
  } else if (noKit) {
    tone = "bad"; verdict = k.vMissing; vsub = k.vMissingD;
    const zipAct: Act = { key: "zip", label: k.installZip, icon: FileArchive, run: () => setAskInst("zip"), disabled: locked || game.running, spin: false };
    if (usable) {
      primary = { key: "install", label: bundle?.version ? `${k.install} (${bundle.version})` : k.install, icon: PackagePlus, run: () => setAskInst("bundle"), disabled: locked || game.running, spin: installing };
      extra = [zipAct];
    } else primary = { ...zipAct, spin: installing };
  } else if (bundle?.update_available) {
    tone = "warn"; verdict = bundle.version ? tpl(k.vOutdated, { v: bundle.version }) : k.vOutdatedNoV; vsub = bundle.installed_version ? k.vOutdatedD : t.kit.shippedUnknown;
    primary = {
      key: "files", label: updating ? t.kit.kitUpdating : t.kit.kitUpdate, icon: PackageCheck, run: () => setAskUpd(true),
      disabled: updating || busy !== null || kitBusy || game.running, spin: updating,
    };
    extra = [act("update"), act("check")];
  } else if (reapply) {
    tone = "warn"; verdict = k.vReapply; vsub = k.vReapplyD;
    primary = act("update"); extra = [act("check")];
  } else if (kit && kit.fail > 0) {
    tone = "bad"; verdict = k.vFail; vsub = k.vFailD;
    primary = act("update"); extra = [act("check")];
  } else if (kit && kit.warn > 0) {
    tone = "warn"; verdict = k.vWarn; vsub = k.vWarnD;
    primary = act("check"); extra = [act("update")];
  } else if (kit) {
    tone = "ok"; verdict = k.vOk; vsub = k.vOkD;
    primary = act("check"); extra = [act("update")];
  }

  const facts: { k: string; v: ReactNode; title?: string }[] = [];
  if (!noLarp) {
    facts.push({ k: k.fProfile, v: kit?.profile ?? t.kit.none });
    facts.push({ k: k.fInstalled, v: bundle?.kit_found ? (bundle.dev ? t.kit.devFolder : bundle.installed_version ?? t.kit.noVersion) : t.kit.none, title: bundle?.dev ? t.kit.shippedDev : undefined });
    facts.push({ k: k.fShipped, v: usable ? (bundle?.version ?? t.kit.noVersion) : t.kit.none, title: shippedNote ?? undefined });
    if (kit) {
      facts.push({ k: k.fNative, v: distRoot ? tpl(k.distFact, { s: __APP_VERSION__ }) : kit.native_stage ? tpl(k.native, { s: kit.native_stage }) : k.official });
      facts.push({ k: k.fHeap, v: kit.heap_mb ? `${kit.heap_mb} MB` : "-" });
      facts.push({
        k: k.fHealth,
        v: <span className={`kit-health kit-h-${kit.fail ? "bad" : kit.warn ? "warn" : "ok"}`}>{kit.fail || kit.warn ? tpl(k.healthN, { fail: kit.fail, warn: kit.warn }) : k.healthOk}</span>,
      });
    }
  }

  const runningName = busy ? label(busy) : updating ? t.kit.kitUpdating : installing ? k.install : tool === "zip" ? k.zipLogs : tool === "cache" ? k.cache : tool === "prep" ? k.prep : null;
  const outVisible = outOpen && (!!lines || working);

  // ---------- verificacao: problemas primeiro ----------
  const sorted = kit ? [...kit.checks].sort((a, b) => (ORDER[a.level] ?? 9) - (ORDER[b.level] ?? 9)) : [];
  const problems = sorted.filter((c) => c.level === "fail" || c.level === "warn");
  const listed = showAll ? sorted : problems;

  // build nativa: a acao do estado em primeiro; a outra fica discreta ao lado
  const nativeOn = !!kit?.native_stage && !rebuild?.ready;
  const nativeMain: KitAction = nativeOn ? "native_remove" : "native_install";
  const nativeAlt: KitAction = nativeOn ? "native_install" : "native_remove";
  // a pasta nao e o pacote para o qual a build do ShieldSix foi feita: o motivo, calmo (o exe nao e tocado)
  const offer = useNativeOffer();
  const folderWhy = offer && offer.has_builds && offer.compatible === false && !offer.in_place ? nativeGateText("version", offer, t.tech.native) : "";
  const rebuildOpen = !!rebuild && (rebuild.needed || rebuilding || !!rebuildResult);

  // linha de ferramenta do duke.ps1 (titulo, descricao curta, um botao)
  const kitRow = (a: "diag" | "export" | "restore") => {
    const Ico = ICON[a] ?? Wrench;
    return (
      <Row key={a} title={label(a)} desc={desc(a)}>
        <button type="button" className="btn sub sm" disabled={dis(a)} onClick={() => start(a)}>
          {busy === a ? <Spinner /> : <Ico size={13} aria-hidden />}{a === "restore" ? k.list : t.kit.run}
        </button>
      </Row>
    );
  };

  const btn = (a: Act, cls: string) => {
    const Ico = a.icon;
    return (
      <button key={a.key} type="button" className={`btn ${cls}`} disabled={a.disabled} onClick={a.run}>
        {a.spin ? <Spinner /> : <Ico size={cls.includes("primary") ? 15 : 13} aria-hidden />}{a.label}
      </button>
    );
  };

  return (
    <div className="stack">
      <PageHead title={t.kit.title} sub={k.sub} />

      <section className={`pane kit-hero kit-t-${tone}`} role="status" aria-live="polite">
        <div className="kit-hero-top">
          <span className={`kit-dot kit-d-${tone}`} aria-hidden />
          <div className="kit-hero-t">
            <h2 className="kit-verdict">{verdict}</h2>
            {vsub && <p className="sub">{vsub}</p>}
          </div>
          <div className="kit-hero-act">
            {!outOpen && kitLog.length > 0 && (
              <button type="button" className="btn ghost" onClick={() => setOutOpen(true)}><ScrollText size={13} aria-hidden />{k.showOut}</button>
            )}
            {extra.map((a) => btn(a, "ghost"))}
            {primary && btn(primary, "primary")}
          </div>
        </div>
        {facts.length > 0 && (
          <dl className="kit-facts">
            {facts.map((f) => (
              <div key={f.k} className="kit-fact" title={f.title}>
                <dt>{f.k}</dt>
                <dd>{f.v}</dd>
              </div>
            ))}
          </dl>
        )}
        {!kit && !noKit && !noLarp && <Skeleton h={34} />}
        {game.running && <div className="warn small"><TriangleAlert size={12} aria-hidden /> {t.common.gameOpenBlocked}</div>}
      </section>

      {outVisible && (
        <Pane
          className="kit-out" label={t.kit.output}
          hint={runningName ? <span className="running-tag">{runningName} · {t.kit.running}</span> : undefined}
          actions={<>
            <button type="button" className="btn sub sm" onClick={clearKitLog} disabled={!kitLog.length}>{t.kit.clear}</button>
            <button type="button" className="btn ghost" onClick={() => setOutOpen(false)}>{k.hideOut}</button>
          </>}
        >
          <LogBox text={lines} empty={t.kit.emptyOutput} height={200} label={t.kit.output} />
        </Pane>
      )}

      <div className="panes kit-panes">
        <div className="col">
          <Pane
            label={<><ShieldCheck size={13} aria-hidden /> {t.kit.checks}</>}
            hint={kit ? tpl(t.kit.summary, { ok: kit.ok, warn: kit.warn, fail: kit.fail }) : undefined}
          >
            <p className="help-p top">{k.checksHelp}</p>
            {!kit && (noKit || noLarp ? <p className="sub">{k.checksNeedKit}</p> : <><Skeleton h={14} /><Skeleton h={14} w="80%" /><Skeleton h={14} w="70%" /></>)}
            {kit && listed.length === 0 && (
              <div className="kit-allok"><Badge kind="ok">{t.common.ok}</Badge><span>{tpl(k.allOk, { n: kit.ok })}</span></div>
            )}
            {kit && listed.length > 0 && (
              <ul className="checks kit-checks">
                {listed.map((c, i) => (
                  <li key={i}>
                    <Badge kind={LEVEL[c.level] ?? "muted"}>{t.common[c.level]}</Badge>
                    <span>{humanizeKit(c.text, t.tech.caps as Record<string, string>, t.kitText)}</span>
                  </li>
                ))}
              </ul>
            )}
            {kit && sorted.length > problems.length && (
              <button type="button" className="kit-more" aria-expanded={showAll} onClick={() => setShowAll(!showAll)}>
                {showAll ? k.onlyProblems : tpl(k.showAll, { n: sorted.length })}
              </button>
            )}
          </Pane>

          <Pane label={<><Wrench size={13} aria-hidden /> {k.tools}</>} hint={k.toolsHelp}>
            <div className="kit-rows">
              {kitRow("diag")}
              <Row title={k.zipLogs} desc={k.zipLogsD}>
                <button type="button" className="btn sub sm" disabled={locked || noLarp} onClick={() => setAskTool("zip")}>
                  {tool === "zip" ? <Spinner /> : <FolderArchive size={13} aria-hidden />}{k.zipBtn}
                </button>
              </Row>
              <Row title={k.cache} desc={<>{k.cacheD} {cache && (cache.bytes ? tpl(k.cacheSize, { size: f.bytes(cache.bytes) }) : k.cacheEmpty)}</>}>
                <button type="button" className="btn sub sm" disabled={locked || noLarp || game.running || (!!cache && cache.bytes === 0)} onClick={() => setAskTool("cache")}>
                  {tool === "cache" ? <Spinner /> : <Eraser size={13} aria-hidden />}{k.clearBtn}
                </button>
              </Row>
              <Row title={k.prep} desc={<>{k.prepD}{cache && !cache.list && <> {k.prepNoList}</>}</>}>
                <button type="button" className="btn sub sm" disabled={locked || noLarp || noKit || game.running || (!!cache && !cache.list)} onClick={() => setAskTool("prep")}>
                  {tool === "prep" ? <Spinner /> : <Zap size={13} aria-hidden />}{k.prepBtn}
                </button>
              </Row>
              {prepAuto !== null && (
                <Row title={k.prepAuto} desc={k.prepAutoD}>
                  <Switch on={prepAuto} label={k.prepAuto} disabled={noKit} onChange={(v) => void savePrepAuto(v)} />
                </Row>
              )}
            </div>
            <details className="kit-adv">
              <summary><ChevronRight size={13} aria-hidden />{k.advanced}</summary>
              <div className="kit-rows">
                {kitRow("export")}
                {kitRow("restore")}
              </div>
            </details>
          </Pane>
        </div>

        <div className="col">
          {distRoot ? (
          <Pane label={<><PackageCheck size={13} aria-hidden /> {k.fNative}</>}>
            <p className="help-p top">{k.distHelp}</p>
            <div className="kit-native">
              <Badge kind="ok">{tpl(k.distOn, { s: __APP_VERSION__ })}</Badge>
            </div>
          </Pane>
          ) : (
          <Pane label={<><PackagePlus size={13} aria-hidden /> {t.rebuild.title}</>}>
            <p className="help-p top">{k.nativeHelp}</p>
            {folderWhy && <p className="sub small" role="note">{folderWhy}</p>}
            <div className="kit-native">
              <Badge kind={kit?.native_stage ? "ok" : "muted"}>{kit?.native_stage ? tpl(k.nativeOn, { s: kit.native_stage }) : k.nativeOff}</Badge>
              <div className="kit-native-act">
                <button type="button" className="btn ghost" disabled={dis(nativeAlt)} onClick={() => start(nativeAlt)}>
                  {busy === nativeAlt ? <Spinner /> : nativeAlt === "native_install" ? <PackagePlus size={13} aria-hidden /> : <PackageMinus size={13} aria-hidden />}{label(nativeAlt)}
                </button>
                <button type="button" className="btn sub" disabled={dis(nativeMain)} onClick={() => start(nativeMain)}>
                  {busy === nativeMain ? <Spinner /> : nativeMain === "native_install" ? <PackagePlus size={14} aria-hidden /> : <PackageMinus size={14} aria-hidden />}{label(nativeMain)}
                </button>
              </div>
            </div>
            {rebuild && (
              <details className="kit-adv" open={rebuildOpen || undefined}>
                <summary><ChevronRight size={13} aria-hidden />{k.rebuildAdv}<Tooltip text={t.kit.rebuildD} place="left" /></summary>
                <RebuildPanel />
              </details>
            )}
          </Pane>
          )}

          <Pane>
            <VaultSection />
          </Pane>

        </div>
      </div>

      {ask && (
        <Modal title={`${t.kit.confirmTitle}: ${label(ask)}`} onClose={() => setAsk(null)} onConfirm={() => void go(ask)} confirmLabel={t.kit.run}>
          <p className="sub">{t.kit.confirmLead}</p>
          <div className="rec">{desc(ask)}</div>
        </Modal>
      )}
      {askUpd && bundle && (
        <Modal title={`${t.kit.confirmTitle}: ${t.kit.kitUpdate}`} onClose={() => setAskUpd(false)} onConfirm={() => void updateKit()} confirmLabel={t.kit.kitUpdate}>
          <p className="sub">{t.kit.installedVer}: {bundle.installed_version ?? t.kit.noVersion} {"->"} {bundle.version ?? t.kit.noVersion}</p>
          <div className="rec">{t.kit.kitUpdateD}</div>
        </Modal>
      )}
      {askTool === "zip" && (
        <Modal title={k.zipTitle} onClose={() => setAskTool(null)} onConfirm={() => void zipLogs()} confirmLabel={k.zipBtn}>
          <p className="sub">{k.zipLead}</p>
          <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /> {k.zipWarn}</div>
        </Modal>
      )}
      {askTool === "cache" && (
        <Modal title={`${t.kit.confirmTitle}: ${k.cache}`} tone="warn" onClose={() => setAskTool(null)} onConfirm={() => void clearCache()} confirmLabel={k.clearBtn}>
          <p className="sub">{tpl(k.cacheLead, { size: cache ? f.bytes(cache.bytes) : "?" })}</p>
          <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /> {k.cacheSlow}</div>
        </Modal>
      )}
      {askTool === "prep" && (
        <Modal title={k.prep} onClose={() => setAskTool(null)} onConfirm={() => void prepShaders()} confirmLabel={k.prepBtn}>
          <p className="sub">{k.prepD}</p>
          <div className="rec">{k.prepLead}</div>
        </Modal>
      )}
      {askInst && (
        <Modal
          title={`${t.kit.confirmTitle}: ${askInst === "zip" ? k.installZip : k.install}`} onClose={() => setAskInst(null)}
          onConfirm={() => void installKit(askInst === "zip")} confirmLabel={askInst === "zip" ? k.installZip : k.install}
        >
          <p className="sub">{t.kit.confirmLead}</p>
          <div className="rec">{askInst === "zip" ? k.installZipD : k.installD}</div>
        </Modal>
      )}
    </div>
  );
}
