import { useEffect, useState } from "react";
import { X } from "lucide-react";
import { quietApi, type MemWarning } from "../api";
import { tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";
import "../styles/saves.css";

const KEY = "shieldsix.mem.dismissed";
const readDismissed = (): string | null => { try { return localStorage.getItem(KEY); } catch { return null; } };
const writeDismissed = (v: string | null) => { try { if (v) localStorage.setItem(KEY, v); else localStorage.removeItem(KEY); } catch { /* sem localStorage */ } };

/** Inicio: no maximo UMA linha ambar compacta, so para o caso grave que o ultimo Jogar achou
 *  (paginacao desligada ou RAM livre abaixo de 2 GB). Nunca e uma checagem nova ao abrir a tela.
 *  O X esconde aquele tipo de aviso ate ele mudar (um Jogar sem ele, ou outro tipo). Nunca impede o Jogar. */
export function MemoryLine() {
  const { t, f } = useI18n();
  const { game, info, setTab } = useStore();
  const running = game.running || !!info?.game_running;
  const [w, setW] = useState<MemWarning | null>(null);
  const [dismissed, setDismissed] = useState<string | null>(readDismissed);
  useEffect(() => {
    let live = true;
    quietApi.memoryCheck().then((r) => {
      if (!live) return;
      setW(r.home);
      // o aviso mudou (sumiu num Jogar ou virou outro): o X anterior deixa de valer
      if (r.played && readDismissed() && readDismissed() !== r.home?.code) { writeDismissed(null); setDismissed(null); }
    }).catch(() => { /* sem aviso */ });
    return () => { live = false; };
  }, [running]);
  if (running || !w || dismissed === w.code) return null;
  const n = (v: string | undefined) => f.num(Number(v ?? 0), 1);
  const text = w.code === "pagefile_off" ? t.memcheck.pagefileOff
    : w.code === "ram_free_low" ? tpl(t.memcheck.ramFreeLow, { free: n(w.data.free_gb), total: n(w.data.total_gb) })
    : null;
  if (!text) return null;
  const close = () => { writeDismissed(w.code); setDismissed(w.code); };
  return (
    <p className="play-status play-in warn mem-line" role="status">
      {w.code === "pagefile_off"
        ? <button type="button" className="mem-line-t" onClick={() => setTab("pcsetup")}>{text}</button>
        : <span className="mem-line-t">{text}</span>}
      <button type="button" className="mem-line-x" aria-label={t.common.close} title={t.common.close} onClick={close}><X size={12} aria-hidden /></button>
    </p>
  );
}
