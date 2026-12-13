// Como uma acao terminou, em uma linha: feito (verde), feito com pendencia (amarelo, codigos 2 e 3
// do duke.ps1, com a linha do kit que diz o que faltou) ou falhou (vermelho, com o motivo traduzido;
// nunca so o codigo de saida: a saida inteira fica na tela Kit).
import type { ActionResult, Outcome } from "../api/types";
import type { Dict } from "../i18n";
import type { ToastKind } from "../state/store";
import { humanizeKit, kitFailLine } from "./kitText";

export const outcomeOf = (r: Pick<ActionResult, "ok" | "outcome">): Outcome => r.outcome ?? (r.ok ? "ok" : "fail");

/** A recusa com codigo (ActionResult.code) no idioma da tela: t.actionCodes[code], {arg} = code_arg. Sem codigo conhecido: null. */
export function codeText(r: Pick<ActionResult, "code" | "code_arg">, t: Dict): string | null {
  const s = r.code ? t.actionCodes[r.code] : undefined;
  return s ? s.replace(/\{arg\}/g, r.code_arg ?? "?") : null;
}

/** Texto do kit ou do backend pronto para a tela (sem caminho, sem chave crua, no idioma da tela). */
export const kitSay = (s: string, t: Dict): string => humanizeKit(s, t.tech.caps as Record<string, string>, t.kitText);

/** Por que a acao falhou, em texto de gente: a explicacao do backend ou a linha do kit que diz o motivo. */
export function failWhy(r: Pick<ActionResult, "note" | "output">, t: Dict): string {
  const line = r.note || kitFailLine(r.output ?? "");
  return line ? kitSay(line, t) : t.kitText.fallback;
}

export function resultToast(r: ActionResult, t: Dict, label?: string, okText?: string): { text: string; kind: ToastKind } {
  const head = label ? `${label}: ` : "";
  const o = outcomeOf(r);
  if (o === "ok") return { text: `${head}${okText ?? t.common.done}`, kind: "ok" };
  const coded = codeText(r, t);
  if (coded) return { text: `${head}${t.common.failed}: ${coded}`, kind: "error" };
  if (o === "warn") return { text: `${head}${t.common.warned}${r.note ? `: ${kitSay(r.note, t)}` : ""}`, kind: "warn" };
  return { text: `${head}${t.common.failed}: ${failWhy(r, t)}`, kind: "error" };
}
