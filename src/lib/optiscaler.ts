// OptiScaler: o do kit (perfil 9, bin\dxgi.dll por hash) e algum instalado por fora, lidos do status do kit.
import type { KitOpti, KitOptiForeign, KitStatus, Profile } from "../api/types";
import { tpl, type Dict } from "../i18n";

export type OptiNote = { kind: "active" | "foreign" | "unknown" | "kept" | "stray" | "inert"; text: string; tone: "ok" | "warn" | "info" };

const ver = (f: KitOptiForeign, t: Dict["tech"]["opti"]) => (f.version ? `v${f.version.replace(/^v/i, "")}` : t.noVersion);

/** Os avisos do OptiScaler para o Inicio e Tecnologias, do mais importante ao menos. */
export function optiNotes(k: KitStatus | null, active: Profile | null, t: Dict["tech"]["opti"]): OptiNote[] {
  const o: KitOpti | null | undefined = k?.optiscaler;
  if (!o) return [];
  const out: OptiNote[] = [];
  // um OptiScaler por fora em bin\ roda em todos os perfis: o aviso vem primeiro
  for (const f of o.foreign.filter((x) => x.active && x.kind !== "log")) {
    out.push({ kind: "foreign", tone: "warn", text: tpl(t.foreign, { v: ver(f, t), name: f.name }) });
  }
  if (o.dxgi === "unknown") out.push({ kind: "unknown", tone: "warn", text: t.unknownDxgi });
  const ours = o.active && o.dxgi === "ours";
  const nine = !!active && active.requires.includes("optiscaler");
  if (ours && nine) out.push({ kind: "active", tone: "ok", text: t.active });
  else if (ours) out.push({ kind: "stray", tone: "warn", text: t.stray });
  if (o.foreign_backup.length > 0) out.push({ kind: "kept", tone: "info", text: tpl(t.kept, { n: o.foreign_backup.length }) });
  for (const f of o.foreign.filter((x) => !x.active && (x.kind === "dll" || x.kind === "asi"))) {
    out.push({ kind: "inert", tone: "info", text: tpl(t.foreignInert, { v: ver(f, t), name: f.path }) });
  }
  return out;
}

/** O OptiScaler de fora que o perfil 9 tiraria do caminho (em bin\, com nome que o larp.exe carrega, ou o ini). */
export function foreignInBin(k: KitStatus | null): KitOptiForeign[] {
  return (k?.optiscaler?.foreign ?? []).filter((f) => f.active);
}

/** Tamanho legivel (MB com uma casa, KB abaixo de 1 MB). num = f.num do idioma (virgula no pt). */
export function sizeText(bytes: number, num: (v: number, digits?: number) => string): string {
  return bytes >= 1024 * 1024 ? `${num(bytes / (1024 * 1024), 1)} MB` : `${num(Math.max(1, Math.round(bytes / 1024)), 0)} KB`;
}
