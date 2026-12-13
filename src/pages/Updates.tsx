import { useEffect, useState } from "react";
import { ArrowRight, CheckCircle2, ChevronRight, FolderInput, RefreshCw, TriangleAlert } from "lucide-react";
import { api, type DistStatus } from "../api";
import { buildVersion } from "../components/BuildBadge";
import { KitPlaceNote } from "../components/KitPlaceNote";
import { KitPrepNote } from "../components/KitPrepNote";
import { LauncherPane } from "../components/LauncherPane";
import { PageHead, Pane, Row } from "../components/Panel";
import { RebuildBanner } from "../components/Rebuild";
import { Skeleton, Spinner } from "../components/Skeleton";
import { tpl, useI18n } from "../i18n";
import { humanizeKit } from "../lib/kitText";
import { PkgList, usePkgs } from "../components/PkgPane";
import { useLauncher } from "../state/launcher";
import { useStore } from "../state/store";
import "../styles/kit.css";

export function Updates() {
  const { t, f } = useI18n();
  const { update, checkUpdate, setTab, run, track, modUpdates, game } = useStore();
  const { checkLauncher } = useLauncher();
  const [checking, setChecking] = useState(false);
  const [dist, setDist] = useState<DistStatus | null>(null);
  const pkgs = usePkgs();
  const loadDist = async () => setDist((await run(api.distStatus)) ?? null);
  useEffect(() => { void loadDist(); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  // enquanto a build entra no lugar (primeira abertura ou depois de um update), rele o progresso
  useEffect(() => {
    if (!dist || dist.ready || (dist.sync_error && !dist.syncing)) return;
    const iv = window.setTimeout(() => void loadDist(), 800);
    return () => window.clearTimeout(iv);
  }, [dist]); // eslint-disable-line react-hooks/exhaustive-deps
  const [distBusy, setDistBusy] = useState(false);
  const [cacheMsg, setCacheMsg] = useState<string | null>(null);
  const retry = async () => { setDistBusy(true); const d = await track(api.distRetry); setDistBusy(false); if (d) setDist(d); else void loadDist(); };
  const moveCache = async (back: boolean) => {
    let dest: string | null = null;
    if (!back) {
      dest = (await run(() => api.pickFolder(u.advPick))) ?? null;
      if (!dest) return;
    }
    setDistBusy(true);
    setCacheMsg(null);
    const r = await track(() => api.distMoveCache(dest));
    setDistBusy(false);
    if (r) setCacheMsg(tpl(back ? u.advBackDone : u.advMoved, { mb: r.moved_mb }));
    void loadDist();
  };
  const h = dist?.health ?? null;
  // texto do backend em texto de gente (sem caminho, sem nome de script); vazio quando nao ha nada a dizer
  const why = (s: string | null | undefined) => {
    const x = s ? humanizeKit(s, t.tech.caps as Record<string, string>, t.kitText).trim() : "";
    return x ? `: ${x}` : "";
  };

  // "Conferir de novo": rele a build (local) e procura o launcher novo
  const check = async () => { setChecking(true); await Promise.all([checkUpdate(), checkLauncher(), loadDist(), pkgs.load()]); setChecking(false); };

  const build = update?.build ?? null;
  const u = t.upd;
  // uma versao so: a build que vem com o launcher leva o numero do app; outra pasta (modo de desenvolvimento) diz a dela
  const ours = !!dist && (dist.bundled || !!dist.build_id || dist.ready || build?.kind === "native");
  const version = ours ? tpl(u.nativeStage, { s: __APP_VERSION__ }) : buildVersion(build, update?.installed ?? null, t.build) ?? t.common.unknown;

  return (
    <div className="stack">
      <RebuildBanner />
      <PageHead title={u.title} sub={u.sub} actions={(
        <button type="button" className="btn sub" disabled={checking} onClick={() => void check()}>
          <RefreshCw size={14} aria-hidden className={checking ? "spinning" : ""} />{u.check}
        </button>
      )} />
      <div className="panes">
        <div className="span">
          <LauncherPane />
        </div>

        <div className="col">
          <Pane label={u.installed} hint={update ? `${u.lastCheck} ${f.datetime(update.checked_at)}` : undefined}>
            {!dist ? <Skeleton h={44} w={220} /> : (
              <div className="uh-status">
                <span className="uh-v">{version}</span>
              </div>
            )}
            <p className="help-p">{u.buildD}</p>
            {dist && !dist.ready && !dist.sync_error && (
              <p className="sub small" role="status">
                <Spinner /> {u.noRoot}{dist.progress && dist.progress[1] > 0 ? ` ${dist.progress[0]}/${dist.progress[1]}` : ""}
              </p>
            )}
            {dist?.sync_error && !dist.syncing && (
              <div className="warn small" role="alert">
                <TriangleAlert size={13} aria-hidden /> {tpl(u.syncFail, { why: why(dist.sync_error) })}{" "}
                <button type="button" className="btn sub sm" disabled={distBusy} onClick={() => void retry()}>{u.retry}</button>
              </div>
            )}
            {dist?.ready && (
              <p className="sub small">
                <CheckCircle2 size={13} aria-hidden /> {dist.up_to_date && dist.synced_at ? tpl(u.synced, { t: f.datetime(dist.synced_at) }) : u.syncDue}
              </p>
            )}
            {h?.onedrive && !h.cache_away && <p className="warn small"><TriangleAlert size={12} aria-hidden /> {u.onedrive}</p>}
            {h?.low_space && h.free_mb != null && <p className="warn small"><TriangleAlert size={12} aria-hidden /> {tpl(u.lowSpace, { gb: Math.floor(h.free_mb / 1024) })}</p>}
            {h?.brackets && <p className="warn small"><TriangleAlert size={12} aria-hidden /> {u.brackets}</p>}
            {dist && !dist.cpu_ok && <p className="warn small"><TriangleAlert size={12} aria-hidden /> {tpl(u.cpuBad, { list: dist.cpu_lacks.join(", ") })}</p>}
            {dist?.problem && <p className="warn small"><TriangleAlert size={12} aria-hidden /> {tpl(u.problem, { p: why(dist.problem) })}</p>}
            {dist?.ready && <KitPlaceNote place={dist.kit_place ?? null} />}
            {dist?.ready && <KitPrepNote err={dist.kit_error ?? null} />}
            {dist?.legacy && <p className="sub small">{u.legacy}</p>}
            {update?.error && <p className="sub small">{u.error}</p>}
            {dist?.ready && (
              <details className="kit-adv">
                <summary><ChevronRight size={13} aria-hidden />{u.adv}</summary>
                <Row title={u.advCache} desc={<>{u.advCacheD} {h?.cache_away ? u.advCacheAway : u.advCacheHere}</>}>
                  <button type="button" className="btn sub sm" disabled={distBusy || game.running} onClick={() => void moveCache(!!h?.cache_away)}>
                    {distBusy ? <Spinner /> : <FolderInput size={13} aria-hidden />}{h?.cache_away ? u.advBack : u.advMove}
                  </button>
                </Row>
                {cacheMsg && <p className="sub small" role="status"><CheckCircle2 size={13} aria-hidden /> {cacheMsg}</p>}
              </details>
            )}
          </Pane>
          {dist?.ready && (
            <Pane label={u.pkgTitle}>
              <p className="help-p">{u.pkgD}</p>
              <PkgList pkgs={pkgs} />
            </Pane>
          )}
        </div>

        <div className="col">
          <Pane label={u.mods}>
            <p className="help-p">{u.modsD}</p>
            <p className="sub small">{modUpdates.length > 0 ? tpl(u.modsN, { n: modUpdates.length }) : u.modsNone}</p>
            <div className="flex wrap">
              <button type="button" className="btn sub" onClick={() => setTab("mods")}>{u.modsGo}<ArrowRight size={13} aria-hidden /></button>
            </div>
          </Pane>
        </div>
      </div>
    </div>
  );
}
