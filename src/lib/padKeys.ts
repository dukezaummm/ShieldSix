// Atalhos de controle dos mods no tipo do controle do jogador. Os manifestos escrevem no padrao Xbox
// ("RB + X"); com um PlayStation ligado, cada botao vira o do PlayStation (R1, Quadrado, ...).
import type { Pad } from "../api/types";

/** Tipo de controle para os atalhos: null = nenhum ligado (a tela mostra so o teclado). */
export type PadKind = "playstation" | "xbox" | null;

/** Botoes de face do PlayStation: a tela desenha o simbolo (icone lucide) e le o nome. */
export type PsFace = "cross" | "circle" | "square" | "triangle";

/** Xbox -> PlayStation (ombros, gatilhos, analogicos e os dois botoes do meio). */
const PS_NAMES: Record<string, string> = {
  rb: "R1", lb: "L1", rt: "R2", lt: "L2", rs: "R3", ls: "L3", r3: "R3", l3: "L3",
  view: "Share", back: "Share", select: "Share", menu: "Options", start: "Options",
};
const PS_FACE: Record<string, PsFace> = { a: "cross", b: "circle", x: "square", y: "triangle" };

/** Uma tecla do atalho no PlayStation: o nome ou o botao de face. Outras (direcional, setas) ficam iguais. */
export function psKey(k: string): { text: string; face?: PsFace } {
  const low = k.trim().toLowerCase();
  if (PS_FACE[low]) return { text: k.trim(), face: PS_FACE[low] };
  return { text: PS_NAMES[low] ?? k.trim() };
}

/** O tipo pelos controles ligados: PlayStation vence (e o que muda os nomes); Xbox ou generico = Xbox. */
export function padKindOf(pads: Pad[] | null | undefined): PadKind {
  if (!pads?.length) return null;
  return pads.some((p) => p.kind === "playstation") ? "playstation" : "xbox";
}
