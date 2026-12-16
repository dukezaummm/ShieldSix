// Leitura do estado das tecnologias a partir do KitStatus / Profile.
import type { KitStatus, NativeOffer, Profile } from "../api/types";

export type TechState = { sr: boolean; fg: boolean; xell: boolean; dlss: boolean };

const has = (v: string | null | undefined, re: RegExp) => !!v && re.test(v);
const isOff = (v: string | null | undefined) => !v || /^(off|0|false|none|desligad)/i.test(v);

/** Nomes de produto (nao traduzem). */
export const TECH = { sr: "XeSS-SR", fg: "XeSS-FG", xell: "XeLL", dlss: "DLSS", mfg: "XeSS-MFG" } as const;

/**
 * Selos do Inicio: lidos da mesma pilha que a tela Tecnologias mostra (currentStack), com o perfil
 * ativo para saber do unlocker (perfis 5 e 6: o ini diz "dlss", o XeMFG do unlocker gera XeSS-FG).
 */
export function techState(k: KitStatus | null, active: Profile | null): TechState {
  const st = currentStack(k, active);
  const fg = st.fg.label !== null && st.fg.label.startsWith(TECH.fg);
  return {
    sr: st.up.label === TECH.sr,
    fg,
    xell: st.lat.label === TECH.xell,
    dlss: st.up.label === TECH.dlss,
  };
}

/** Perfis Intel (XeSS) primeiro, depois os outros; dentro do grupo, pelo id. O experimental do OptiScaler (9) por ultimo. */
export function sortProfiles(ps: Profile[]): Profile[] {
  const intel = (p: Profile) => /intel|xess/i.test(`${p.id} ${p.name} ${p.tech.upscaler ?? ""}`);
  const opti = (p: Profile) => p.requires.includes("optiscaler");
  return [...ps].sort((a, b) => Number(opti(a)) - Number(opti(b)) || Number(intel(b)) - Number(intel(a)) || b.id.localeCompare(a.id, undefined, { numeric: true }));
}

/** Ordem de exibicao: pelo numero do perfil (0, 1, 2...), como o dono conhece. sortProfiles segue para a recomendacao. */
export function byProfileNumber(ps: Profile[]): Profile[] {
  return [...ps].sort((a, b) => a.id.localeCompare(b.id, undefined, { numeric: true }));
}

export function activeProfile(ps: Profile[] | null, k: KitStatus | null): Profile | null {
  if (!ps) return null;
  return ps.find((p) => p.active) ?? ps.find((p) => p.id === k?.profile) ?? null;
}

// ---------- pilha de tecnologias em nomes de produto (para a tela Tecnologias) ----------

/** intel = XeSS/XeLL (ciano); off = desligado; opti = gerado pelo OptiScaler do kit (perfil 9), nao pela LARP;
 *  streamline = FG do Streamline (DLSS-G ou o XeMFG do MFG Unlocker), que liga o Reflex sozinho. */
export type Slot = { label: string | null; intel: boolean; unlocker: boolean; opti?: boolean; streamline?: boolean };
export type Stack = { up: Slot; fg: Slot; lat: Slot };

const OFF: Slot = { label: null, intel: false, unlocker: false };
const slot = (label: string, intel = false, unlocker = false): Slot => ({ label, intel, unlocker });
const mult = (g: string | null | undefined) => g?.match(/(\d)\s*x/i)?.[1] ?? "2";

function upSlot(u: string | null | undefined): Slot {
  if (isOff(u)) return OFF;
  if (/xess/i.test(u!)) return slot(TECH.sr, true);
  if (/dlss/i.test(u!)) return slot(TECH.dlss);
  if (/fsr/i.test(u!)) return slot("FSR");
  return slot(u!);
}

/** Backend de FG do menu (fg_backend) e a escolha do MFG Unlocker (xemfgStandalone); null = o kit nao disse. */
type FgCtx = { optiOn?: boolean; backend?: string | null; xemfg?: string | null };

function fgSlot(gen: string | null | undefined, generation: string | null | undefined, requires: string[], ctx: FgCtx = {}): Slot {
  // perfil 9: a LARP fica sem FG; o OptiScaler do kit gera XeSS-FG 2x (so quando bin\dxgi.dll e o do kit)
  if (requires.includes("optiscaler") && (ctx.optiOn ?? true)) return { ...slot(`${TECH.fg} 2x`, true), opti: true };
  if (isOff(generation)) return OFF;
  const m = `${mult(generation)}x`;
  // Streamline ligado no menu: quem gera e o FG do Streamline, seja qual for o frame_generator do ini.
  // XeMFG (XeSS-FG do MFG Unlocker) quando o arquivo do unlocker diz xemfgStandalone = 1, senao DLSS-G.
  if (ctx.backend != null) {
    if (/streamline/i.test(ctx.backend)) {
      if (ctx.xemfg != null && /^(1|true)$/i.test(ctx.xemfg)) return { ...slot(`${TECH.fg} ${m}`, true, true), streamline: true };
      return { ...slot(`DLSS FG ${m}`), streamline: true };
    }
  } else if (requires.includes("xemfg_unlocker")) {
    // kit antigo (sem fg_backend): perfis 5 e 6, o ini diz "dlss", mas o MFG Unlocker troca pelo XeMFG
    return { ...slot(`${TECH.fg} ${m}`, true, true), streamline: true };
  }
  const g = gen ?? "";
  if (/mfg/i.test(g) && /xe/i.test(g)) return slot(`${TECH.mfg} ${m}`, true);
  if (/unlocker/i.test(g)) return slot(`Unlocker ${m}`, false, true);
  if (/xess|xefg/i.test(g)) return slot(`${TECH.fg} ${m}`, true);
  if (/dlss/i.test(g)) return slot(`DLSS FG ${m}`);
  if (/mvfg/i.test(g)) return slot(`MVFG ${m}`);
  if (/fsr/i.test(g)) return slot(`FSR FG ${m}`);
  return g ? slot(`${g} ${m}`) : slot(m);
}

/** Latencia. Os casos em que a LARP liga sozinha vem antes do reflex do ini: com o XeSS-FG nativo
 *  dono do swap chain o XeLL liga (seja qual for o reflex); com o FG do Streamline o Reflex liga. */
function latSlot(fg: Slot, reflex: string | null | undefined, native: boolean): Slot {
  // perfil 9: o reflex da LARP manda os marcadores e o fakenvapi do OptiScaler os troca por XeLL; ainda nao comprovado em jogo
  if (fg.opti) return { ...slot(`${TECH.xell} (?)`, true), opti: true };
  if (fg.intel && !fg.unlocker && !fg.streamline && native) return slot(TECH.xell, true);
  if (has(reflex, /xell/i)) return slot(TECH.xell, true);
  if (fg.streamline) return slot(has(reflex, /boost/i) ? "Reflex Boost" : "Reflex");
  if (isOff(reflex)) return OFF;
  return slot(/boost/i.test(reflex!) ? "Reflex Boost" : "Reflex");
}

/** O que esta rodando agora (settings.ini + perfil ativo para saber do unlocker). */
export function currentStack(k: KitStatus | null, active: Profile | null): Stack {
  const s = k?.settings;
  const up = upSlot(s?.upscaler);
  const fg = fgSlot(s?.frame_generator, s?.frame_generation, active?.requires ?? [], {
    optiOn: !!k?.optiscaler?.active,
    backend: k?.menu?.fg_backend,
    xemfg: k?.xemfg_standalone,
  });
  return { up, fg, lat: latSlot(fg, s?.reflex, !!k?.capabilities?.xefg_native) };
}

/** O que o perfil liga, mantendo o reflex atual (o perfil nao mexe nele). */
export function profileStack(p: Profile, k: KitStatus | null): Stack {
  const up = upSlot(p.tech.upscaler);
  const fg = fgSlot(p.tech.frame_generator, p.tech.frame_generation, p.requires, {
    backend: p.tech.fg_backend,
    xemfg: p.tech.xemfg_standalone,
  });
  const native = p.requires.includes("xefg_native") || !!k?.capabilities?.xefg_native;
  return { up, fg, lat: latSlot(fg, k?.settings.reflex ?? "on", native) };
}

/** Numero do perfil ("7-intel-nativo" -> "7"), para achar o nome curto traduzido. */
export const profileNum = (id: string) => id.match(/^(\d+)/)?.[1] ?? null;

/** Nome curto traduzido do perfil (t.tech.names pelo numero); senao o titulo do kit ate o ":". */
export function profileShortName(p: Profile, names: Record<string, string>): string {
  const n = profileNum(p.id);
  return (n && names[`p${n}`]) || p.name.split(":")[0].trim() || p.id;
}

/** native: o executavel nao tem a tecnologia (so um executavel sem ela, nunca a build do ShieldSix);
 *  runtime: o executavel tem, falta o arquivo do fabricante que o ShieldSix baixa (pkgs). */
export type BlockKind = "arc" | "native" | "runtime" | "missing" | "other";
/** Pacote do ShieldSix (runtimes.rs PKGS) que traz o que falta para cada capacidade. xemfg_unlocker e o
 *  XeMFG que o MFG Unlocker externo (bin\mfg\MFGUnlocker.dll, pacote mfg) carrega: o desbloqueio embutido
 *  das RTX 40/50 nao tem XeMFG, entao aqui o pacote mfg vale para qualquer placa. Sem ele o kit tambem nao
 *  copia a dupla da Intel para bin\mfg\RTXMFG-XeSS (xess_runtime), e baixar so o xess nao resolvia nada. */
const CAP_PKG_BASE: Record<string, string> = { xess_sr: "xess", xefg_native: "xess", xess_runtime: "xess", mfg_unlocker: "mfg", xemfg_unlocker: "mfg", streamline: "streamline" };
/** Na pasta do ShieldSix o executavel sempre tem DLSS e FSR: a falta e o arquivo do fabricante (pacote).
 *  Fora dela pode ser o executavel que nao tem, e baixar nao resolve. */
const CAP_PKG_DIST: Record<string, string> = { ...CAP_PKG_BASE, dlss: "dlss", fsr: "fsr" };
/** Por que um perfil esta bloqueado, em uma categoria curta, e os pacotes que resolvem (se houver). */
export function blockOf(p: Profile, k: KitStatus | null): { kind: BlockKind; missing: string[]; pkgs: string[] } {
  const why = p.blocked_reason ?? "";
  const caps = k?.capabilities ?? {};
  const CAP_PKG = k?.dist ? CAP_PKG_DIST : CAP_PKG_BASE;
  const missing = p.requires.filter((r) => !caps[r]);
  const none: string[] = [];
  if (/arc/i.test(why) || (/mfg/i.test(p.tech.frame_generator ?? "") && /xe/i.test(p.tech.frame_generator ?? ""))) return { kind: "arc", missing, pkgs: none };
  // "native" so quando o proprio executavel nao carrega a DLL (o kit diz xess_sr_exe / xefg_exe false)
  const exeLacks = missing.some((r) => (r === "xess_sr" && caps.xess_sr_exe === false) || (r === "xefg_native" && caps.xefg_exe === false));
  if (exeLacks) return { kind: "native", missing, pkgs: none };
  // o resto que um pacote do ShieldSix traz: o botao Baixar resolve (MFG Unlocker so pelo desbloqueio fora das RTX 40/50,
  // que ja tem o embutido na build; o XeMFG do unlocker, xemfg_unlocker, pede o pacote mfg em qualquer placa)
  const pkgs = [...new Set(missing.filter((r) => CAP_PKG[r] && !(r === "mfg_unlocker" && caps.rtx40plus)).map((r) => CAP_PKG[r]))];
  if (pkgs.length && missing.every((r) => CAP_PKG[r])) return { kind: "runtime", missing, pkgs };
  if (missing.length) return { kind: "missing", missing, pkgs };
  return { kind: "other", missing, pkgs: none };
}

/** Perfil bloqueado SO pela falta da build do ShieldSix: "offer" quando ela serve para esta pasta (pela
 *  versao do BUILD.txt e os arquivos-chave, qualquer exe; um clique instala e aplica); "version" quando a
 *  pasta e de outra versao ou incompleta; "removed" depois de "Voltar ao LARP oficial" (so volta pelo Kit). */
export type NativeGate = "offer" | "version" | "removed" | null;
export function nativeGate(p: Profile, k: KitStatus | null, offer: NativeOffer | null): NativeGate {
  if (p.available || !offer || !k) return null;
  const missing = p.requires.filter((r) => !k.capabilities?.[r]);
  if (!missing.length || !missing.every((r) => r === "xess_sr" || r === "xefg_native")) return null;
  if (offer.ok) return "offer";
  if (offer.in_place) return null;
  if (offer.compatible === false && offer.has_builds) return "version";
  if (offer.opted_out) return "removed";
  // launcher antigo (sem compatible): a comparacao de versao de antes
  if (offer.compatible === undefined && offer.for_version && offer.installed_version && offer.for_version !== offer.installed_version) return "version";
  return null;
}

/** O perfil instala e ativa o OptiScaler do kit (perfil 9). */
export const isOptiProfile = (p: Profile | null | undefined) => !!p && p.requires.includes("optiscaler");

