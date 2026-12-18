import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Check, ChevronDown } from "lucide-react";

export type DropItem = { id: string; label: string; meta?: string; badge?: ReactNode; /** item visivel e sem clique (ex.: nao roda nesta placa) */ dis?: boolean };

/** Lista suspensa no visual do launcher (o <select> nativo do Windows abre branco). Teclado: setas, Home, End, Enter, Esc. */
export function Dropdown({ items, value, onChange, label }: { items: DropItem[]; value: string | null; onChange: (id: string) => void; label: string }) {
  const [open, setOpen] = useState(false);
  const [hi, setHi] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const uid = useId();
  const cur = items.find((i) => i.id === value) ?? null;

  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => { if (!box.current?.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", away);
    return () => document.removeEventListener("mousedown", away);
  }, [open]);

  useEffect(() => {
    if (open) list.current?.querySelector<HTMLElement>(`[data-i="${hi}"]`)?.scrollIntoView({ block: "nearest" });
  }, [open, hi]);

  const show = () => { setHi(Math.max(0, items.findIndex((i) => i.id === value))); setOpen(true); };
  const pick = (id: string) => { if (items.find((i) => i.id === id)?.dis) return; onChange(id); setOpen(false); btn.current?.focus(); };

  const onKey = (e: KeyboardEvent) => {
    if (!open) {
      if (["ArrowDown", "ArrowUp", "Enter", " "].includes(e.key)) { e.preventDefault(); show(); }
      return;
    }
    const last = items.length - 1;
    if (e.key === "ArrowDown") { e.preventDefault(); setHi((h) => Math.min(last, h + 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setHi((h) => Math.max(0, h - 1)); }
    else if (e.key === "Home") { e.preventDefault(); setHi(0); }
    else if (e.key === "End") { e.preventDefault(); setHi(last); }
    else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); if (items[hi]) pick(items[hi].id); }
    else if (e.key === "Escape" || e.key === "Tab") setOpen(false);
  };

  return (
    <div className={`dd${open ? " open" : ""}`} ref={box}>
      <button
        ref={btn} type="button" className="dd-btn" aria-haspopup="listbox" aria-expanded={open} aria-label={label}
        aria-controls={`${uid}-list`} aria-activedescendant={open ? `${uid}-${hi}` : undefined}
        onClick={() => (open ? setOpen(false) : show())} onKeyDown={onKey}
      >
        <span className="dd-cur">
          {cur?.badge}
          <span className="dd-label">{cur?.label ?? label}</span>
          {cur?.meta && <span className="dd-meta">{cur.meta}</span>}
        </span>
        <ChevronDown size={15} aria-hidden className="dd-chev" />
      </button>
      {open && (
        <ul className="dd-list" role="listbox" id={`${uid}-list`} aria-label={label} ref={list}>
          {items.map((it, i) => (
            <li
              key={it.id} id={`${uid}-${i}`} data-i={i} role="option" aria-selected={it.id === value} aria-disabled={it.dis || undefined}
              className={`dd-item${i === hi ? " hi" : ""}${it.id === value ? " on" : ""}${it.dis ? " dis" : ""}`}
              onMouseEnter={() => setHi(i)} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(it.id)}
            >
              <span className="dd-check" aria-hidden>{it.id === value && <Check size={14} />}</span>
              <span className="dd-text">
                <span className="dd-label">{it.badge}{it.label}</span>
                {it.meta && <span className="dd-meta">{it.meta}</span>}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
