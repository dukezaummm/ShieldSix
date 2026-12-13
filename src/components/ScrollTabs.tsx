import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { ChevronLeft, ChevronRight } from "lucide-react";
import "../styles/scrolltabs.css";

export type ScrollTab = { key: string; content: ReactNode; className?: string; title?: string };

/** Trilho de abas numa linha so: rola na horizontal (roda, trackpad, arrastar), sem barra visivel, com
 *  setas redondas nas pontas quando ha mais abas daquele lado (degrade por baixo). A aba ativa entra na
 *  vista sozinha; setas do teclado trocam de aba (uma parada de Tab so), Home/End nas pontas. */
export function ScrollTabs({ tabs, active, onPick, label, className, prevLabel, nextLabel }: {
  tabs: ScrollTab[]; active: number; onPick: (i: number) => void; label: string; className?: string;
  prevLabel: string; nextLabel: string;
}) {
  const track = useRef<HTMLDivElement>(null);
  const [edge, setEdge] = useState({ l: false, r: false });
  const drag = useRef<{ x: number; left: number; moved: boolean; id: number } | null>(null);
  const swallow = useRef(false);

  const measure = useCallback(() => {
    const t = track.current;
    if (!t) return;
    const l = t.scrollLeft > 2;
    const r = t.scrollLeft + t.clientWidth < t.scrollWidth - 2;
    setEdge((e) => (e.l === l && e.r === r ? e : { l, r }));
  }, []);

  useLayoutEffect(() => {
    measure();
    const t = track.current;
    if (!t) return;
    const ro = new ResizeObserver(measure);
    ro.observe(t);
    for (const c of Array.from(t.children)) ro.observe(c);
    return () => ro.disconnect();
  }, [measure, tabs.length]);

  // roda vertical vira rolagem horizontal (so quando ha o que rolar, senao a pagina rola)
  useEffect(() => {
    const t = track.current;
    if (!t) return;
    const onWheel = (e: WheelEvent) => {
      if (t.scrollWidth <= t.clientWidth) return;
      const d = Math.abs(e.deltaX) > Math.abs(e.deltaY) ? e.deltaX : e.deltaY;
      const max = t.scrollWidth - t.clientWidth;
      if ((d < 0 && t.scrollLeft <= 0) || (d > 0 && t.scrollLeft >= max)) return;
      e.preventDefault();
      t.scrollLeft += d;
    };
    t.addEventListener("wheel", onWheel, { passive: false });
    return () => t.removeEventListener("wheel", onWheel);
  }, []);

  // a aba ativa sempre visivel (com folga para a seta da ponta)
  useEffect(() => {
    const t = track.current;
    const b = active >= 0 ? t?.querySelectorAll<HTMLElement>("[role=tab]")[active] : null;
    if (!t || !b) return;
    const pad = 64;
    if (b.offsetLeft - pad < t.scrollLeft) t.scrollTo({ left: Math.max(0, b.offsetLeft - pad), behavior: "smooth" });
    else if (b.offsetLeft + b.offsetWidth + pad > t.scrollLeft + t.clientWidth) t.scrollTo({ left: b.offsetLeft + b.offsetWidth + pad - t.clientWidth, behavior: "smooth" });
  }, [active]);

  /** Rola ~uma largura e para na borda de uma aba (a aba cortada na ponta fica inteira). */
  const page = (dir: 1 | -1) => {
    const t = track.current;
    if (!t) return;
    const items = Array.from(t.querySelectorAll<HTMLElement>("[role=tab]"));
    const pad = 64;
    const max = t.scrollWidth - t.clientWidth;
    let to: number;
    if (dir > 0) {
      const target = t.scrollLeft + t.clientWidth * 0.85;
      const hit = items.find((b) => b.offsetLeft + b.offsetWidth > target) ?? items[items.length - 1];
      to = Math.min(max, hit.offsetLeft - pad);
      if (to <= t.scrollLeft + 4) to = Math.min(max, t.scrollLeft + t.clientWidth * 0.85);
    } else {
      const target = t.scrollLeft - t.clientWidth * 0.85;
      const hit = items.find((b) => b.offsetLeft + b.offsetWidth > target) ?? items[0];
      to = Math.max(0, hit.offsetLeft - pad);
      if (to >= t.scrollLeft - 4) to = Math.max(0, t.scrollLeft - t.clientWidth * 0.85);
    }
    t.scrollTo({ left: to, behavior: "smooth" });
  };

  // arrastar com o mouse (toque e caneta ja rolam sozinhos)
  const onDown = (e: PointerEvent<HTMLDivElement>) => {
    const t = track.current;
    if (!t || e.pointerType !== "mouse" || e.button !== 0 || t.scrollWidth <= t.clientWidth) return;
    drag.current = { x: e.clientX, left: t.scrollLeft, moved: false, id: e.pointerId };
  };
  const onMove = (e: PointerEvent<HTMLDivElement>) => {
    const d = drag.current;
    const t = track.current;
    if (!d || !t) return;
    const dx = e.clientX - d.x;
    if (!d.moved && Math.abs(dx) < 5) return;
    if (!d.moved) { d.moved = true; t.setPointerCapture(d.id); t.classList.add("drag"); }
    t.scrollLeft = d.left - dx;
  };
  const onUp = () => {
    const d = drag.current;
    drag.current = null;
    const t = track.current;
    if (d?.moved && t) {
      swallow.current = true; // o clique que vem depois de arrastar nao troca de aba
      t.classList.remove("drag");
      if (t.hasPointerCapture(d.id)) t.releasePointerCapture(d.id);
    }
  };

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" ? 1 : e.key === "ArrowLeft" ? -1 : 0;
    let n = -1;
    const from = active >= 0 ? active : 0;
    if (step) n = (from + step + tabs.length) % tabs.length;
    else if (e.key === "Home") n = 0;
    else if (e.key === "End") n = tabs.length - 1;
    if (n < 0) return;
    e.preventDefault();
    onPick(n);
    track.current?.querySelectorAll<HTMLButtonElement>("[role=tab]")[n]?.focus();
  };

  return (
    <div className={`stabs${edge.l ? " has-l" : ""}${edge.r ? " has-r" : ""}${className ? ` ${className}` : ""}`}>
      <div
        className="stabs-track" role="tablist" aria-label={label} ref={track} onKeyDown={onKey} onScroll={measure}
        onPointerDown={onDown} onPointerMove={onMove} onPointerUp={onUp} onPointerCancel={onUp}
        onClickCapture={(e) => { if (swallow.current) { swallow.current = false; e.stopPropagation(); e.preventDefault(); } }}
      >
        {tabs.map((t, i) => (
          <button
            key={t.key} type="button" role="tab" aria-selected={i === active} tabIndex={i === (active >= 0 ? active : 0) ? 0 : -1}
            className={`${i === active ? "on" : ""}${t.className ? ` ${t.className}` : ""}`} title={t.title} onClick={() => onPick(i)}
          >
            {t.content}
          </button>
        ))}
      </div>
      <button type="button" className="stabs-arrow l" aria-label={prevLabel} title={prevLabel} tabIndex={-1} hidden={!edge.l} onClick={() => page(-1)}>
        <ChevronLeft size={15} aria-hidden />
      </button>
      <button type="button" className="stabs-arrow r" aria-label={nextLabel} title={nextLabel} tabIndex={-1} hidden={!edge.r} onClick={() => page(1)}>
        <ChevronRight size={15} aria-hidden />
      </button>
    </div>
  );
}
