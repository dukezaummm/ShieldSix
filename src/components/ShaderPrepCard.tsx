import { useEffect, useRef, useState } from "react";
import { Square, Zap } from "lucide-react";
import { api } from "../api";
import type { AutoPrepStatus } from "../api/types";
import { tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";
import "../styles/saves.css";

/** Segundos de contagem antes de comecar sozinho (da tempo de dizer "Agora nao"). */
const AUTO_S = 30;

/** Inicio: depois que o jogo muda de versao, prepara os shaders em segundo plano (autoprep.rs).
 *  Contagem para comecar sozinho (ou so a oferta, com a preferencia desligada), barra enquanto roda,
 *  Cancelar a qualquer momento. Jogar continua na tela e interrompe a preparacao (ela recomeca depois).
 *  `blocked`: o jogo esta aberto ou abrindo, ou outra tarefa impede (nada comeca). */
export function ShaderPrepCard({ blocked }: { blocked: boolean }) {
  const { t, f } = useI18n();
  const { run, toast } = useStore();
  const h = t.home;
  const [st, setSt] = useState<AutoPrepStatus | null>(null);
  const [left, setLeft] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);
  // o resultado de uma corrida aparece uma vez (o que ja havia ao abrir a tela nao)
  const seen = useRef<number | null>(null);

  const load = async () => {
    try { setSt(await api.autoprepStatus()); } catch { /* sem pasta do jogo: nada a mostrar */ }
  };
  useEffect(() => {
    void load();
    const id = window.setInterval(() => void load(), st?.running ? 2000 : 6000);
    return () => window.clearInterval(id);
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [st?.running]);

  useEffect(() => {
    const last = st?.last;
    if (!last) return;
    if (seen.current === null) { seen.current = last.seq; return; }
    if (last.seq <= seen.current) return;
    seen.current = last.seq;
    if (last.state === "done") toast(tpl(h.prepDoneToast, { time: f.dur(last.secs) }), "ok");
    else if (last.state === "paused") toast(h.prepPausedToast, "info");
    else if (last.state === "cancelled") toast(h.prepCancelledToast, "info");
    else if (last.state === "unfinished" && last.pipelines_done && last.made !== null && last.code_text) toast(tpl(h.prepErrorAfterToast, { n: last.made, code: last.code_text }), "warn");
    else if (last.state === "unfinished" && last.code_text) toast(tpl(h.prepUnfinishedCodeToast, { code: last.code_text }), "warn");
    else if (last.state === "unfinished") toast(h.prepUnfinishedToast, "warn");
    else if (last.state === "error" && last.message) toast(last.message, "warn");
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [st?.last?.seq]);
  // a primeira leitura sem resultado ainda: qualquer corrida que vier depois aparece
  useEffect(() => { if (st && !st.last && seen.current === null) seen.current = 0; }, [st]);

  const counting = !!st && st.auto && st.can_start && !st.running && !blocked && !busy;
  useEffect(() => {
    if (!counting) { setLeft(null); return; }
    setLeft((l) => l ?? AUTO_S);
    const id = window.setInterval(() => setLeft((l) => (l === null ? null : Math.max(0, l - 1))), 1000);
    return () => window.clearInterval(id);
  }, [counting]);

  const start = async () => {
    setBusy(true);
    const r = await run(api.autoprepStart);
    setBusy(false);
    if (r) setSt(r);
    else await load();
  };
  useEffect(() => {
    if (left === 0 && counting) { setLeft(null); void start(); }
  // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [left]);

  const cancel = async () => {
    setBusy(true);
    const r = await run(api.autoprepCancel);
    setBusy(false);
    if (r) setSt(r);
  };
  const notNow = async () => {
    setLeft(null);
    const r = await run(api.autoprepDismiss);
    if (r) setSt(r);
  };

  if (!st) return null;

  if (st.running) {
    const el = st.elapsed_s ?? 0;
    const time = st.expected_s ? tpl(h.prepElapsed, { t: f.dur(el), total: f.dur(st.expected_s) }) : tpl(h.prepElapsedOnly, { t: f.dur(el) });
    return (
      <div className="crash-card prep-card play-in" role="status" aria-live="polite">
        <div className="crash-card-t prep-card-t">
          <strong><Zap size={13} aria-hidden /> {h.prepRunning}</strong>
          {st.percent !== null ? (
            <div className="pbar-det prep-bar" role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={st.percent} aria-label={h.prepRunning}>
              <div className="pbar-det-fill prep-bar-fill" style={{ width: `${Math.max(3, st.percent)}%` }} />
            </div>
          ) : (
            <div className="pbar prep-bar" role="progressbar" aria-label={h.prepRunning}><div className="pbar-fill" /></div>
          )}
          <span className="muted">{st.percent !== null ? `${st.percent}% · ${time}` : time}</span>
          <span className="small">{h.prepRunningD}</span>
        </div>
        <div className="crash-card-act">
          <button type="button" className="btn sub sm" disabled={busy} onClick={() => void cancel()}><Square size={12} aria-hidden />{h.prepCancel}</button>
        </div>
      </div>
    );
  }

  if (!st.pending || st.manual || blocked || st.dismissed) return null;

  return (
    <div className="crash-card prep-card play-in" role="status">
      <div className="crash-card-t prep-card-t">
        <strong><Zap size={13} aria-hidden /> {h.prepTitle}</strong>
        <span className="small">{left !== null ? tpl(h.prepAutoIn, { s: left }) : h.prepOffer}</span>
      </div>
      <div className="crash-card-act">
        <button type="button" className="btn sub sm" disabled={busy || !st.can_start} onClick={() => void start()}>
          <Zap size={12} aria-hidden />{left !== null ? h.prepStartNow : h.prepNow}
        </button>
        <button type="button" className="btn sub sm" onClick={() => void notNow()}>{h.prepNotNow}</button>
      </div>
    </div>
  );
}
