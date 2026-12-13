// Por que um perfil esta bloqueado, em texto da tela (Tecnologias e a linha Intel XeSS 2x).
import type { KitStatus, Profile } from "../api/types";
import { tpl, type Dict } from "../i18n";
import { humanizeKit } from "./kitText";
import { blockOf } from "./tech";

/** Capacidades do kit que dizem qual placa o perfil pede. */
export const GPU_CAPS = ["nvidia", "nvidia_rtx", "rtx40plus", "amd", "intel_arc", "igpu"];
/** Capacidades que sao pecas do kit ou do Windows (o kit explica o que falta). MFG Unlocker e Streamline
 *  sao pacotes do ShieldSix (kind "runtime" em blockOf, com o botao Baixar). */
const PART_CAPS = ["optiscaler", "hags"];

/** text: o motivo em linguagem de jogador; pkgs: pacotes que o botao Baixar instala (vazio: nenhum botao). */
export type BlockText = { text: string; native: boolean; pkgs: string[] };

export function blockText(p: Profile, k: KitStatus | null, t: Dict["tech"], kt: Dict["kitText"]): BlockText {
  const b = blockOf(p, k);
  const caps = t.caps as Record<string, string>;
  // o motivo do kit vem em ingles com chaves cruas (xemfg_unlocker): passa pelo mapa do idioma
  const reason = p.blocked_reason ? humanizeKit(p.blocked_reason, caps, kt) : "";
  // bloqueado pela placa: a placa pedida em linguagem de jogador ("Precisa de placa RTX 40 ou mais nova"),
  // nunca a chave crua nem o texto do kit (que vem em portugues e com o nome da placa)
  const gpuMissing = p.requires.filter((r) => GPU_CAPS.includes(r) && !k?.capabilities?.[r]);
  if (gpuMissing.length) return { text: gpuNeed(gpuMissing[0], t), native: false, pkgs: [] };
  // sem DP4a o XeSS da Intel nao roda (GTX 9xx e mais velhas)
  if (p.requires.includes("dp4a") && k?.capabilities && k.capabilities.dp4a === false) return { text: gpuNeed("dp4a", t), native: false, pkgs: [] };
  if (b.kind === "arc") return { text: t.needArc, native: false, pkgs: [] };
  if (b.kind === "native") return { text: t.needNative, native: true, pkgs: [] };
  // arquivos do fabricante que o ShieldSix baixa (XeSS da Intel, MFG Unlocker, NVIDIA Streamline): o botao Baixar resolve
  if (b.kind === "runtime") return { text: tpl(t.needPkg, { list: b.pkgs.map((x) => (t.pkgNames as Record<string, string>)[x] ?? x).join(", ") }), native: false, pkgs: b.pkgs };
  // pecas do kit (OptiScaler) ou do Windows (HAGS): o motivo do kit diz o que falta
  if (b.missing.some((r) => PART_CAPS.includes(r)) && reason) return { text: reason, native: false, pkgs: b.pkgs };
  if (b.kind === "missing") return { text: tpl(t.needMissing, { list: b.missing.map((r) => caps[r] ?? r).join(", ") }), native: false, pkgs: b.pkgs };
  return { text: t.needOther, native: false, pkgs: [] };
}

/** A placa que um perfil pede, numa frase curta do idioma da tela. */
export function gpuNeed(cap: string, t: Dict["tech"]): string {
  const need = (t.needGpu as Record<string, string>)[cap];
  return need ?? tpl(t.needMissing, { list: (t.caps as Record<string, string>)[cap] ?? cap });
}
