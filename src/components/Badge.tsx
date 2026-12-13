import type { ReactNode } from "react";
import { Check, Info, TriangleAlert, X } from "lucide-react";

export type BadgeKind = "ok" | "warn" | "bad" | "cyan" | "muted";

export function Badge({ kind, children, icon = true, title }: { kind: BadgeKind; children: ReactNode; icon?: boolean; title?: string }) {
  const ico = !icon ? null
    : kind === "ok" || kind === "cyan" ? <Check size={12} aria-hidden />
    : kind === "bad" ? <X size={12} aria-hidden />
    : kind === "warn" ? <TriangleAlert size={12} aria-hidden />
    : <Info size={12} aria-hidden />;
  return <span className={`badge ${kind}`} title={title}>{ico}{children}</span>;
}
