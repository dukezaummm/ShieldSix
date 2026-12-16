import { useEffect, useEffectEvent, useState } from "react";
import { Play, Zap } from "lucide-react";
import { api } from "../api";
import type { AutoPrepStatus } from "../api/types";
import { tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";
import { Modal } from "./Modal";
import "../styles/saves.css";
import "../styles/feedback.css";

/** "Nao perguntar de novo" do aviso de shaders no Jogar: so neste PC (localStorage). */
const ASK_OFF = "ss.shaderAsk.off";

export function shaderAskOff(): boolean {
  try { return localStorage.getItem(ASK_OFF) === "1"; } catch { return false; }
}
function setShaderAskOff(): void {
  try { localStorage.setItem(ASK_OFF, "1"); } catch { /* storage off: vale so nesta execucao */ }
}

/** Os shaders desta versao do jogo ainda nao foram preparados (autoprep.rs pending): a pergunta antes de
 *  abrir. Preparar agora roda a mesma preparacao do Inicio com a barra aqui e abre o jogo no fim; Jogar
 *  assim mesmo abre direto (o Jogar interrompe a preparacao e ela recomeca depois). Fechar nao abre nada. */
export function ShaderAsk({ first, onPlay, onClose }: { first: AutoPrepStatus; onPlay: () => void; onClose: () => void }) {
  const { t } = useI18n();
  const { run } = useStore();
  const h = t.home;
  const [st, setSt] = useState(first);
  const [phase, setPhase] = useState<"ask" | "prep" | "failed">("ask");
  const [noMore, setNoMore] = useState(false);
  const [busy, setBusy] = useState(false);
  const remember = () => { if (noMore) setShaderAskOff(); };

  const playAfterPrep = useEffectEvent(onPlay);

  // Só abre ao terminar se o jogador escolheu preparar e manteve o aviso aberto.
  useEffect(() => {
    if (phase !== "prep") return;
    let live = true;
    let timer: number;
    const poll = async () => {
      const s = await api.autoprepStatus().catch(() => null);
      if (!live) return;
      if (s) {
        setSt(s);
        if (!s.running && !s.manual) {
          if (s.pending) setPhase("failed");
          else playAfterPrep();
          return;
        }
      }
      timer = window.setTimeout(poll, 1500);
    };
    timer = window.setTimeout(poll, 1500);
    return () => { live = false; window.clearTimeout(timer); };
  }, [phase]);

  const prep = async () => {
    remember();
    if (st.running || st.manual) { setPhase("prep"); return; }
    setBusy(true);
    const r = await run(api.autoprepStart);
    setBusy(false);
    if (r) setSt(r);
    setPhase(r ? "prep" : "failed");
  };
  const playAnyway = () => { remember(); onPlay(); };

  const pct = Math.max(0, Math.min(100, st.percent ?? 0));
  const preparing = phase === "prep";
  return (
    <Modal
      title={tpl(h.askTitle, { n: pct })}
      onClose={onClose}
      onConfirm={preparing ? undefined : () => void prep()}
      confirmLabel={h.askPrep}
      busy={busy}
      cancelLabel={t.common.close}
      extra={(
        <button type="button" className="btn sub" disabled={busy} onClick={playAnyway}>
          <Play size={13} aria-hidden />{h.askPlay}
        </button>
      )}
    >
      {preparing ? (
        <div className="prep-card-t" role="status" aria-live="polite">
          <strong><Zap size={13} aria-hidden /> {tpl(h.askRunning, { n: pct })}</strong>
          {st.percent !== null ? (
            <div className="pbar-det prep-bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} aria-label={h.prepRunning}>
              <div className="pbar-det-fill prep-bar-fill" style={{ width: `${Math.max(3, pct)}%` }} />
            </div>
          ) : (
            <div className="pbar prep-bar" role="progressbar" aria-label={h.prepRunning}><div className="pbar-fill" /></div>
          )}
          <span className="small">{h.askRunningD}</span>
        </div>
      ) : (
        <>
          <p>{phase === "failed" ? h.askFailed : h.askText}</p>
          <label className="fb-check">
            <input type="checkbox" checked={noMore} onChange={(e) => setNoMore(e.target.checked)} />
            <span>{h.askNoMore}</span>
          </label>
        </>
      )}
    </Modal>
  );
}
