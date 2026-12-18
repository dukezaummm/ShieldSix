// Comparar A/B (Desempenho): duas sessoes lado a lado, a diferenca de B contra A, um veredito simples e os
// avisos de quando nao da para comparar. As contas ficam no backend (abtest.rs); aqui so mostra.
// "Testar um ajuste": guarda a ultima partida como A e a proxima vira B (o backend pega a B ao gravar a partida).
import { useCallback, useEffect, useState } from "react";
import { ArrowLeftRight, CircleCheck, FlaskConical, Gauge, TriangleAlert, Trophy, X } from "lucide-react";
import { api, type AbComparison, type AbPlan, type AbRow, type AbWarn, type AbWhich, type SessionSummary } from "../api";
import { tpl, useI18n, type Dict } from "../i18n";
import { OPT_BY_ID, tx } from "../lib/larpOptions";
import { modeChip } from "../lib/sessionCompare";
import { sessionDisplayName } from "../lib/sessionName";
import { useStore } from "../state/store";
import { SERIES } from "./charts/common";
import { Dropdown, type DropItem } from "./Dropdown";
import { Label } from "./Panel";
import { Skeleton } from "./Skeleton";
import "../styles/compare.css";

export type AbPicks = { a: string | null; b: string | null };
type T = Dict["ab"];

const DIGITS: Record<AbRow["metric"], number> = { fps_avg: 1, fps_screen: 1, low1: 1, low01: 2, stutters_pm: 2, longest_ms: 0 };

export function AbCompare({ sessions, picks, setPicks }: { sessions: SessionSummary[]; picks: AbPicks; setPicks: (p: AbPicks) => void }) {
  const { t, f } = useI18n();
  const ta = t.ab;
  const { run, toast, game } = useStore();
  const [plan, setPlan] = useState<AbPlan | null>(null);
  const [cmp, setCmp] = useState<AbComparison | null>(null);
  // a comparacao falhou (sessao apagada, resumo corrompido): mostra o erro, nao o carregando para sempre
  const [failed, setFailed] = useState(false);
  const [busy, setBusy] = useState(false);

  // o teste pode ter ganho a B quando a partida acabou: rele quando a lista de sessoes muda
  const listKey = sessions.map((s) => s.id).join("|");
  useEffect(() => {
    let dead = false;
    void api.abtestPlan().then((p) => { if (!dead) setPlan(p ?? null); }).catch(() => undefined);
    return () => { dead = true; };
  }, [listKey]);

  // escolha padrao: a penultima como A e a ultima como B (ou as do teste, quando pronto)
  const known = (id: string | null) => !!id && sessions.some((s) => s.id === id);
  const a = known(picks.a) ? picks.a : sessions[1]?.id ?? null;
  const b = known(picks.b) ? picks.b : sessions[0]?.id ?? null;

  useEffect(() => {
    setFailed(false);
    if (!a || !b || a === b) { setCmp(null); return; }
    let dead = false;
    setCmp(null);
    void run(() => api.abtestCompare(a, b)).then((r) => { if (dead) return; if (r) setCmp(r); else setFailed(true); });
    return () => { dead = true; };
  }, [a, b, run, plan?.b]);

  const nameOf = useCallback((id: string | null) => {
    const s = sessions.find((x) => x.id === id);
    return s ? sessionDisplayName(s.label, t.perf) : "";
  }, [sessions, t.perf]);

  const items: DropItem[] = sessions.map((x) => ({
    id: x.id,
    label: sessionDisplayName(x.label, t.perf),
    // o tempo medido no jogo: o mesmo que a checagem de tempos parecidos usa
    meta: `${f.datetime(x.started_at)} · ${f.hm(x.duration_s)} · ${f.num(x.fps_avg, 1)} ${t.units.fps}${modeChip(x) ? ` · ${modeChip(x)}` : ""}`,
  }));

  const startTest = async () => {
    setBusy(true);
    const p = await run(() => api.abtestPlanStart(null));
    setBusy(false);
    if (p) { setPlan(p); toast(ta.testStarted, "ok"); }
  };
  const endTest = async () => {
    setBusy(true);
    const r = await run(() => api.abtestPlanClear());
    setBusy(false);
    if (r !== undefined) { setPlan(null); toast(ta.testEnded); }
  };

  if (sessions.length < 2) {
    return (
      <section className="ab">
        <Label hint={ta.sub}>{ta.title}</Label>
        <TestCard ta={ta} plan={plan} nameOf={nameOf} busy={busy || game.running} onStart={startTest} onEnd={endTest} onSee={() => undefined} canStart={sessions.length > 0} />
        <div className="ccard"><p className="sub">{ta.needTwo}</p></div>
      </section>
    );
  }

  return (
    <section className="ab">
      <Label hint={ta.sub}>{ta.title}</Label>
      <TestCard
        ta={ta} plan={plan} nameOf={nameOf} busy={busy || game.running} canStart
        onStart={startTest} onEnd={endTest} onSee={() => plan?.b && setPicks({ a: plan.a, b: plan.b })}
      />
      <div className="ab-picks ccard">
        <div className="ab-pick">
          <span className="ab-tag" style={{ background: SERIES[0] }} aria-hidden>A</span>
          <Dropdown items={items} value={a} onChange={(id) => setPicks({ a: id, b })} label={ta.pickA} />
        </div>
        <button type="button" className="btn sub icon" aria-label={ta.swap} title={ta.swap} onClick={() => setPicks({ a: b, b: a })}>
          <ArrowLeftRight size={15} aria-hidden />
        </button>
        <div className="ab-pick">
          <span className="ab-tag" style={{ background: SERIES[1] }} aria-hidden>B</span>
          <Dropdown items={items} value={b} onChange={(id) => setPicks({ a, b: id })} label={ta.pickB} />
        </div>
      </div>
      {a === b ? <div className="ccard"><p className="sub">{ta.pickTwo}</p></div>
        : failed ? <div className="ccard"><p className="sub">{ta.failed}</p></div>
        : cmp ? <AbResult cmp={cmp} names={{ a: nameOf(a), b: nameOf(b) }} planned={!!plan?.b && plan.a === a && plan.b === b} />
        : <div className="ccard" aria-busy="true"><Skeleton h={80} /><Skeleton h={220} /></div>}
    </section>
  );
}

function TestCard({ ta, plan, nameOf, busy, canStart, onStart, onEnd, onSee }: {
  ta: T; plan: AbPlan | null; nameOf: (id: string | null) => string; busy: boolean; canStart: boolean;
  onStart: () => void; onEnd: () => void; onSee: () => void;
}) {
  return (
    <div className={`ab-test ccard${plan ? " on" : ""}`}>
      <FlaskConical size={18} aria-hidden className="ab-test-ico" />
      <div className="ab-test-t">
        <b>{ta.test}</b>
        <span>
          {!plan ? ta.testIdle
            : plan.b ? tpl(ta.testReady, { a: nameOf(plan.a), b: nameOf(plan.b) })
            : tpl(ta.testWait, { s: nameOf(plan.a) })}
        </span>
      </div>
      <div className="ab-test-act">
        {!plan && <button type="button" className="btn sub" disabled={busy || !canStart} onClick={onStart}><FlaskConical size={14} aria-hidden />{ta.testStart}</button>}
        {plan?.b && <button type="button" className="btn primary" onClick={onSee}><Gauge size={14} aria-hidden />{ta.testSee}</button>}
        {plan && <button type="button" className="btn sub" disabled={busy} onClick={onEnd}><X size={14} aria-hidden />{plan.b ? ta.testEnd : ta.testCancel}</button>}
      </div>
    </div>
  );
}

/** As variaveis de abertura de cada lado em texto de gente: o nome da opcao no catalogo e o valor que A e B
 *  receberam de verdade (lido do log de cada partida). As que o catalogo nao tem viram so uma contagem. */
export function varsText(cmp: Pick<AbComparison, "a" | "b">, keys: string[], ta: T, lang: "pt" | "en"): string {
  const val = (side: string[] | undefined, k: string) => {
    const v = (side ?? []).find((x) => x.startsWith(`${k}=`))?.slice(k.length + 1) ?? "";
    const o = OPT_BY_ID.get(`env:${k}`);
    if (!v) return ta.varsDef;
    const picked = o?.pick?.v[v];
    if (picked) return tx(picked, lang);
    return v === "1" ? ta.varsOn : v === "0" ? ta.varsOff : v;
  };
  const known = keys.filter((k) => OPT_BY_ID.has(`env:${k}`));
  const parts = known.map((k) => `${tx(OPT_BY_ID.get(`env:${k}`)!.label, lang)} (A: ${val(cmp.a.vars, k)}, B: ${val(cmp.b.vars, k)})`);
  const other = keys.length - known.length;
  if (other > 0) parts.push(tpl(ta.varsOther, { n: other }));
  return parts.join("; ");
}

function warnText(w: AbWarn, ta: T, names: Record<AbWhich, string>, planned: boolean, f: ReturnType<typeof useI18n>["f"], cmp: AbComparison, lang: "pt" | "en"): string {
  const side = (s: AbWhich) => `${s.toUpperCase()} (${names[s]})`;
  const keys = (k: string[]) => k.map((x) => ta.q[x as keyof T["q"]] ?? x).join(", ");
  switch (w.kind) {
    case "short": return tpl(ta.w.short, { s: side(w.side), d: f.dur(w.duration_s) });
    case "no_world": return tpl(ta.w.no_world, { s: side(w.side) });
    case "duration": return tpl(ta.w.duration, { x: f.num(w.ratio, 1) });
    case "first_after_update": return tpl(ta.w.first_after_update, { s: side(w.side) });
    case "resolution": return tpl(ta.w.resolution, { a: w.a, b: w.b });
    case "preset": return tpl(planned ? ta.w.presetPlanned : ta.w.preset, { k: keys(w.keys) });
    case "changed_during": return tpl(ta.w.changed_during, { s: side(w.side), k: keys(w.keys) });
    case "build": return ta.w.build;
    case "vars": return tpl(planned ? ta.w.varsPlanned : ta.w.vars, { k: varsText(cmp, w.keys, ta, lang) });
    case "vars_same": return tpl(ta.w.vars_same, { k: varsText(cmp, w.keys, ta, lang) });
  }
}

export function AbResult({ cmp, names, planned }: { cmp: AbComparison; names: Record<AbWhich, string>; planned: boolean }) {
  const { t, f, lang } = useI18n();
  const ta = t.ab;
  const v = cmp.verdict;
  const who = (s: AbWhich) => s.toUpperCase();
  const head = v.kind === "faster" ? tpl(ta.faster, { s: who(v.who), p: f.num(v.pct, v.pct < 10 ? 1 : 0) })
    : v.kind === "tie" ? tpl(ta.tie, { p: f.num(v.pct, 1) }) : ta.noData;
  const sub = v.kind === "faster" ? ta.fasterSub : v.kind === "tie" ? ta.tieSub : "";
  // a frase cita so a metrica que a tabela tambem marca para esse lado
  const by = (m: AbRow["metric"]) => cmp.rows.find((r) => r.metric === m)?.better === cmp.steadier;
  const steady = !cmp.steadier ? null
    : by("low1") && by("stutters_pm") ? tpl(ta.steadier, { s: who(cmp.steadier) })
    : by("stutters_pm") ? tpl(ta.steadierStut, { s: who(cmp.steadier) })
    : tpl(ta.steadierLow, { s: who(cmp.steadier) });
  const tone = v.kind === "faster" ? SERIES[v.who === "a" ? 0 : 1] : "var(--muted)";
  // o aviso do ajuste testado fica neutro: ele e o motivo do teste, nao um problema
  const mine = (w: AbWarn) => planned && (w.kind === "preset" || w.kind === "vars");
  const hard = cmp.warnings.filter((w) => !mine(w));
  const soft = cmp.warnings.filter(mine);
  return (
    <div className="verdict ab-result">
      <div className="vd-card ab-vd" style={{ ["--vd" as string]: tone }}>
        <div className="vd-crown" aria-hidden>{v.kind === "faster" ? <Trophy size={24} /> : <Gauge size={24} />}</div>
        <div className="vd-main">
          <span className="vd-kicker">{ta.title}</span>
          <span className="vd-name ab-head">{head}</span>
          {sub && <span className="vd-why">{sub}</span>}
          {steady && <span className="vd-why">{steady}</span>}
        </div>
        <div className={`ab-ok${cmp.comparable ? " yes" : " no"}`}>
          {cmp.comparable ? <CircleCheck size={16} aria-hidden /> : <TriangleAlert size={16} aria-hidden />}
          <span><b>{cmp.comparable ? ta.ok : ta.careful}</b>{cmp.comparable && <small>{ta.okSub}</small>}</span>
        </div>
      </div>
      {hard.length > 0 && (
        <ul className="ab-warns">
          {hard.map((w, i) => <li key={i} className="vd-note"><TriangleAlert size={14} aria-hidden />{warnText(w, ta, names, planned, f, cmp, lang)}</li>)}
        </ul>
      )}
      {soft.map((w, i) => <p key={i} className="ab-planned"><FlaskConical size={14} aria-hidden />{warnText(w, ta, names, planned, f, cmp, lang)}</p>)}
      <div className="vd-table-wrap">
        <table className="vd-table ab-table">
          <thead>
            <tr>
              <th scope="col">{ta.metric}</th>
              <th scope="col"><span className="sw-dot" style={{ background: SERIES[0] }} aria-hidden />A · {names.a}</th>
              <th scope="col"><span className="sw-dot" style={{ background: SERIES[1] }} aria-hidden />B · {names.b}</th>
              <th scope="col">{ta.diff}</th>
            </tr>
          </thead>
          <tbody>
            {cmp.rows.map((r) => {
              const hint = r.metric === "fps_screen" && (cmp.a.generated || cmp.b.generated) ? ta.mHint.fps_screen_gen : ta.mHint[r.metric];
              const val = (x: number | null) => (x === null ? <span className="dim">{ta.noValue}</span> : <span className="vd-v">{f.num(x, DIGITS[r.metric])}{r.metric === "longest_ms" ? ` ${t.units.ms}` : ""}</span>);
              const good = r.better === "b";
              const d = r.diff_pct;
              return (
                <tr key={r.metric}>
                  <th scope="row">{ta.m[r.metric]}<small>{hint}</small></th>
                  <td className={r.better === "a" ? "best" : undefined}>{val(r.a)}</td>
                  <td className={r.better === "b" ? "best" : undefined}>{val(r.b)}</td>
                  <td>
                    {d === null ? <span className="dim">-</span>
                      : r.better === null ? <span className="vd-d">{ta.same}</span>
                      : <span className={`vd-d ab-d ${good ? "ok" : "bad"}`}>{d > 0 ? "+" : ""}{f.num(d, Math.abs(d) < 10 ? 1 : 0)}%</span>}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
      {(cmp.a.warmup_out || cmp.b.warmup_out) && <p className="vd-foot">{ta.warmup}</p>}
    </div>
  );
}
