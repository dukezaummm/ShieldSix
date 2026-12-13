import type { ReactNode } from "react";
import { Tooltip } from "./Tooltip";

/** Cabeçalho da página: título, linha de apoio e ações à direita (fica fora dos painéis). */
export function PageHead({ title, sub, actions }: { title: string; sub?: ReactNode; actions?: ReactNode }) {
  return (
    <header className="phead">
      <div className="phead-t">
        <h1 className="page">{title}</h1>
        {sub && <p className="sub">{sub}</p>}
      </div>
      {actions && <div className="phead-act">{actions}</div>}
    </header>
  );
}

/** Rótulo de seção: maiúsculas espaçadas à esquerda, dica e ações opcionais à direita. */
export function Label({ children, hint, actions, id }: { children: ReactNode; hint?: ReactNode; actions?: ReactNode; id?: string }) {
  return (
    <div className="lbl">
      <h2 id={id}>{children}</h2>
      {hint && <span className="lbl-hint">{hint}</span>}
      {actions && <div className="lbl-act">{actions}</div>}
    </div>
  );
}

/** Painel grande com borda fina. O rótulo é opcional. */
export function Pane({ label, hint, actions, children, className, labelId }: {
  label?: ReactNode; hint?: ReactNode; actions?: ReactNode; children: ReactNode; className?: string; labelId?: string;
}) {
  return (
    <section className={`pane${className ? ` ${className}` : ""}`} aria-labelledby={label ? labelId : undefined}>
      {(label || hint || actions) && <Label hint={hint} actions={actions} id={labelId}>{label}</Label>}
      {children}
    </section>
  );
}

/** Linha de formulário: rótulo na coluna fixa da esquerda, controle à direita. */
export function FRow({ label, children, help, id }: { label: ReactNode; children: ReactNode; help?: string; id?: string }) {
  return (
    <div className="frow">
      <span className="frow-l" id={id}>{label}{help && <Tooltip text={help} />}</span>
      <div className="frow-c">{children}</div>
    </div>
  );
}

/** Linha de opção: título e descrição à esquerda, controle (ex.: Switch) à direita. */
export function Row({ title, desc, children }: { title: ReactNode; desc?: ReactNode; children?: ReactNode }) {
  return (
    <div className="trow">
      <div className="trow-t">
        <b>{title}</b>
        {desc && <span>{desc}</span>}
      </div>
      {children && <div className="trow-c">{children}</div>}
    </div>
  );
}

/**
 * Linha compacta de ajuste (cartoes de Tecnologias): titulo + "?" + descricao numa linha so,
 * controle embaixo (ou a direita com inline) e linhas de estado curtas. Texto que nao cabe
 * termina em "..." e fica inteiro no title.
 */
export function SetRow({ title, help, helpLabel, desc, inline, children, id }: {
  title: ReactNode; help?: string; helpLabel?: string; desc?: string; inline?: boolean; children?: ReactNode; id?: string;
}) {
  return (
    <div className={`tset${inline ? " inline" : ""}`}>
      <div className="tset-h">
        <b id={id}>{title}</b>
        {help && <Tooltip text={help} label={helpLabel} />}
        {desc && <span className="tset-d" title={desc}>{desc}</span>}
      </div>
      {children}
    </div>
  );
}

/** Campo de caminho: valor em linha com a ação "Escolher" e a linha de estado embaixo. */
export function PathField({ value, placeholder, action, onAction, busy, status, tone, label }: {
  value: string | null; placeholder: string; action: string; onAction: () => void; busy?: boolean;
  status?: ReactNode; tone?: "ok" | "bad"; label: string;
}) {
  return (
    <div className="pathbox">
      <div className="pathfield">
        <span className={`pathfield-v${value ? "" : " empty"}`} title={value ?? undefined} aria-label={label}>{value ?? placeholder}</span>
        <button type="button" className="pathfield-btn" disabled={busy} onClick={onAction}>{action}</button>
      </div>
      {status && <div className={`fstatus${tone ? ` ${tone}` : ""}`}><i aria-hidden />{status}</div>}
    </div>
  );
}
