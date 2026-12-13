// Barras verticais arredondadas (4px), opacidade pela grandeza, hover apaga as outras para .3.
import { useMemo, useState } from "react";
import { bin, quantile } from "d3-array";
import { scaleBand, scaleLinear } from "d3-scale";
import type { Sample } from "../../api/types";
import { tpl, useI18n } from "../../i18n";
import { C, ChartTip, useReducedMotion, useSize } from "./common";
import { niceTop } from "./TimelineChart";

export type Bar = { key: string; label: string; value: number; sub?: string; tip: string };

const M = { top: 12, right: 8, bottom: 34, left: 44 };

export function BarChart({ bars, animKey, label, yDigits = 0, color = C.cyan, markers = [] }: {
  bars: Bar[];
  animKey: string;
  label: string;
  yDigits?: number;
  color?: string;
  /** linhas verticais rotuladas (ex: mediana), posicao em indice de barra fracionario */
  markers?: { at: number; label: string }[];
}) {
  const { f } = useI18n();
  const [ref, { w, h }] = useSize<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const reduce = useReducedMotion();
  const geo = useMemo(() => {
    const iw = Math.max(0, w - M.left - M.right);
    const ih = Math.max(0, h - M.top - M.bottom);
    const max = Math.max(1e-9, ...bars.map((b) => b.value));
    const top = niceTop(max * 1.1);
    const x = scaleBand<number>().domain(bars.map((_, i) => i)).range([0, iw]).paddingInner(bars.length > 12 ? 0.18 : 0.32).paddingOuter(0.12);
    const y = scaleLinear().domain([0, top]).range([ih, 0]);
    return { iw, ih, x, y, max, ticks: [0, 1, 2, 3, 4].map((i) => (top * i) / 4) };
  }, [bars, w, h]);
  const every = Math.max(1, Math.ceil(bars.length / 8));
  const hb = hover !== null ? bars[hover] : null;
  const hx = hb && hover !== null ? M.left + (geo.x(hover) ?? 0) + geo.x.bandwidth() / 2 : 0;

  return (
    <div className="bars" ref={ref} role="img" aria-label={label}>
      {w > 0 && h > 0 && (
        <svg width={w} height={h} className="csvg">
          {geo.ticks.map((v) => (
            <g key={v} transform={`translate(0,${M.top + geo.y(v)})`}>
              <line x1={M.left} x2={M.left + geo.iw} stroke={C.line2} strokeDasharray="3 5" />
              <text x={M.left - 8} y={4} textAnchor="end" className="caxis">{f.num(v, yDigits)}</text>
            </g>
          ))}
          <g transform={`translate(${M.left},${M.top})`}>
            <g key={animKey} className={reduce ? "" : "cgrow"}>
              {bars.map((b, i) => {
                const x = geo.x(i) ?? 0;
                const bh = Math.max(b.value > 0 ? 2 : 0, geo.ih - geo.y(b.value));
                const dim = hover !== null && hover !== i;
                return (
                  <rect key={b.key} x={x} y={geo.ih - bh} width={geo.x.bandwidth()} height={bh} rx={4}
                    fill={color} opacity={dim ? 0.3 * (0.4 + 0.6 * (b.value / geo.max)) : 0.4 + 0.6 * (b.value / geo.max)}
                    className="cbar" />
                );
              })}
            </g>
            {markers.map((m, k) => {
              const step = geo.x.step();
              const mx = (geo.x(0) ?? 0) + m.at * step + geo.x.bandwidth() / 2;
              return (
                <g key={m.label} pointerEvents="none">
                  <line x1={mx} x2={mx} y1={0} y2={geo.ih} stroke={C.text} strokeDasharray="4 4" opacity={0.6} />
                  <text x={mx + 4} y={10 + k * 12} className="caxis" fill={C.text}>{m.label}</text>
                </g>
              );
            })}
            {bars.map((b, i) => (i % every === 0 || bars.length <= 8) && (
              <g key={b.key} transform={`translate(${(geo.x(i) ?? 0) + geo.x.bandwidth() / 2},${geo.ih})`}>
                <text y={16} textAnchor="middle" className="caxis">{b.label}</text>
                {b.sub && <text y={29} textAnchor="middle" className="caxis dim">{b.sub}</text>}
              </g>
            ))}
            {bars.map((b, i) => (
              <rect key={`h${b.key}`} x={(geo.x(i) ?? 0) - (geo.x.step() - geo.x.bandwidth()) / 2} y={0}
                width={geo.x.step()} height={geo.ih} fill="transparent"
                onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(null)} />
            ))}
          </g>
        </svg>
      )}
      {hb && <ChartTip x={hx} y={Math.max(0, M.top + geo.y(hb.value) - 40)} width={w}>{hb.tip}</ChartTip>}
      <span className="sr-only" aria-live="polite">{hb?.tip ?? ""}</span>
    </div>
  );
}

// ---------- FPS por objetos desenhados (faixas de draws) ----------
const BUCKETS: { key: string; label: string; lo: number; hi: number }[] = [
  { key: "a", label: "0-3k", lo: 0, hi: 3000 },
  { key: "b", label: "3-5k", lo: 3000, hi: 5000 },
  { key: "c", label: "5-7k", lo: 5000, hi: 7000 },
  { key: "d", label: "7k+", lo: 7000, hi: Infinity },
];

export function DrawsChart({ samples, animKey }: { samples: Sample[]; animKey: string }) {
  const { t, f } = useI18n();
  const bars = useMemo<Bar[]>(() => BUCKETS.map((b) => {
    const xs = samples.filter((s) => s.draws >= b.lo && s.draws < b.hi);
    const avg = xs.length ? xs.reduce((a, s) => a + s.fps, 0) / xs.length : 0;
    const n = tpl(t.perf.windows, { n: xs.length });
    return { key: b.key, label: b.label, value: avg, sub: n, tip: `${b.label}: ${f.num(avg, 1)} ${t.units.fps} · ${n}` };
  }), [samples, t, f]);
  return <BarChart bars={bars} animKey={animKey} label={t.perf.draws} />;
}

// ---------- distribuicao do FPS ----------
export function FpsHistogram({ samples, animKey }: { samples: Sample[]; animKey: string }) {
  const { t, f } = useI18n();
  const { bars, markers } = useMemo(() => {
    const vals = samples.map((s) => s.fps);
    if (!vals.length) return { bars: [] as Bar[], markers: [] };
    const lo = Math.floor(Math.min(...vals));
    const hi = Math.ceil(Math.max(...vals)) + 1;
    const thresholds = Array.from({ length: hi - lo }, (_, i) => lo + i);
    const bins = bin().domain([lo, hi]).thresholds(thresholds)(vals);
    const bs: Bar[] = bins.map((b, i) => ({
      key: String(i), label: f.num(b.x0 ?? 0, 0), value: b.length,
      tip: tpl(t.perf.histTip, { n: b.length, a: f.num(b.x0 ?? 0, 0), b: f.num(b.x1 ?? 0, 0) }),
    }));
    const sorted = [...vals].sort((a, b) => a - b);
    const p10 = quantile(sorted, 0.1) ?? lo;
    const p50 = quantile(sorted, 0.5) ?? lo;
    const p90 = quantile(sorted, 0.9) ?? lo;
    const pos = (v: number) => v - lo - 0.5;
    return {
      bars: bs,
      markers: [
        { at: pos(p10), label: `p10 ${f.num(p10, 1)}` },
        { at: pos(p50), label: `p50 ${f.num(p50, 1)}` },
        { at: pos(p90), label: `p90 ${f.num(p90, 1)}` },
      ],
    };
  }, [samples, t, f]);
  return <BarChart bars={bars} animKey={animKey} label={t.perf.hist} markers={markers} />;
}
