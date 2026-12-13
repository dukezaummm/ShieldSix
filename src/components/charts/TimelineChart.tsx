// FPS (ou tempo de quadro) ao longo da sessao. Linha reta entre pontos (sem suavizar: pico tem que aparecer).
import { useId, useMemo, useState, type KeyboardEvent, type MouseEvent } from "react";
import { bisector } from "d3-array";
import { scaleLinear } from "d3-scale";
import { area, curveLinear, line } from "d3-shape";
import type { Sample } from "../../api/types";
import { tpl, useI18n } from "../../i18n";
import { C, ChartTip, svgId, useSize } from "./common";

export type TimelineMetric = "fps" | "ms";

export type TimelineProps = {
  samples: Sample[];
  metric: TimelineMetric;
  /** t (s) de cada travada: marcas vermelhas no eixo X. */
  stutterTimes: number[];
  /** media da sessao na metrica escolhida (linha tracejada com chip). */
  average: number | null;
  /** alvo (ex 30 fps / 33,3 ms), linha tracejada com chip. */
  target: number | null;
  /** muda = anima de novo (montagem ou troca de sessao). Amostra ao vivo nao muda a chave. */
  animKey: string;
  /** ao vivo: o eixo X cresce e a ultima amostra ganha um ponto pulsante. */
  live?: boolean;
};

const M = { top: 14, right: 12, bottom: 28, left: 44 };
const byT = bisector<Sample, number>((s) => s.t).center;

export function TimelineChart({ samples, metric, stutterTimes, average, target, animKey, live }: TimelineProps) {
  const { t, f } = useI18n();
  const [wrap, { w, h }] = useSize<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const gid = svgId(useId());
  const val = (s: Sample) => (metric === "fps" ? s.fps : s.ms_frame);
  const unit = metric === "fps" ? t.units.fps : t.units.ms;
  const digits = 1;

  const geo = useMemo(() => {
    const iw = Math.max(0, w - M.left - M.right);
    const ih = Math.max(0, h - M.top - M.bottom);
    const maxT = Math.max(samples.length ? samples[samples.length - 1].t : 0, live ? 60 : 1);
    const maxV = Math.max(1, ...samples.map(val), target ?? 0, average ?? 0);
    const top = niceTop(maxV * 1.08);
    const x = scaleLinear().domain([0, maxT]).range([0, iw]);
    const y = scaleLinear().domain([0, top]).range([ih, 0]);
    const yTicks = [0, 1, 2, 3, 4].map((i) => (top * i) / 4);
    const nx = iw > 560 ? 7 : iw > 360 ? 6 : 5;
    const xTicks = Array.from({ length: nx }, (_, i) => (maxT * i) / (nx - 1));
    const ln = line<Sample>().x((s) => x(s.t)).y((s) => y(val(s))).curve(curveLinear);
    const ar = area<Sample>().x((s) => x(s.t)).y0(ih).y1((s) => y(val(s))).curve(curveLinear);
    return { iw, ih, x, y, yTicks, xTicks, d: ln(samples) ?? "", a: ar(samples) ?? "" };
    // val depende so de metric
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [samples, metric, w, h, target, average, live]);

  const pick = (px: number) => {
    if (!samples.length) return;
    const tt = geo.x.invert(px - M.left);
    setHover(Math.max(0, Math.min(samples.length - 1, byT(samples, tt))));
  };
  const onMove = (e: MouseEvent<SVGRectElement>) => {
    const r = e.currentTarget.ownerSVGElement?.getBoundingClientRect();
    if (r) pick(e.clientX - r.left);
  };
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!samples.length) return;
    if (e.key === "ArrowRight" || e.key === "ArrowLeft") {
      e.preventDefault();
      const d = e.key === "ArrowRight" ? 1 : -1;
      setHover((i) => Math.max(0, Math.min(samples.length - 1, (i ?? (d > 0 ? -1 : samples.length)) + d)));
    } else if (e.key === "Escape") setHover(null);
  };

  const hs = hover !== null ? samples[hover] : null;
  const hx = hs ? M.left + geo.x(hs.t) : 0;
  const hy = hs ? M.top + geo.y(val(hs)) : 0;
  const tipText = hs
    ? `${hs.clock} · ${f.num(val(hs), digits)} ${unit} · ${f.num(hs.draws)} ${t.perf.drawsShort} · ${t.perf.prepShort} ${f.num(hs.prep_ms, 1)} ${t.units.ms}`
      + ((hs.present_longest_ms ?? 0) > 100 ? ` · ${t.perf.longest} ${f.num(hs.present_longest_ms, 0)} ${t.units.ms}` : "")
    : "";
  const last = samples.length ? samples[samples.length - 1] : null;

  const refLine = (v: number, label: string, color: string) => {
    const yy = geo.y(v);
    const text = `${label} ${f.num(v, 1)}`;
    const cw = text.length * 6.2 + 14;
    return (
      <g key={label} transform={`translate(0,${yy})`}>
        <line x1={0} x2={geo.iw} stroke={color} strokeDasharray="4 4" strokeWidth={1} opacity={0.7} />
        <g transform={`translate(${geo.iw - cw},${-9})`}>
          <rect width={cw} height={18} rx={9} fill={C.card} stroke={C.line2} />
          <text x={cw / 2} y={12.5} textAnchor="middle" className="cchip" fill={color}>{text}</text>
        </g>
      </g>
    );
  };

  return (
    <div className="tl" ref={wrap} tabIndex={0} onKeyDown={onKey} onBlur={() => setHover(null)}
      role="img" aria-label={metric === "fps" ? t.perf.timeline : t.perf.timelineFt}>
      {w > 0 && h > 0 && (
        <svg width={w} height={h} className="csvg">
          <defs>
            <linearGradient id={`g${gid}`} x1="0" x2="0" y1="0" y2="1">
              <stop offset="0%" stopColor={C.cyan} stopOpacity={0.28} />
              <stop offset="100%" stopColor={C.cyan} stopOpacity={0} />
            </linearGradient>
          </defs>
          {/* eixo Y: 5 linhas tracejadas e rotulos a direita da calha de 44px */}
          {geo.yTicks.map((v) => (
            <g key={v} transform={`translate(0,${M.top + geo.y(v)})`}>
              <line x1={M.left} x2={M.left + geo.iw} stroke={C.line2} strokeDasharray="3 5" strokeWidth={1} />
              <text x={M.left - 8} y={4} textAnchor="end" className="caxis">{f.num(v, v < 10 && v % 1 ? 1 : 0)}</text>
            </g>
          ))}
          {geo.xTicks.map((v, i) => (
            <text key={i} x={M.left + geo.x(v)} y={h - 8} textAnchor={i === 0 ? "start" : i === geo.xTicks.length - 1 ? "end" : "middle"} className="caxis">
              {f.clock(v)}
            </text>
          ))}
          <g transform={`translate(${M.left},${M.top})`}>
            <g key={animKey} className="cdraw">
              <path d={geo.a} fill={`url(#g${gid})`} className="carea" />
              <path d={geo.d} fill="none" stroke={C.cyan} strokeWidth={2.5} strokeLinecap="round" strokeLinejoin="round" pathLength={1} className="cline" />
            </g>
            {target !== null && refLine(target, t.perf.target, C.muted)}
            {average !== null && refLine(average, t.perf.avg, C.text)}
            {/* travadas: marcas no eixo X */}
            {stutterTimes.map((st, i) => (
              <line key={i} x1={geo.x(st)} x2={geo.x(st)} y1={geo.ih - 1} y2={geo.ih + 6} stroke={C.bad} strokeWidth={2} strokeLinecap="round">
                <title>{t.perf.stutterMark} {f.clock(st)}</title>
              </line>
            ))}
            {live && last && (
              <circle cx={geo.x(last.t)} cy={geo.y(val(last))} r={4} fill={C.cyan} className="clive" />
            )}
          </g>
          {hs && (
            <g pointerEvents="none">
              <line x1={hx} x2={hx} y1={M.top} y2={M.top + geo.ih} stroke={C.text} strokeWidth={1} opacity={0.5} />
              <circle cx={hx} cy={hy} r={7} fill={C.cyan} stroke={C.card} strokeWidth={3} />
            </g>
          )}
          <rect x={M.left} y={M.top} width={geo.iw} height={geo.ih} fill="transparent"
            onMouseMove={onMove} onMouseLeave={() => setHover(null)} />
        </svg>
      )}
      {hs && <ChartTip x={hx} y={Math.max(0, hy - 46)} width={w}>{tipText}</ChartTip>}
      <span className="sr-only" aria-live="polite">{tipText}</span>
      {samples.length === 0 && <div className="cempty">{tpl(t.perf.windows, { n: 0 })}</div>}
    </div>
  );
}

/** Topo "redondo" para o eixo Y dividir bem em 4. */
export function niceTop(v: number): number {
  if (v <= 0) return 1;
  const p = Math.pow(10, Math.floor(Math.log10(v)));
  for (const m of [1, 1.2, 1.6, 2, 2.4, 3, 4, 5, 6, 8, 10]) if (m * p >= v) return m * p;
  return 10 * p;
}
