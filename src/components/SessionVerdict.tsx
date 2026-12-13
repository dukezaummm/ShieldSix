// Veredito da comparacao: vencedora com coroa, tabela por metrica (coroa na melhor de cada linha),
// avisos de comparacao pouco confiavel e o que mudou entre as sessoes. As contas ficam em lib/sessionCompare.
import { Crown, TriangleAlert } from "lucide-react";
import type { Session } from "../api/types";
import { tpl, useI18n } from "../i18n";
import { differingFields, type Caveat, type DiffKey, type MetricKey, type Reason, type Verdict } from "../lib/sessionCompare";
import { sessionDisplayName } from "../lib/sessionName";
import { SERIES } from "./charts/common";
import { Tooltip } from "./Tooltip";
import { playedSeconds } from "../lib/sessionTime";
import "../styles/compare.css";

const letter = (i: number) => String.fromCharCode(65 + i);

export function SessionVerdict({ sessions, verdict }: { sessions: Session[]; verdict: Verdict }) {
  const { t, f } = useI18n();
  const c = t.cmp;
  const name = (i: number) => `${letter(i)} · ${sessionDisplayName(sessions[i].summary.label, t.perf)}`;
  const { winner, runnerUp, scores } = verdict;
  const tie = verdict.caveats.some((x) => x.kind === "close");

  const reasonText = (r: Reason, good: boolean): string => {
    const m = c.r[r.key];
    const pct = f.num(r.pct, 0);
    if (good) {
      if (r.lowerIsBetter) return r.times ? tpl(c.times, { x: f.num(r.times, 1), m }) : tpl(c.less, { pct, m });
      return tpl(c.more, { pct, m });
    }
    // ponto fraco: a vencedora perde nesta metrica
    return r.lowerIsBetter ? tpl(c.higher, { pct: f.num(r.up ?? (r.pct / Math.max(1e-9, 100 - r.pct)) * 100, 0), m }) : tpl(c.less, { pct, m });
  };

  const caveatText = (x: Caveat): string => {
    switch (x.kind) {
      case "short": return tpl(c.cav.short, { s: name(x.idx), d: f.dur(x.durationS) });
      case "noWorld": return tpl(c.cav.noWorld, { s: name(x.idx) });
      case "durationRatio": return tpl(c.cav.durationRatio, { x: f.num(x.ratio, 1) });
      case "builds": return c.cav.builds;
      case "tech": return c.cav.tech;
      case "close": return tpl(c.cav.close, { p: f.num(x.points, 1) });
      case "settingsChanged": return tpl(c.q.settingsChanged, { s: name(x.idx), k: x.keys.join(", ") });
    }
  };
  const diffLabel = (k: DiffKey): string => (k in c.q.diff ? c.q.diff[k as keyof typeof c.q.diff] : c.diff[k as keyof typeof c.diff]);

  const fmtVal = (key: MetricKey, v: number | null, digits: number): string => {
    if (v === null) return c.noValue;
    switch (key) {
      case "stutMin": return f.num(v, digits);
      case "longest": case "latency": return `${f.num(v, digits)} ${t.units.ms}`;
      case "vram": return f.mb(v);
      default: return `${f.num(v, digits)} ${t.units.fps}`;
    }
  };

  // "?" da nota: regra, pesos e a nota de cada sessao por metrica
  const breakdown = [
    c.scoreRule,
    c.scoreWeights,
    "",
    ...verdict.parts.map((p) => `${c.m[p.key]} (${p.weight}): ${p.scores.map((s, i) => (s === null ? null : `${letter(i)} ${f.num(s * 100, 0)}`)).filter(Boolean).join(" · ")}`),
    "",
    sessions.map((_, i) => `${letter(i)}: ${scores[i] === null ? "-" : f.num(scores[i], 1)}`).join(" · "),
  ].join("\n");

  const diffs = differingFields(sessions);
  // tempo jogado de cada sessao (as antigas caem no tempo medido): sempre visivel no Comparar
  const showDur = sessions.length > 0;
  const diffVal = (v: string | null) => v ?? c.none;
  const warned = verdict.caveats.length > 0;

  return (
    <div className="verdict">
      {winner !== null ? (
        <div className={`vd-card${warned ? " soft" : ""}`} style={{ ["--vd" as string]: SERIES[winner] }}>
          <div className="vd-crown" aria-hidden><Crown size={26} /></div>
          <div className="vd-main">
            <div className="vd-kicker">
              {tie ? c.tie : warned ? c.likely : c.winner}
              <span className="vd-score">{tpl(c.score, { n: f.num(scores[winner], 0) })}</span>
              <Tooltip text={breakdown} label={c.scoreHelp} place="below" />
            </div>
            <div className="vd-name">{name(winner)}</div>
            {tie && runnerUp !== null
              ? <p className="vd-why">{tpl(c.tieSub, { a: name(winner), b: name(runnerUp) })}</p>
              : verdict.reasons.length > 0 && <p className="vd-why">{verdict.reasons.map((r) => reasonText(r, true)).join(", ")}.</p>}
            {!tie && verdict.weakness && <p className="vd-weak">{tpl(c.weakness, { r: reasonText(verdict.weakness, false) })}</p>}
          </div>
          <ol className="vd-rank" aria-label={c.score}>
            {scores.map((s, i) => ({ s, i })).filter((x) => x.s !== null).sort((a, b) => (b.s as number) - (a.s as number)).map(({ s, i }) => (
              <li key={i}>
                <span className="sw-dot" style={{ background: SERIES[i], borderColor: SERIES[i] }} aria-hidden />
                <b>{letter(i)}</b>
                <span className="vd-bar"><i style={{ width: `${Math.max(2, s as number)}%`, background: SERIES[i] }} /></span>
                <span className="mono">{f.num(s, 0)}</span>
              </li>
            ))}
          </ol>
        </div>
      ) : (
        <div className="vd-card soft"><div className="vd-main"><div className="vd-kicker">{c.needTwo}</div></div></div>
      )}

      {warned && (
        <p className="vd-note" role="note">
          <TriangleAlert size={13} aria-hidden />
          <span>{tpl(c.unreliable, { list: verdict.caveats.map(caveatText).join("; ") })}</span>
        </p>
      )}

      <div className="vd-table-wrap">
        <table className="vd-table">
          <thead>
            <tr>
              <th scope="col">{c.metric}</th>
              {sessions.map((s, i) => (
                <th scope="col" key={s.summary.id}>
                  <span className="sw-dot" style={{ background: SERIES[i], borderColor: SERIES[i] }} aria-hidden />
                  {name(i)}
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {verdict.rows.map((r) => (
              <tr key={r.def.key} className={r.scored ? undefined : "dim"}>
                <th scope="row">
                  {c.m[r.def.key]}
                  <small>{r.def.lowerIsBetter ? c.lowerBetter : c.higherBetter} · {tpl(c.weight, { n: r.def.weight })}</small>
                  {r.incomparable && <small className="vd-d bad">{c.q.notComparable} <Tooltip text={c.q.notComparableWhy} label={c.q.notComparable} place="below" /></small>}
                </th>
                {r.values.map((v, i) => {
                  const isBest = r.best === i;
                  const d = r.deltaPct[i];
                  const worse = !isBest && d !== null && Math.abs(d) >= 0.5;
                  return (
                    <td key={i} className={isBest ? "best" : undefined}>
                      <span className="vd-v">
                        {isBest && <Crown size={13} className="vd-mini" aria-label={c.best} />}
                        {fmtVal(r.def.key, v, r.def.digits)}
                      </span>
                      {worse && <small className="vd-d bad">{f.pct(d as number, 0)}</small>}
                      {isBest && <small className="vd-d ok">{c.best}</small>}
                    </td>
                  );
                })}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {verdict.metrics.some((m) => m.warmupExcluded) && <p className="vd-foot">{c.warmup}</p>}

      <div className="vd-diff">
        <h3>{c.diffTitle}</h3>
        {diffs.length === 0 && !showDur ? <p className="vd-foot">{c.diffSame}</p> : (
          <dl>
            {diffs.map((d) => (
              <div key={d.key}>
                <dt>{diffLabel(d.key)}</dt>
                <dd>{d.values.map((v, i) => <span key={i}><b style={{ color: SERIES[i] }}>{letter(i)}</b> {diffVal(v)}</span>)}</dd>
              </div>
            ))}
            {showDur && (
              <div>
                <dt>{c.diff.duration}</dt>
                <dd>{sessions.map((s, i) => <span key={i}><b style={{ color: SERIES[i] }}>{letter(i)}</b> {f.hm(playedSeconds(s.summary))}</span>)}</dd>
              </div>
            )}
          </dl>
        )}
      </div>
    </div>
  );
}

