// A placa deste PC: fabricante (pelo vendor id que o backend le do DXGI, ou o que o kit diz),
// o perfil recomendado para ela e o que a tela pode afirmar (DLSS e Reflex so em NVIDIA).
import type { AppInfo, KitStatus, NativeOffer, Profile } from "../api/types";
import { nativeGate, sortProfiles, type Slot, type Stack } from "./tech";

export type GpuClass = "rtx" | "nvidia" | "amd" | "intel_arc" | "igpu" | "other";

/** Classe da placa: as capacidades do kit quando ele as tem; senao o vendor id e o nome. */
export function gpuClass(info: AppInfo | null, kit: KitStatus | null): GpuClass {
  const caps = kit?.capabilities ?? {};
  if (caps.igpu) return "igpu";
  if (caps.nvidia_rtx) return "rtx";
  if (caps.intel_arc) return "intel_arc";
  if (caps.nvidia) return "nvidia";
  if (caps.amd) return "amd";
  const vendor = info?.gpu_vendor || kit?.gpu?.vendor || "";
  const name = info?.gpu || kit?.gpu?.name || "";
  if (info?.gpu_integrated) return "igpu";
  if (vendor === "nvidia") return /\bRTX\b/i.test(name) ? "rtx" : "nvidia";
  if (vendor === "amd") return "amd";
  if (vendor === "intel") return /\barc\b/i.test(name) ? "intel_arc" : "igpu";
  return "other";
}

// GeForce RTX 20 e 30 (o alvo do atalho INT8): fica em qualityPlan.ts, junto do plano, e o teste em node o le de la.
export { isRtx2030 } from "./qualityPlan";

/** Placa NVIDIA (DLSS, Reflex e o heap do driver so existem nela). Sem dado nenhum, nao afirma. */
export function isNvidia(info: AppInfo | null, kit: KitStatus | null): boolean {
  const c = gpuClass(info, kit);
  return c === "rtx" || c === "nvidia";
}

const fgOff = (p: Profile) => !p.tech.frame_generation || /^(off|0|false|none)/i.test(p.tech.frame_generation);

/**
 * Perfil recomendado: o que o kit recomenda (status.recommended) quando esta disponivel; senao pela placa:
 * RTX com build nativa -> 7, RTX -> 5, outras -> 4, integrada -> um sem geracao de quadros.
 */
export function recommendProfile(profiles: Profile[] | null, kit: KitStatus | null, info: AppInfo | null, offer: NativeOffer | null = null): Profile | null {
  const c = gpuClass(info, kit);
  // RTX com o larp.exe oficial e a build nativa pronta do kit servindo para ele: o 7 (instala e aplica num clique).
  // O kit so recomenda o 7 quando a nativa ja esta no lugar, por isso isto vem antes do recomendado dele.
  const p7 = c === "rtx" ? (profiles ?? []).find((p) => p.id.startsWith("7-")) : undefined;
  if (p7 && !p7.available && nativeGate(p7, kit, offer) === "offer") return p7;
  // o perfil 9 (OptiScaler, experimental) nunca e recomendado: so por escolha explicita
  const av = (profiles ?? []).filter((p) => p.available && !p.requires.includes("optiscaler"));
  if (!av.length) return null;
  const byNum = (n: string) => av.find((p) => p.id.startsWith(`${n}-`)) ?? null;
  const fromKit = kit?.recommended ? av.find((p) => p.id === kit.recommended) : undefined;
  if (fromKit) return fromKit;
  if (c === "igpu") return sortProfiles(av).find(fgOff) ?? null;
  if (c === "rtx") return byNum("7") ?? byNum("5") ?? sortProfiles(av)[0];
  return byNum("4") ?? sortProfiles(av).find((p) => !/dlss/i.test(`${p.tech.upscaler ?? ""} ${p.tech.frame_generator ?? ""}`)) ?? sortProfiles(av)[0];
}

const OFF: Slot = { label: null, intel: false, unlocker: false };

/** A pilha como a tela pode mostrar nesta placa: fora da NVIDIA, DLSS, DLSS FG e Reflex aparecem desligados. */
export function stackFor(st: Stack, nvidia: boolean): Stack {
  if (nvidia) return st;
  const nv = (s: Slot) => (s.label && /dlss|reflex/i.test(s.label) ? OFF : s);
  return { up: nv(st.up), fg: nv(st.fg), lat: nv(st.lat) };
}

/** Placa de 8 GB ou menos (o que a placa diz, 8176 ou 8192 MB, entra): com geracao de quadros a memoria de video pode estourar. */
export function fgVramTight(vramMb: number | null | undefined): boolean {
  return !!vramMb && vramMb > 0 && vramMb < 9 * 1024;
}
