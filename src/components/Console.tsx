import { useEffect, useState } from "react";
import { Check, TriangleAlert } from "lucide-react";
import { api, CONSOLES, type ConsoleChoice, type KitStatus } from "../api";
import { tpl, useI18n } from "../i18n";
import { outcomeOf, resultToast } from "../lib/result";
import { useStore } from "../state/store";
import { consoleRec } from "../lib/recommend";
import { recText } from "../lib/recText";
import { Modal } from "./Modal";
import { RecBadge } from "./RecBadge";
import { SetRow } from "./Panel";
import { Seg } from "./Seg";
import { Skeleton } from "./Skeleton";

/**
 * Console com que o jogo abre (duke.ps1 option -Key console): Series S e o padrao e nunca muda sozinho.
 * Series X: recomendado so em placa dedicada de 16 GB ou mais (guia do LARP), "nao recomendado" abaixo
 * de 12 GB (Device Lost / WaterTarget), bloqueado em graficos integrados. Troca so com confirmacao.
 */
export function ConsolePane({ kit, locked }: { kit: KitStatus | null; locked: boolean }) {
  const { t, lang } = useI18n();
  const s = t.tech.console;
  const { track, toast, refreshKit, info } = useStore();
  // o selo "Recomendado" unico do app: o recommended do kit para esta placa, com o porque no title
  const rec = consoleRec(kit, info, recText(lang));
  const [ask, setAsk] = useState<ConsoleChoice | null>(null);
  const [busy, setBusy] = useState(false);
  // a escolha que o kit acabou de gravar: aparece ja na selecao, ate a releitura do estado chegar
  const [picked, setPicked] = useState<ConsoleChoice | null>(null);
  // um estado do kit novo chegou: ele manda (o valor otimista sai)
  useEffect(() => { setPicked(null); }, [kit]);
  const c = kit?.console ?? null;
  const firstRun = !!kit?.needs_first_run;
  const disabled = !kit || !c || firstRun || locked || busy;
  const fit = c?.series_x_fit ?? "unknown";
  const name = (v: ConsoleChoice) => (v === "series-x" ? s.x : s.s);
  const gb = c?.vram_mb ? Math.round(c.vram_mb / 1024) : null;

  const run = async (v: ConsoleChoice) => {
    setBusy(true);
    const r = await track(() => api.kitConsole(v));
    setBusy(false);
    setAsk(null);
    if (r) {
      const m = resultToast(r, t, s.label, name(v));
      toast(m.text, m.kind);
      if (outcomeOf(r) !== "fail") setPicked(v);
      // o valor otimista sai quando um estado do kit novo chegar (uma releitura descartada pela sequencia
      // ou que falhou nao faz a selecao piscar no valor antigo)
      await refreshKit();
    }
  };

  const pick = (v: ConsoleChoice) => {
    if (disabled || v === c?.current) return;
    if (v === "series-x" && fit === "blocked") return;
    setAsk(v);
  };

  const state = !kit ? null
    : !c ? s.needKit
    : firstRun ? s.firstRun
    : c.current === "series-x" ? tpl(s.nowX, { mb: c.title_stream_mb ?? 6236 })
    : tpl(s.nowS, { mb: c.title_stream_mb ?? 3977 });

  // dica curta na mesma linha do estado (inteira no title)
  const hint = !c || firstRun ? null
    : fit === "blocked" ? s.blockedHint
    : c.recommended && gb ? tpl(s.recHint, { gb, v: name(c.recommended) })
    : null;

  const tag = (v: ConsoleChoice) => {
    if (rec.v === v) return <RecBadge why={rec.why} />;
    if (v === "series-s") return null;
    if (fit === "blocked") return <span className="cs-bad">{s.blocked}</span>;
    if (fit === "not_recommended") return <span className="cs-bad">{s.bad}</span>;
    return null;
  };

  const lead = ask === "series-s" ? s.confirmS
    : fit === "not_recommended" ? tpl(s.confirmXBad, { gb: gb ?? "?" })
    : fit === "possible" ? `${s.confirmX} ${s.confirmXMaybe}`
    : s.confirmX;

  // linha do cartao "Memoria" (Tecnologias); o modal fica fora do painel: o backdrop-filter do .pane prenderia o position: fixed dentro dele
  return (
    <>
      <div className="a-console">
        {!kit ? <Skeleton h={48} /> : (
          <SetRow title={s.title} help={s.help} helpLabel={tpl(t.tech.helpFor, { name: s.label })} desc={s.desc}>
            <div className="tset-c">
              <Seg<ConsoleChoice>
                variant="pills" label={s.label} value={c ? picked ?? c.current : null} disabled={disabled}
                options={CONSOLES.map((v) => ({ value: v, label: <>{name(v)}{tag(v)}</> }))}
                onChange={pick}
              />
            </div>
            {state && (
              <p className={`tset-s ${c?.chosen_by_kit && c.current === "series-x" && !firstRun ? "tw-on" : "muted"}`} role="status" title={[state, hint].filter(Boolean).join(" ")}>
                {c?.current === "series-x" && !firstRun && <Check size={12} aria-hidden />}{state}{hint && <span className="tset-x"> {hint}</span>}
              </p>
            )}
            {c?.menu_overrides && <p className="warn small tset-w"><TriangleAlert size={12} aria-hidden /> {s.menuOverrides}</p>}
          </SetRow>
        )}
      </div>
      {ask && c && (
        <Modal
          title={s.confirmTitle} tone="warn" confirmLabel={s.apply} busy={busy} enterConfirms
          onClose={() => setAsk(null)} onConfirm={() => void run(ask)}
        >
          <p className="warn small"><TriangleAlert size={12} aria-hidden /> {lead}</p>
          <table className="diff">
            <tbody>
              <tr>
                <th>{s.row}</th>
                <td>{name(c.current)}</td>
                <td aria-hidden>{"→"}</td>
                <td><b>{name(ask)}</b></td>
              </tr>
            </tbody>
          </table>
          <p className="sub small">{s.confirmNote}</p>
        </Modal>
      )}
    </>
  );
}
