// Blocos do bento: numero grande com count-up, barras pequenas, meia-lua, medidor de VRAM.
import { useMemo, type ReactNode } from "react";
import { scaleLinear } from "d3-scale";
import { useI18n } from "../../i18n";
import { C, Pill, useCountUp, useReducedMotion, useSize } from "./common";

/** Numero grande mono tabular com count-up (1300 ms, easeOutQuart) so na montagem e na troca de sessao. */
export function BigNumber({ value, digits = 1, unit, animKey, size = 38 }: {
  value: number; digits?: number; unit?: string; animKey: string; size?: number;
}) {
  const { f } = useI18n();
  const shown = useCountUp(value, animKey);
  return (
    <div className="bignum" style={{ fontSize: size }}>
      <span>{f.num(shown, digits)}</span>
      {unit && <small>{unit}</small>}
    </div>
  );
}

/** Barras pequenas (uma por amostra ou por minuto). Crescem na montagem, nunca por amostra ao vivo. */
export function MiniBars({ values, color = C.cyan, height = 56, animKey, label, highlightAbove }: {
  values: number[]; color?: string; height?: number; animKey: string; label: string; highlightAbove?: number;
}) {
  const [ref, { w }] = useSize<HTMLDivElement>();
  const reduce = useReducedMotion();
  const max = Math.max(1, ...values);
  const n = values.length;
  const gap = n > 60 ? 1 : 2;
  const bw = n > 0 ? Math.max(1, (w - gap * (n - 1)) / n) : 0;
  const y = scaleLinear().domain([0, max]).range([0, height - 2]);
  return (
    <div ref={ref} className="minibars" style={{ height }} role="img" aria-label={label}>
      {w > 0 && (
        <svg width={w} height={height}>
          <g key={animKey} className={reduce ? "" : "cgrow"}>
            {values.map((v, i) => {
              const bh = Math.max(1.5, y(v));
              const hi = highlightAbove !== undefined && v > highlightAbove;
              return (
                <rect key={i} x={i * (bw + gap)} y={height - bh} width={bw} height={bh} rx={Math.min(2, bw / 2)}
                  fill={hi ? C.bad : color} opacity={0.35 + 0.65 * (v / max)} />
              );
            })}
          </g>
        </svg>
      )}
    </div>
  );
}

/** Meia-lua: arco "M 13 78 A 62 62 0 0 1 137 78", traco 10, dasharray = pi * R. */
export function HalfGauge({ value, max, label, display, animKey }: {
  value: number; max: number; label: string; display: string; animKey: string;
}) {
  const R = 62;
  const len = Math.PI * R;
  const frac = Math.max(0, Math.min(1, value / max));
  const reduce = useReducedMotion();
  return (
    <div className="gauge" role="img" aria-label={`${label}: ${display}`}>
      <svg viewBox="0 0 150 90" width="100%" height="100%">
        <path d="M 13 78 A 62 62 0 0 1 137 78" fill="none" stroke={C.line2} strokeWidth={10} strokeLinecap="round" />
        <path
          key={animKey}
          d="M 13 78 A 62 62 0 0 1 137 78" fill="none" stroke={C.cyan} strokeWidth={10} strokeLinecap="round"
          strokeDasharray={len} strokeDashoffset={len * (1 - frac)}
          className={reduce ? "" : "cgauge"} style={{ ["--gauge-from" as string]: String(len) }}
        />
        <text x={75} y={70} textAnchor="middle" className="gauge-num">{display}</text>
      </svg>
    </div>
  );
}

/** Medidor horizontal simples (VRAM usada de total). */
export function Meter({ frac, color = C.cyan, label }: { frac: number; color?: string; label: string }) {
  const p = Math.max(0, Math.min(1, frac));
  return (
    <div className="meter" role="meter" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(p * 100)}>
      <div style={{ width: `${p * 100}%`, background: color }} />
    </div>
  );
}

/** Tile com valor grande e etiqueta "aprox." quando pedido (1% low e 0,1% low SEMPRE levam). */
export function StatTile({ title, value, digits = 1, unit, approx, hint, animKey, children }: {
  title: string; value: number | null; digits?: number; unit?: string; approx?: boolean; hint?: string;
  animKey: string; children?: ReactNode;
}) {
  const { t } = useI18n();
  return (
    <section className="ccard">
      <header className="ccard-head">
        <h3>{title}</h3>
        {approx && <div className="ccard-pills"><Pill tone="warn">{t.common.approx}</Pill></div>}
      </header>
      {value === null ? <div className="bignum dim">-</div> : <BigNumber value={value} digits={digits} unit={unit} animKey={animKey} size={34} />}
      {hint && <div className="chint">{hint}</div>}
      {children}
    </section>
  );
}

/** Travadas por minuto, para as barrinhas do tile de travadas. */
export function stuttersPerMinute(times: number[], durationS: number): number[] {
  const mins = Math.max(1, Math.ceil(durationS / 60));
  const out = new Array<number>(mins).fill(0);
  for (const t of times) out[Math.min(mins - 1, Math.floor(t / 60))] += 1;
  return out;
}

export function useStutterBins(times: number[], durationS: number) {
  return useMemo(() => stuttersPerMinute(times, durationS), [times, durationS]);
}
