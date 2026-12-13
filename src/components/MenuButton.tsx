import { useEffect, useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { ChevronDown } from "lucide-react";

export type MenuItem = { id: string; label: string; meta?: string };

/**
 * Botao de acao (visual .btn.sub) que abre um menu de opcoes (role menu/menuitem), no visual do Dropdown.
 * Teclado: Enter/Espaco/seta abrem e focam um item; setas, Home, End navegam; Enter/Espaco escolhem; Esc fecha e volta
 * ao botao; Tab fecha. Clique fora fecha.
 */
export function MenuButton({ label, icon, items, onPick, disabled }: {
  label: ReactNode; icon?: ReactNode; items: MenuItem[]; onPick: (id: string) => void; disabled?: boolean;
}) {
  const [open, setOpen] = useState(false);
  const [hi, setHi] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const btn = useRef<HTMLButtonElement>(null);
  const menu = useRef<HTMLUListElement>(null);
  const uid = useId();

  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => { if (!box.current?.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", away);
    return () => document.removeEventListener("mousedown", away);
  }, [open]);

  // foco real no item destacado (padrao de menu do WAI-ARIA)
  useEffect(() => {
    if (open) menu.current?.querySelector<HTMLElement>(`[data-i="${hi}"]`)?.focus();
  }, [open, hi]);

  useEffect(() => { if (disabled) setOpen(false); }, [disabled]);

  const show = (at: number) => { setHi(at); setOpen(true); };
  const close = (refocus: boolean) => { setOpen(false); if (refocus) btn.current?.focus(); };
  const pick = (id: string) => { close(true); onPick(id); };
  const last = items.length - 1;

  const onBtnKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown" || e.key === "Enter" || e.key === " ") { e.preventDefault(); show(0); }
    else if (e.key === "ArrowUp") { e.preventDefault(); show(last); }
  };

  const onMenuKey = (e: KeyboardEvent) => {
    if (e.key === "ArrowDown") { e.preventDefault(); setHi((h) => (h >= last ? 0 : h + 1)); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setHi((h) => (h <= 0 ? last : h - 1)); }
    else if (e.key === "Home") { e.preventDefault(); setHi(0); }
    else if (e.key === "End") { e.preventDefault(); setHi(last); }
    else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); if (items[hi]) pick(items[hi].id); }
    else if (e.key === "Escape") { e.preventDefault(); close(true); }
    else if (e.key === "Tab") close(false);
  };

  return (
    <div className={`mb${open ? " open" : ""}`} ref={box}>
      <button
        ref={btn} type="button" className="btn sub" disabled={disabled}
        aria-haspopup="menu" aria-expanded={open} aria-controls={open ? `${uid}-menu` : undefined}
        onClick={() => (open ? close(false) : show(0))} onKeyDown={onBtnKey}
      >
        {icon}{label}
        <ChevronDown size={14} aria-hidden className="dd-chev" />
      </button>
      {open && (
        <ul className="dd-list mb-list" role="menu" id={`${uid}-menu`} ref={menu} onKeyDown={onMenuKey}>
          {items.map((it, i) => (
            <li
              key={it.id} data-i={i} role="menuitem" tabIndex={-1}
              className={`dd-item${i === hi ? " hi" : ""}`}
              onMouseEnter={() => setHi(i)} onClick={() => pick(it.id)}
            >
              <span className="dd-text">
                <span className="dd-label">{it.label}</span>
                {it.meta && <span className="dd-meta">{it.meta}</span>}
              </span>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
