import { useEffect, useState } from "react";
import { Check, TriangleAlert } from "lucide-react";
import { api, STREAM_BUDGETS, type KitStatus, type StreamBudget } from "../api";
import { tpl, useI18n } from "../i18n";
import { outcomeOf, resultToast } from "../lib/result";
import { useStore } from "../state/store";
import { amdTight, streamAbove3000, streamRec } from "../lib/recommend";
import { recText } from "../lib/recText";
import { Modal } from "./Modal";
import { RecBadge } from "./RecBadge";
import { SetRow } from "./Panel";
import { Seg } from "./Seg";
import { Skeleton } from "./Skeleton";

const isChoice = (v: string | null | undefined): v is StreamBudget => !!v && (STREAM_BUDGETS as readonly string[]).includes(v);

/**
 * stream_budget do options.ini (duke.ps1 option): o LARP so abaixa o orcamento do proprio jogo
 * (3977 MB como Series S, 6236 como Series X: segue o console escolhido), entao numeros iguais ou acima nao mudam nada. Troca so com confirmacao.
 */
export function StreamBudgetPane({ kit, locked }: { kit: KitStatus | null; locked: boolean }) {
  const { t, lang } = useI18n();
  const s = t.tech.stream;
  const { track, toast, refreshKit, info } = useStore();
  // o selo "Recomendado" unico do app: o recommended do kit (tabela por VRAM), com o porque no title
  const rec = streamRec(kit, info, recText(lang));
  const [ask, setAsk] = useState<StreamBudget | null>(null);
  const [busy, setBusy] = useState(false);
  // o valor que o kit acabou de gravar: selecionado ja, ate a releitura do estado chegar
  const [picked, setPicked] = useState<StreamBudget | null>(null);
  // um estado do kit novo chegou: ele manda (o valor otimista sai)
  useEffect(() => { setPicked(null); }, [kit]);
  const sb = kit?.stream_budget ?? null;
  const firstRun = !!kit?.needs_first_run;
  const disabled = !kit || !sb || firstRun || locked || busy;
  const own = sb?.title_own_mb ?? 3977;
  // o orcamento do jogo segue o console escolhido (card Console): 3977 MB como Series S, 6236 como Series X
  const consoleName = sb?.console === "series-x" ? "Series X" : "Series S";
  const label = (v: string) => (v === "default" ? s.game : tpl(s.mb, { mb: v }));
  const noEffect = (v: string) => v !== "default" && Number(v) >= own;

  const run = async (v: StreamBudget) => {
    setBusy(true);
    const r = await track(() => api.kitStreamBudget(v));
    setBusy(false);
    setAsk(null);
    if (r) {
      const m = resultToast(r, t, s.label, label(v));
      toast(m.text, m.kind);
      if (outcomeOf(r) !== "fail") setPicked(v);
      // o valor otimista sai quando um estado do kit novo chegar (uma releitura descartada pela sequencia
      // ou que falhou nao faz a selecao piscar no valor antigo)
      await refreshKit();
    }
  };

  const state = !kit ? null
    : !sb ? s.needKit
    : firstRun ? s.firstRun
    : !sb.valid_choice && sb.current !== "default" ? tpl(s.byHand, { v: sb.current })
    : sb.no_effect ? tpl(s.nowNoEffect, { mb: sb.current, own, console: consoleName })
    : sb.effective_source === "asked" ? tpl(s.nowAsked, { mb: sb.effective_mb ?? sb.current, own })
    : sb.effective_source === "auto" ? tpl(s.nowAuto, { mb: sb.effective_mb ?? "?" })
    : tpl(s.nowTitle, { own, console: consoleName });
  const gb = sb?.vram_mb ? Math.round(sb.vram_mb / 1024) : null;
  // Radeon de ate 12 GB aberta como Series X com mais de 3000 MB: a memoria de video enche (relato de campo)
  const amdX = !!sb && !firstRun && sb.console === "series-x" && amdTight(kit, info) && streamAbove3000(kit);
  // dica curta na mesma linha do estado (inteira no title)
  const hint = !sb || firstRun ? null
    : [rec.v && gb ? tpl(s.recHint, { gb, v: label(rec.v) }) : null, sb.chosen_by_kit ? s.chosen : null].filter(Boolean).join(" ") || null;

  // o modal fica fora do painel: o backdrop-filter do .pane prenderia o position: fixed dentro dele
  return (
    <>
      <div className="a-stream">
        {!kit ? <Skeleton h={48} /> : (
          <SetRow title={s.title} help={tpl(s.help, { own, console: consoleName })} helpLabel={tpl(t.tech.helpFor, { name: s.label })} desc={s.desc}>
            <div className="tset-c">
              <Seg<StreamBudget>
                variant="pills" label={s.label} value={picked ?? (isChoice(sb?.current) ? sb!.current as StreamBudget : null)} disabled={disabled}
                options={STREAM_BUDGETS.map((v) => ({
                  value: v,
                  label: (
                    <>
                      {noEffect(v) ? <span className="sb-dim" title={tpl(s.noEffectHint, { own, console: consoleName })}>{label(v)}</span> : label(v)}
                      {rec.v === v && <RecBadge why={rec.why} />}
                      {noEffect(v) && <span className="sr-only">. {tpl(s.noEffectHint, { own, console: consoleName })}</span>}
                    </>
                  ),
                }))}
                onChange={(v) => { if (!disabled && v !== sb?.current) setAsk(v); }}
              />
            </div>
            {amdX && (
              <p className="warn small tset-w">
                <TriangleAlert size={12} aria-hidden /> {tpl(s.amdX, { gb: gb ?? 12 })}{" "}
                <button type="button" className="btn sub sm" disabled={disabled} onClick={() => setAsk("3000")}>{s.amdXUse}</button>
              </p>
            )}
            {state && (
              <p className={`tset-s ${sb?.effective_source === "asked" && !firstRun ? "tw-on" : "muted"}`} role="status" title={[state, hint].filter(Boolean).join(" ")}>
                {sb?.effective_source === "asked" && !firstRun && <Check size={12} aria-hidden />}{state}{hint && <span className="tset-x"> {hint}</span>}
              </p>
            )}
          </SetRow>
        )}
      </div>
      {ask && sb && (
        <Modal title={s.confirmTitle} tone="warn" confirmLabel={s.apply} busy={busy} enterConfirms onClose={() => setAsk(null)} onConfirm={() => void run(ask)}>
          <p className="warn small"><TriangleAlert size={12} aria-hidden /> {noEffect(ask) ? tpl(s.confirmNoEffect, { v: label(ask), own, console: consoleName }) : s.confirmLead}</p>
          <table className="diff">
            <tbody>
              <tr>
                <th>{s.row}</th>
                <td>{label(sb.current)}</td>
                <td aria-hidden>{"→"}</td>
                <td><b>{label(ask)}</b></td>
              </tr>
            </tbody>
          </table>
          <p className="sub small">{s.confirmNote}</p>
        </Modal>
      )}
    </>
  );
}
