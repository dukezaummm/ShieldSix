import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Check, ChevronDown } from "lucide-react";
import br from "../assets/flags/br.svg";
import us from "../assets/flags/us.svg";
import "../styles/langmenu.css";

type Lang = "pt" | "en";
const LANGS: { id: Lang; label: string; flag: string }[] = [
  { id: "pt", label: "Português", flag: br },
  { id: "en", label: "English", flag: us },
];

/** Seletor de idioma: bandeira (SVG) no botão e lista com bandeira, nome e check. */
export function LangMenu({ value, onChange, label }: { value: Lang; onChange: (l: Lang) => void; label: string }) {
  const [open, setOpen] = useState(false);
  const [hi, setHi] = useState(0);
  const box = useRef<HTMLDivElement>(null);
  const cur = LANGS.find((l) => l.id === value) ?? LANGS[0];

  useEffect(() => {
    if (!open) return;
    setHi(Math.max(0, LANGS.findIndex((l) => l.id === value)));
    const out = (e: MouseEvent) => { if (box.current && !box.current.contains(e.target as Node)) setOpen(false); };
    document.addEventListener("mousedown", out);
    return () => document.removeEventListener("mousedown", out);
  }, [open, value]);

  const pick = (l: Lang) => { if (l !== value) onChange(l); setOpen(false); };
  const key = (e: KeyboardEvent) => {
    if (!open) {
      if (["ArrowDown", "Enter", " "].includes(e.key)) { e.preventDefault(); setOpen(true); }
      return;
    }
    if (e.key === "Escape" || e.key === "Tab") setOpen(false);
    else if (e.key === "ArrowDown") { e.preventDefault(); setHi((h) => (h + 1) % LANGS.length); }
    else if (e.key === "ArrowUp") { e.preventDefault(); setHi((h) => (h - 1 + LANGS.length) % LANGS.length); }
    else if (e.key === "Enter" || e.key === " ") { e.preventDefault(); pick(LANGS[hi].id); }
  };

  return (
    <div className="lm" ref={box}>
      <button
        type="button" className={`lm-btn${open ? " on" : ""}`} aria-haspopup="listbox" aria-expanded={open}
        aria-label={`${label}: ${cur.label}`} title={cur.label} onClick={() => setOpen((o) => !o)} onKeyDown={key}
      >
        <img src={cur.flag} alt="" />
        <ChevronDown size={14} aria-hidden className="lm-chev" />
      </button>
      {open && (
        <ul className="lm-list" role="listbox" aria-label={label}>
          {LANGS.map((l, i) => (
            <li
              key={l.id} role="option" aria-selected={l.id === value}
              className={`lm-item${l.id === value ? " sel" : ""}${i === hi ? " hi" : ""}`}
              onMouseEnter={() => setHi(i)} onMouseDown={(e) => e.preventDefault()} onClick={() => pick(l.id)}
            >
              <img src={l.flag} alt="" />
              <span>{l.label}</span>
              {l.id === value && <Check size={15} aria-hidden className="lm-check" />}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
