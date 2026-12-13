// Base dos graficos: cores (tokens do launcher), tamanho por ResizeObserver, movimento reduzido, count-up.
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode, type RefObject } from "react";

/** Cores em hex: atributos SVG nao aceitam var() em todo motor. Espelham os tokens do App.css. */
export const C = {
  cyan: "#00D3F3",
  text: "#ededeb",
  muted: "#a9a9a5",
  faint: "#8e8e8a",
  neutral: "#6c6c68",
  warn: "#f5bf42",
  bad: "#f87171",
  ok: "#21C55D",
  line: "rgba(255,255,255,.085)",
  line2: "rgba(255,255,255,.16)",
  card: "#1a1a1a",
};
/** Series da comparacao A/B/C. */
export const SERIES = [C.cyan, C.text, C.warn];

export const easeOutQuart = (x: number) => 1 - Math.pow(1 - x, 4);

export function useReducedMotion(): boolean {
  const [reduce, setReduce] = useState(() =>
    typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches);
  useEffect(() => {
    const mq = window.matchMedia("(prefers-reduced-motion: reduce)");
    const fn = () => setReduce(mq.matches);
    mq.addEventListener("change", fn);
    return () => mq.removeEventListener("change", fn);
  }, []);
  return reduce;
}

/** Tamanho do elemento (largura e altura) acompanhando o redimensionamento. */
export function useSize<T extends HTMLElement>(): [RefObject<T | null>, { w: number; h: number }] {
  const ref = useRef<T>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => {
      const r = e.contentRect;
      setSize((s) => (Math.abs(s.w - r.width) < 0.5 && Math.abs(s.h - r.height) < 0.5 ? s : { w: r.width, h: r.height }));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, size];
}

/**
 * Conta de 0 ate o valor em 1300 ms (easeOutQuart) quando animKey muda (montagem ou troca de sessao).
 * Se so o valor muda (amostra ao vivo), pula direto: nada de re-animar por amostra.
 */
export function useCountUp(value: number, animKey: string, ms = 1300): number {
  const reduce = useReducedMotion();
  const [shown, setShown] = useState(reduce ? value : 0);
  const lastKey = useRef<string | null>(null);
  const raf = useRef(0);
  useEffect(() => {
    if (reduce || lastKey.current === animKey) {
      cancelAnimationFrame(raf.current);
      setShown(value);
      lastKey.current = animKey;
      return;
    }
    lastKey.current = animKey;
    const t0 = performance.now();
    const step = (now: number) => {
      const p = Math.min(1, (now - t0) / ms);
      setShown(value * easeOutQuart(p));
      if (p < 1) raf.current = requestAnimationFrame(step);
    };
    raf.current = requestAnimationFrame(step);
    return () => cancelAnimationFrame(raf.current);
  }, [value, animKey, ms, reduce]);
  return shown;
}

/** id seguro para usar em url(#...) do SVG. */
export function svgId(raw: string) {
  return raw.replace(/[^a-zA-Z0-9_-]/g, "");
}

/** Cartao do bento: cabeca 13px/500 com titulo a esquerda e pilulas a direita. */
export function ChartCard({ title, pills, className, children, labelledBy }: {
  title: string; pills?: ReactNode; className?: string; children: ReactNode; labelledBy?: string;
}) {
  return (
    <section className={`ccard${className ? ` ${className}` : ""}`} aria-labelledby={labelledBy}>
      <header className="ccard-head">
        <h3 id={labelledBy}>{title}</h3>
        {pills && <div className="ccard-pills">{pills}</div>}
      </header>
      {children}
    </section>
  );
}

export function Pill({ children, tone = "muted" }: { children: ReactNode; tone?: "muted" | "cyan" | "warn" | "bad" | "live" }) {
  return <span className={`cpill ${tone}`}>{tone === "live" && <span className="live-dot" aria-hidden />}{children}</span>;
}

/** Tooltip invertido (fundo --pill, texto --on-pill) preso nas bordas do grafico. */
export function ChartTip({ x, y, width, children }: { x: number; y: number; width: number; children: ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [tw, setTw] = useState(0);
  useLayoutEffect(() => {
    if (ref.current) setTw(ref.current.offsetWidth);
  });
  const left = Math.max(0, Math.min(width - tw, x - tw / 2));
  return (
    <div className="ctip" ref={ref} style={{ left, top: y }} aria-hidden="true">{children}</div>
  );
}
