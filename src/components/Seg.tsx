import type { KeyboardEvent, ReactNode } from "react";

/** Grupo de escolha única. variant "pills" = botões separados (padrão das páginas); "seg" = trilho compacto (barra do topo, gráficos). */
export function Seg<T extends string | number>({ value, options, onChange, label, disabled, variant = "seg", labelledBy }: {
  value: T | null; options: { value: T; label: ReactNode }[]; onChange: (v: T) => void; label: string; disabled?: boolean;
  variant?: "seg" | "pills"; labelledBy?: string;
}) {
  // radiogroup: setas trocam a opcao e levam o foco junto (uma parada de Tab so)
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step || disabled || !options.length) return;
    e.preventDefault();
    const i = Math.max(0, options.findIndex((o) => o.value === value));
    const n = (i + step + options.length) % options.length;
    onChange(options[n].value);
    (e.currentTarget.querySelectorAll<HTMLButtonElement>("button")[n])?.focus();
  };
  const sel = options.some((o) => o.value === value);
  return (
    <div className={variant} role="radiogroup" aria-label={labelledBy ? undefined : label} aria-labelledby={labelledBy} onKeyDown={onKey}>
      {options.map((o, i) => (
        <button
          key={String(o.value)} type="button" role="radio" aria-checked={value === o.value} disabled={disabled}
          tabIndex={value === o.value || (!sel && i === 0) ? 0 : -1}
          className={value === o.value ? "on" : ""} onClick={() => onChange(o.value)}
        >{o.label}</button>
      ))}
    </div>
  );
}
