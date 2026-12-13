// Lista em card do app (assistente e Atualizacoes): nome, texto secundario, selo de estado a direita e,
// opcional, barra de progresso. O visual vem de styles/onboarding.css (.onb-list, .onb-row).
import type { ReactNode } from "react";
import { CircleHelp } from "lucide-react";
import { Badge, type BadgeKind } from "./Badge";
import { Tooltip } from "./Tooltip";
import "../styles/onboarding.css";

/** "?" pequeno com balao (hover e foco do teclado). */
export function Help({ text }: { text: string }) {
  return <span className="onb-q"><Tooltip text={text}><CircleHelp size={14} aria-hidden /></Tooltip></span>;
}

/** Linha de uma lista em card: nome, texto secundario, selo de estado e, opcional, barra de progresso. */
export function ListRow({ name, sub, badge, kind, help, pct, children }: {
  name: string; sub?: ReactNode; badge: string; kind: BadgeKind; help?: string; pct?: number | null; children?: ReactNode;
}) {
  return (
    <div className="onb-row">
      <div className="onb-row-t">
        <b>{name}{help && <Help text={help} />}</b>
        {sub && <span className="onb-row-d">{sub}</span>}
        {pct !== undefined && (
          <div className={`onb-bar-p${pct === null ? " is-indet" : ""}`} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct ?? undefined}>
            <i style={pct === null ? undefined : { width: `${pct}%` }} />
          </div>
        )}
      </div>
      {children}
      <Badge kind={kind}>{badge}</Badge>
    </div>
  );
}
