import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { CircleHelp } from "lucide-react";
import { useI18n } from "../i18n";

/** Icone de ajuda "?" com balao: abre no hover e no foco do teclado; clique ou toque fixa/solta o balao.
 *  E um botao proprio (fora de qualquer outro botao): o clique nao chega na linha em volta.
 *  place: lado do balao (padrao a direita do icone; "left" para icones na borda direita). */
export function Tooltip({ text, label, children, place }: {
  text: string;
  /** Nome acessivel do botao (padrao "Ajuda"). */
  label?: string;
  children?: ReactNode;
  place?: "left" | "below";
}) {
  const { t } = useI18n();
  const id = useId();
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLButtonElement>(null);
  // perto da borda direita da janela o balao vira para a esquerda (janela minima 900 px)
  const [flip, setFlip] = useState(false);
  const fit = () => {
    const b = box.current;
    const tip = b?.querySelector<HTMLElement>(".tip");
    if (!b || !tip || place === "left") return;
    const r = b.getBoundingClientRect();
    setFlip(r.left + 20 + tip.offsetWidth > window.innerWidth - 8 && r.right - 20 - tip.offsetWidth >= 8);
  };

  // aberto: clique fora fecha
  useEffect(() => {
    if (!open) return;
    const away = (e: PointerEvent) => { if (!box.current?.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("pointerdown", away);
    return () => document.removeEventListener("pointerdown", away);
  }, [open]);

  return (
    <button
      type="button" ref={box}
      className={`help${open ? " open" : ""}${place ? ` ${place}` : ""}${flip ? " left" : ""}`}
      aria-label={label ?? t.common.help} aria-describedby={id} aria-expanded={open}
      onMouseEnter={fit} onFocus={fit}
      onClick={(e) => { e.stopPropagation(); e.preventDefault(); fit(); setOpen(!open); }}
      onKeyDown={(e) => {
        // Esc fecha so o balao (nao o modal em volta); Enter/Espaco nao chegam na linha
        if (e.key === "Escape" && open) { e.stopPropagation(); e.preventDefault(); setOpen(false); }
        if (e.key === "Enter" || e.key === " ") e.stopPropagation();
      }}
      onBlur={() => setOpen(false)}
    >
      {children ?? <CircleHelp size={13} aria-hidden />}
      <span className="tip" role="tooltip" id={id}>{text}</span>
    </button>
  );
}
