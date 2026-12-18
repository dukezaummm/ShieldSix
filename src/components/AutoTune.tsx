import { useCallback, useEffect, useState } from "react";
import { Check, Clock, Gauge, Lightbulb, Sparkles, Undo2 } from "lucide-react";
import { api, on, type AutoTuneStatus, type Lang } from "../api";
import { tpl, useI18n } from "../i18n";
import { perfKeyOf, type PerfKey } from "../lib/qualityPlan";
import { useStore } from "../state/store";
import { Switch } from "./Switch";

// Ajuste automatico (autotune.rs): depois de cada partida o launcher le a sessao e ajusta a memoria um
// passo por vez. Aqui: a ultima decisao em palavras simples, o que vale na proxima abertura, a chave
// para desligar e o "Desfazer ajustes automaticos". Sem nomes de variavel nem de arquivo na tela.

const TXT = {
  pt: {
    title: "Ajuste automático",
    lead: "Depois de cada partida o ShieldSix vê como o jogo rodou neste PC e ajusta o uso de memória, um passo por vez. O que você escolher à mão sempre vale primeiro, e cada ajuste vale na próxima vez que o jogo abrir.",
    toggle: "Ajuste automático",
    last: "Última decisão",
    none: "Nenhuma decisão ainda. Para decidir, precisamos de duas partidas parecidas, de pelo menos 3 minutos cada ({n} de 2).",
    quiet: "As últimas partidas rodaram bem: nada a ajustar por enquanto.",
    off: "Desligado: nada muda sozinho.",
    pending: "Na próxima partida conferimos se o ajuste ajudou. Se piorar, ele volta sozinho.",
    active: "Valendo na próxima abertura",
    undo: "Desfazer ajustes automáticos",
    undone: "Ajustes automáticos desfeitos. Eles não voltam, e o ajuste segue ligado para o resto.",
    turnedOn: "Ajuste automático ligado.",
    turnedOff: "Ajuste automático desligado. Tudo voltou ao que era antes.",
    running: "Feche o jogo para mudar o ajuste automático.",
    local: "Tudo fica neste PC: nada é enviado.",
    sugTitle: "Perfil sugerido",
    sugBtn: "Ver o perfil {v}",
  },
  en: {
    title: "Automatic adjustment",
    lead: "After each game ShieldSix looks at how the game ran on this PC and adjusts memory use, one step at a time. What you choose by hand always comes first, and each adjustment takes effect the next time the game starts.",
    toggle: "Automatic adjustment",
    last: "Last decision",
    none: "No decision yet. To decide, we need two similar games of at least 3 minutes each ({n} of 2).",
    quiet: "The last games ran well: nothing to adjust for now.",
    off: "Off: nothing changes on its own.",
    pending: "On the next game we check whether the adjustment helped. If it gets worse, it goes back on its own.",
    active: "In effect on the next start",
    undo: "Undo automatic adjustments",
    undone: "Automatic adjustments undone. They will not come back, and the adjustment stays on for the rest.",
    turnedOn: "Automatic adjustment on.",
    turnedOff: "Automatic adjustment off. Everything is back as it was.",
    running: "Close the game to change the automatic adjustment.",
    local: "Everything stays on this PC: nothing is sent.",
    sugTitle: "Suggested profile",
    sugBtn: "See the {v} profile",
  },
};

function when(at: string, lang: Lang): string {
  const d = new Date(at);
  if (Number.isNaN(d.getTime())) return at;
  return d.toLocaleString(lang === "pt" ? "pt-BR" : "en-US", { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" });
}

/** `onProfile`: abre a confirmacao do perfil sugerido (Opcoes); nada e gravado sem o jogador aceitar.
 *  `profileNow`: o perfil que ja vale (a sugestao some quando e ele). */
export function AutoTunePane({ running, onProfile, profileNow = null, perfNames }: {
  running: boolean; onProfile?: (k: PerfKey) => void; profileNow?: string | null; perfNames?: Record<PerfKey, string>;
}) {
  const { lang } = useI18n();
  const x = TXT[lang === "pt" ? "pt" : "en"];
  const { toast, track } = useStore();
  const [st, setSt] = useState<AutoTuneStatus | null>(null);
  const [busy, setBusy] = useState(false);

  const load = useCallback(() => { void api.autotuneStatus().then(setSt, () => undefined); }, []);
  useEffect(() => { load(); }, [load]);
  // a partida acabou e o ajuste decidiu algo: le de novo
  useEffect(() => on("autotune-changed", () => load()), [load]);

  const act = async (fn: () => Promise<AutoTuneStatus>, ok: string) => {
    setBusy(true);
    const r = await track(fn);
    setBusy(false);
    if (r) {
      setSt(r);
      toast(ok, "ok");
    }
  };

  if (!st) return null;
  const msg = st.last ? (lang === "pt" ? st.last.msg.pt : st.last.msg.en) : null;
  const locked = running || busy;
  const sugKey = perfKeyOf(st.suggest?.profile);
  const sug = sugKey && sugKey !== profileNow && onProfile && perfNames ? sugKey : null;
  return (
    <section className="pane opts-pane at-card" aria-label={x.title}>
      <div className="at-head">
        <span className="at-ico" aria-hidden><Sparkles size={16} /></span>
        <h2>{x.title}</h2>
        <span className="at-sw" title={running ? x.running : undefined}>
          <Switch on={st.enabled} label={x.toggle} disabled={locked}
            onChange={(on) => void act(() => api.autotuneSetEnabled(on), on ? x.turnedOn : x.turnedOff)} />
        </span>
      </div>
      <p className="at-lead">{x.lead}</p>
      {sug && st.suggest && (
        <div className="at-last at-sug">
          <span className="at-k"><Lightbulb size={13} aria-hidden />{x.sugTitle}</span>
          <p>{lang === "pt" ? st.suggest.why.pt : st.suggest.why.en}</p>
          <button type="button" className="btn sub sm" disabled={locked} title={running ? x.running : undefined} onClick={() => onProfile?.(sug)}>
            <Gauge size={13} aria-hidden />{tpl(x.sugBtn, { v: perfNames![sug] })}
          </button>
        </div>
      )}
      {st.last && msg ? (
        <div className="at-last">
          <span className="at-k">{x.last} <i>{when(st.last.at, lang)}</i></span>
          <p>{msg}</p>
        </div>
      ) : st.enabled ? (
        <p className="at-none">{st.counted >= 2 ? x.quiet : tpl(x.none, { n: st.counted })}</p>
      ) : null}
      {!st.enabled && st.last?.kind !== "off" && <p className="at-none">{x.off}</p>}
      {st.enabled && st.pending && <p className="at-wait"><Clock size={13} aria-hidden />{x.pending}</p>}
      {st.active.length > 0 && (
        <div className="at-active">
          <span className="at-k">{x.active}</span>
          <ul>
            {st.active.map((a) => (
              <li key={a.knob}><Check size={13} aria-hidden />{lang === "pt" ? a.text.pt : a.text.en}</li>
            ))}
          </ul>
        </div>
      )}
      <div className="at-foot">
        <span className="at-local">{x.local}</span>
        <button type="button" className="btn sub sm" disabled={locked || st.active.length === 0}
          title={running ? x.running : undefined}
          onClick={() => void act(() => api.autotuneUndo(), x.undone)}>
          <Undo2 size={13} aria-hidden />{x.undo}
        </button>
      </div>
    </section>
  );
}
