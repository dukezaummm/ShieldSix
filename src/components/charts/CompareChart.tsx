// Comparacao de ate 3 sessoes: barras agrupadas por metrica + linhas de FPS alinhadas pelo tempo.
import { useMemo, useState } from "react";
import { scaleBand, scaleLinear } from "d3-scale";
import { curveLinear, line } from "d3-shape";
import type { Sample, Session } from "../../api/types";
import { useI18n } from "../../i18n";
import { sessionMetrics } from "../../lib/sessionCompare";
import { C, ChartTip, SERIES, useReducedMotion, useSize } from "./common";
import { niceTop } from "./TimelineChart";

export type CompareMetric = { key: string; label: string; digits: number; value: (s: Session) => number; lowerIsBetter?: boolean };

export function useCompareMetrics(): CompareMetric[] {
  const { t } = useI18n();
  return useMemo(() => [
    { key: "avg", label: t.perf.mAvg, digits: 1, value: (s) => s.summary.fps_avg },
    { key: "low1", label: `${t.perf.mLow1} (${t.common.approx})`, digits: 1, value: (s) => s.summary.low1_fps },
    { key: "stm", label: t.perf.mStutMin, digits: 2, value: (s) => sessionMetrics(s).stutMin ?? 0, lowerIsBetter: true },
    { key: "prep", label: t.perf.mPrep, digits: 1, value: (s) => s.summary.prep_ms_median, lowerIsBetter: true },
  ], [t]);
}

const MB = { top: 22, right: 8, bottom: 26, left: 8 };

/** Barras agrupadas: cada metrica tem a sua propria escala (unidades diferentes), valor escrito na barra. */
export function GroupedBars({ sessions, animKey, colors = SERIES }: { sessions: Session[]; animKey: string; colors?: string[] }) {
  const { f, t } = useI18n();
  const metrics = useCompareMetrics();
  const [ref, { w, h }] = useSize<HTMLDivElement>();
  const reduce = useReducedMotion();
  const iw = Math.max(0, w - MB.left - MB.right);
  const ih = Math.max(0, h - MB.top - MB.bottom);
  const gx = scaleBand<string>().domain(metrics.map((m) => m.key)).range([0, iw]).paddingInner(0.22).paddingOuter(0.04);
  const ix = scaleBand<number>().domain(sessions.map((_, i) => i)).range([0, gx.bandwidth()]).paddingInner(0.14);
  return (
    <div className="bars" ref={ref} role="img" aria-label={t.perf.compare}>
      {w > 0 && h > 0 && (
        <svg width={w} height={h} className="csvg">
          <g transform={`translate(${MB.left},${MB.top})`}>
            <line x1={0} x2={iw} y1={ih} y2={ih} stroke={C.line2} />
            {metrics.map((m) => {
              const vals = sessions.map(m.value);
              const max = Math.max(1e-9, ...vals);
              const y = scaleLinear().domain([0, max * 1.15]).range([ih, 0]);
              const gx0 = gx(m.key) ?? 0;
              return (
                <g key={m.key} transform={`translate(${gx0},0)`}>
                  <g key={animKey} className={reduce ? "" : "cgrow"}>
                    {vals.map((v, i) => {
                      const bh = Math.max(2, ih - y(v));
                      return <rect key={i} x={ix(i) ?? 0} y={ih - bh} width={ix.bandwidth()} height={bh} rx={4} fill={colors[i]} opacity={0.88} />;
                    })}
                  </g>
                  {vals.map((v, i) => (
                    <text key={i} x={(ix(i) ?? 0) + ix.bandwidth() / 2} y={y(v) - 6} textAnchor="middle" className="caxis val" fill={colors[i]}>
                      {f.num(v, m.digits)}
                    </text>
                  ))}
                  <text x={gx.bandwidth() / 2} y={ih + 18} textAnchor="middle" className="caxis">{m.label}</text>
                </g>
              );
            })}
          </g>
        </svg>
      )}
    </div>
  );
}

const ML = { top: 12, right: 12, bottom: 26, left: 44 };

/** Linhas de FPS sobrepostas, alinhadas por t (segundos desde a primeira amostra no mundo). */
export function OverlayLines({ sessions, animKey, colors = SERIES }: { sessions: Session[]; animKey: string; colors?: string[] }) {
  const { f, t } = useI18n();
  const [ref, { w, h }] = useSize<HTMLDivElement>();
  const [hoverT, setHoverT] = useState<number | null>(null);
  const geo = useMemo(() => {
    const iw = Math.max(0, w - ML.left - ML.right);
    const ih = Math.max(0, h - ML.top - ML.bottom);
    const maxT = Math.max(1, ...sessions.map((s) => s.samples[s.samples.length - 1]?.t ?? 0));
    const maxV = Math.max(1, ...sessions.flatMap((s) => s.samples.map((x) => x.fps)));
    const top = niceTop(maxV * 1.08);
    const x = scaleLinear().domain([0, maxT]).range([0, iw]);
    const y = scaleLinear().domain([0, top]).range([ih, 0]);
    const ln = line<Sample>().x((s) => x(s.t)).y((s) => y(s.fps)).curve(curveLinear);
    return {
      iw, ih, x, y, maxT, paths: sessions.map((s) => ln(s.samples) ?? ""),
      yTicks: [0, 1, 2, 3, 4].map((i) => (top * i) / 4), xTicks: [0, 1, 2, 3, 4, 5].map((i) => (maxT * i) / 5),
    };
  }, [sessions, w, h]);
  const near = (s: Session, tt: number) => {
    let best: Sample | null = null;
    for (const x of s.samples) if (!best || Math.abs(x.t - tt) < Math.abs(best.t - tt)) best = x;
    return best;
  };
  const tip = hoverT !== null
    ? `${f.clock(hoverT)} · ` + sessions.map((s, i) => `${String.fromCharCode(65 + i)} ${f.num(near(s, hoverT)?.fps ?? null, 1)}`).join(" · ")
    : "";
  const hx = hoverT !== null ? ML.left + geo.x(hoverT) : 0;
  return (
    <div className="tl" ref={ref} role="img" aria-label={t.perf.lines}>
      {w > 0 && h > 0 && (
        <svg width={w} height={h} className="csvg">
          {geo.yTicks.map((v) => (
            <g key={v} transform={`translate(0,${ML.top + geo.y(v)})`}>
              <line x1={ML.left} x2={ML.left + geo.iw} stroke={C.line2} strokeDasharray="3 5" />
              <text x={ML.left - 8} y={4} textAnchor="end" className="caxis">{f.num(v, 0)}</text>
            </g>
          ))}
          {geo.xTicks.map((v, i) => (
            <text key={i} x={ML.left + geo.x(v)} y={h - 8} textAnchor={i === 0 ? "start" : i === 5 ? "end" : "middle"} className="caxis">{f.clock(v)}</text>
          ))}
          <g transform={`translate(${ML.left},${ML.top})`}>
            <g key={animKey} className="cdraw">
              {geo.paths.map((d, i) => (
                <path key={i} d={d} fill="none" stroke={colors[i]} strokeWidth={i === 0 ? 2.5 : 2} strokeLinecap="round" strokeLinejoin="round"
                  pathLength={1} className="cline" opacity={i === 0 ? 1 : 0.85} />
              ))}
            </g>
            {hoverT !== null && <line x1={geo.x(hoverT)} x2={geo.x(hoverT)} y1={0} y2={geo.ih} stroke={C.text} opacity={0.5} />}
            {hoverT !== null && sessions.map((s, i) => {
              const p = near(s, hoverT);
              return p ? <circle key={i} cx={geo.x(p.t)} cy={geo.y(p.fps)} r={5} fill={colors[i]} stroke={C.card} strokeWidth={2} /> : null;
            })}
            <rect width={geo.iw} height={geo.ih} fill="transparent"
              onMouseMove={(e) => {
                const r = e.currentTarget.getBoundingClientRect();
                setHoverT(Math.max(0, Math.min(geo.maxT, geo.x.invert(e.clientX - r.left))));
              }}
              onMouseLeave={() => setHoverT(null)} />
          </g>
        </svg>
      )}
      {hoverT !== null && <ChartTip x={hx} y={4} width={w}>{tip}</ChartTip>}
      <span className="sr-only" aria-live="polite">{tip}</span>
    </div>
  );
}
