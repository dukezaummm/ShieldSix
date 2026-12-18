// Uma fonte so para "recomendado" no app todo: o perfil (status.recommended do kit via recommendProfile),
// console, stream_budget e heap (os campos recommended do status -Json, calculados pelo kit para esta
// placa). Aqui so se le e se explica o porque; nenhuma regra nova.
import type { AppInfo, ConsoleChoice, HeapMb, KitStatus, NativeOffer, Profile } from "../api/types";
import { gpuClass, recommendProfile } from "./gpu";
import type { RecTxt } from "./recText";
import { nativeGate, profileNum } from "./tech";
import { tpl } from "../i18n";

/** "RTX 3060 12 GB" (o nome curto da placa e a memoria), ou "este PC". */
export function pcName(info: AppInfo | null, kit: KitStatus | null, r: RecTxt): string {
  const name = (kit?.gpu?.name || info?.gpu || "").replace(/^(NVIDIA|AMD|Intel\(R\))\s+(GeForce\s+|Radeon\s+)?/i, "").trim();
  const vram = kit?.gpu?.vram_mb ?? kit?.console?.vram_mb ?? kit?.stream_budget?.vram_mb ?? null;
  const gb = vram ? `${Math.round(vram / 1024)} GB` : "";
  return [name, gb].filter(Boolean).join(" ") || r.thisPc;
}

const forPc = (why: string, info: AppInfo | null, kit: KitStatus | null, r: RecTxt) => tpl(r.forPc, { gpu: pcName(info, kit, r), why });

/** Perfil recomendado e o porque (a regra do kit, Get-RecommendedProfile). */
export function profileRec(profiles: Profile[] | null, kit: KitStatus | null, info: AppInfo | null, offer: NativeOffer | null, r: RecTxt): { p: Profile | null; why: string } {
  const p = recommendProfile(profiles, kit, info, offer);
  if (!p) return { p: null, why: "" };
  const c = gpuClass(info, kit);
  const offered = !p.available && nativeGate(p, kit, offer) === "offer";
  const why = offered ? r.why.profRtxOffer
    : kit?.recommended === p.id ? (c === "rtx" ? r.why.profRtx : c === "igpu" ? r.why.profIgpu : c === "other" ? r.why.profKit : r.why.profOther)
    : c === "rtx" ? r.why.profRtx : c === "igpu" ? r.why.profIgpu : r.why.profOther;
  return { p, why: forPc(why, info, kit, r) };
}

/** Console recomendado (Get-ConsoleInfo: Series X so com 16 GB ou mais). */
export function consoleRec(kit: KitStatus | null, info: AppInfo | null, r: RecTxt): { v: ConsoleChoice | null; why: string } {
  const v = kit?.console?.recommended ?? null;
  if (!v) return { v: null, why: "" };
  return { v, why: forPc(v === "series-x" ? r.why.consoleX : r.why.consoleS, info, kit, r) };
}

/** Memoria da placa ate onde uma Radeon conta como "12 GB" (a RX 7700 XT le cerca de 12272 MB). */
export const AMD_TIGHT_MB = 12800;
/** Radeon dedicada de ate 12 GB: aberta como Series X o jogo reserva 6236 MB para texturas e a memoria de
 *  video enche (menus e mapa fechando, quadros despencando por minutos). Relato de campo: RX 7700 XT 12 GB. */
export function amdTight(kit: KitStatus | null, info: AppInfo | null): boolean {
  const vram = kit?.stream_budget?.vram_mb ?? kit?.console?.vram_mb ?? kit?.gpu?.vram_mb ?? 0;
  return gpuClass(info, kit) === "amd" && vram > 0 && vram <= AMD_TIGHT_MB;
}
/** O orcamento escolhido deixa o jogo passar de 3000 MB em qualquer console: o do jogo (3977 ou 6236 MB) ou
 *  um numero maior. "Do jogo" numa placa abaixo de 10 GB (um terco da memoria, effective_source auto) nao. */
export function streamAbove3000(kit: KitStatus | null): boolean {
  const sb = kit?.stream_budget;
  if (!sb) return false;
  const n = Number(sb.current);
  if (sb.current !== "default" && Number.isFinite(n) && n > 0) return n > 3000;
  return !(sb.effective_source === "auto" && (sb.effective_mb ?? Infinity) <= 3000);
}

/** stream_budget recomendado (Get-RecommendedStreamBudget: default em toda placa, o motor mede sozinho). Placa AMD
 *  (nao integrada) com 9000 MB ou mais: default tambem, com o aviso do remedio (3000 so se menus fecharem
 *  sozinhos); um numero de ate 3000 ja posto la fica (o remedio do jogador). Mesma regra do mysetup.rs amd_stream. */
export function streamRec(kit: KitStatus | null, info: AppInfo | null, r: RecTxt): { v: string | null; why: string } {
  const sb = kit?.stream_budget;
  if (sb?.console === "series-x" && amdTight(kit, info)) return { v: "3000", why: forPc(r.why.streamAmdX, info, kit, r) };
  if (sb && (sb.vram_mb ?? 0) >= 9000 && gpuClass(info, kit) === "amd") {
    const n = Number(sb.current);
    const remedy = sb.current !== "default" && Number.isFinite(n) && n > 0 && n <= 3000;
    return { v: remedy ? sb.current : "default", why: forPc(r.a.hw.amd_stream, info, kit, r) };
  }
  const v = sb?.recommended ?? null;
  if (!v) return { v: null, why: "" };
  const why = !sb?.vram_mb ? r.why.streamUnknown
    : v === "default" ? r.why.streamDefault : v === "3000" ? r.why.stream3000 : v === "2500" ? r.why.stream2500 : r.why.stream2000;
  return { v, why: forPc(why, info, kit, r) };
}

/** Heap recomendado (Get-RecommendedHeap: so NVIDIA; 1024 abaixo de 11 GB, senao 2048). */
export function heapRec(kit: KitStatus | null, info: AppInfo | null, r: RecTxt): { v: HeapMb | null; why: string } {
  const mb = kit?.recommended_heap_mb;
  if (mb !== 1024 && mb !== 2048) return { v: null, why: "" };
  return { v: mb, why: forPc(mb === 1024 ? r.why.heap1024 : r.why.heap2048, info, kit, r) };
}

// ---------- Intel XeSS 2x (perfis do XeSS-FG nativo: 7 e 8) ----------

/** Perfil do XeSS-FG 2x nativo (a build nativa etapa C; o 7 com XeSS-SR, o 8 com DLSS). */
export const isXessFg = (p: Profile | null | undefined) => !!p && p.requires.includes("xefg_native") && /xess/i.test(p.tech.frame_generator ?? "");

export type XessState =
  | { kind: "loading" }
  | { kind: "active"; target: Profile }
  | { kind: "activate"; target: Profile }
  | { kind: "install"; target: Profile }
  | { kind: "firstrun"; target: Profile }
  | { kind: "version"; target: Profile }
  | { kind: "unsupported"; target: Profile | null };

/**
 * O estado da linha: o alvo segue a regra do kit. O perfil recomendado quando ele e do XeSS-FG nativo
 * (o 8 so quando e o que o kit recomenda); senao o primeiro da ordem do kit (7 antes de 8) que esta
 * instalacao roda ou que a build nativa do kit libera num clique.
 */
export function xessState(profiles: Profile[] | null, kit: KitStatus | null, info: AppInfo | null, offer: NativeOffer | null, active: Profile | null): XessState {
  if (!profiles || !kit) return { kind: "loading" };
  // em uso so quando esta placa roda o perfil (um registro velho do kit numa placa AMD nao conta)
  if (isXessFg(active) && active!.available) return { kind: "active", target: active! };
  const xs = profiles.filter(isXessFg).sort((a, b) => Number(profileNum(a.id) ?? 99) - Number(profileNum(b.id) ?? 99));
  if (!xs.length) return { kind: "unsupported", target: null };
  const usable = (p: Profile) => p.available || nativeGate(p, kit, offer) === "offer";
  const rec = recommendProfile(profiles, kit, info, offer);
  const target = (isXessFg(rec) && usable(rec!) ? rec : null) ?? xs.find(usable) ?? null;
  if (!target) {
    // outra versao (ou pasta incompleta) e "voltou ao LARP oficial": os dois se resolvem em Kit
    const v = xs.find((p) => { const g = nativeGate(p, kit, offer); return g === "version" || g === "removed"; });
    return v ? { kind: "version", target: v } : { kind: "unsupported", target: xs[0] };
  }
  if (kit.needs_first_run) return { kind: "firstrun", target };
  return target.available ? { kind: "activate", target } : { kind: "install", target };
}

/** A ordem do kit sem a build nativa (Get-RecommendedProfile -NoNative), sem XeSS-FG: para onde Desativar volta sem registro. */
export function fallbackProfile(profiles: Profile[] | null, kit: KitStatus | null, info: AppInfo | null): Profile | null {
  const c = gpuClass(info, kit);
  // Desativar e sair do XeSS-FG: o 5 (XeSS-FG pelo MFG Unlocker) fica de fora, o resto segue a ordem do kit
  const order = c === "rtx" ? ["2", "1", "4", "0"] : c === "igpu" ? ["0", "4"] : ["4", "0"];
  const xefg = (p: Profile) => isXessFg(p) || p.requires.includes("xemfg_unlocker") || /xess|xefg/i.test(p.tech.frame_generator ?? "");
  const av = (profiles ?? []).filter((p) => p.available && !xefg(p) && !p.requires.includes("optiscaler") && !p.requires.includes("xess_sr"));
  for (const n of order) {
    const p = av.find((x) => profileNum(x.id) === n);
    if (p) return p;
  }
  return null;
}
