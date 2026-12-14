import { ArrowRight, CheckCircle2, Download, Info, ShieldCheck, TriangleAlert } from "lucide-react";
import { api } from "../api";
import { useI18n } from "../i18n";
import { Markdown } from "../lib/Markdown";
import { launcherCheckFailed, launcherPct, useLauncher } from "../state/launcher";
import { useStore } from "../state/store";
import { Pane } from "./Panel";
import { Skeleton } from "./Skeleton";

const v = (s: string) => `v${s.replace(/^v/, "")}`;

/** Cartao "Launcher" de Atualizacoes: versao instalada, a nova (notas, baixar com progresso, instalar). Separado do LARP. */
export function LauncherPane() {
  const { t, f } = useI18n();
  const { game, kitBusy, run } = useStore();
  const { launcher, available, installing, progress, installLauncher } = useLauncher();
  const rel = available ? launcher?.available ?? null : null;
  const pct = launcherPct(progress);
  const done = pct !== null && pct >= 100;
  // copia portatil (zip): baixa a versao nova pela pagina da release, sem instalador
  const portable = !!launcher?.portable;

  return (
    <Pane className={`lup-pane${rel ? " has-new" : ""}`} label={t.lup.title}
      hint={launcher ? `${t.lup.lastCheck} ${f.datetime(launcher.checked_at)}` : undefined}>
      {!launcher ? <Skeleton h={56} /> : (
        <div className="lup">
          <div className="lup-vers">
            <div className="lup-v">
              <span className="lup-k">{t.lup.installed}</span>
              <span className="uh-v">{v(launcher.current)}</span>
            </div>
            {rel && (
              <>
                <ArrowRight size={20} aria-hidden className="lup-arrow" />
                <div className="lup-v">
                  <span className="lup-k">{t.lup.available}</span>
                  <span className="uh-v lup-new">{v(rel.version)}</span>
                </div>
              </>
            )}
          </div>

          <div className="lup-main">
            {rel ? (
              <>
                <div className="rel-meta">
                  {rel.date && <span>{t.lup.published} {f.datetime(rel.date)}</span>}
                  {!portable && <span className="lup-sig"><ShieldCheck size={12} aria-hidden /> {t.lup.signed}</span>}
                </div>
                <div className="lup-notes" aria-label={t.lup.notes}>
                  {rel.notes ? <Markdown text={rel.notes} onOpen={(u) => void run(() => api.openUrl(u))} /> : <p className="sub small">{t.lup.noNotes}</p>}
                </div>
                {installing && (
                  <div className="pbar-det" role="progressbar" aria-valuenow={pct ?? 0} aria-valuemin={0} aria-valuemax={100} aria-label={t.lup.updating}>
                    <div className="pbar-det-fill" style={{ width: `${pct ?? 0}%`, background: "var(--cyan)" }} />
                  </div>
                )}
                <div className="flex wrap">
                  {portable ? (
                    <button type="button" className="btn primary" onClick={() => void installLauncher()}>
                      <Download size={15} aria-hidden />{t.lup.download}
                    </button>
                  ) : (
                    <button type="button" className="btn primary" disabled={installing || game.running || kitBusy} onClick={() => void installLauncher()}>
                      <Download size={15} aria-hidden />
                      {!installing ? t.lup.update : done ? t.lup.installing : `${t.lup.updating} ${pct ?? 0}%`}
                    </button>
                  )}
                  <span className="sub small">{portable ? t.lup.portableD : t.lup.restart}</span>
                </div>
                {game.running && !portable && <div className="warn small"><TriangleAlert size={12} aria-hidden /> {t.lup.gameOpen}</div>}
              </>
            ) : launcher.configured && launcherCheckFailed(launcher) ? (
              // sem rede, GitHub fora do ar ou resposta estranha: estado neutro, nunca o erro cru do updater
              <div className="uptodate lup-off" role="status">
                <Info size={18} aria-hidden />
                <div><b>{t.lup.cantCheck}</b><span className="sub small">{t.lup.cantCheckD}</span></div>
              </div>
            ) : launcher.configured ? (
              <div className="uptodate">
                <CheckCircle2 size={18} aria-hidden />
                <div><b>{t.lup.upToDate}</b><span className="sub small">{t.lup.upToDateD}</span></div>
              </div>
            ) : import.meta.env.DEV ? (
              <div className="uptodate lup-off">
                <Info size={18} aria-hidden />
                <div><b>{t.lup.notConfigured}</b><span className="sub small">{t.lup.notConfiguredD}</span></div>
              </div>
            ) : null}
          </div>
        </div>
      )}
    </Pane>
  );
}
