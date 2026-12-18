// Planos de qualidade do cabecalho Qualidade (Graficos): o "Qualidade ultra" otimizado (um nivel alvo por
// opcao, o pesado em alto) e o seletor "Visual" (Bonito / Equilibrado / Rapido). Funcoes puras: a tela
// decide o que pode gravar agora (blocked, canWrite) e grava pelo mesmo optionsApply com desfazer em lote.

export type Level = "low" | "medium" | "high" | "ultra";
const LEVELS: Level[] = ["low", "medium", "high", "ultra"];

/** Baratas e visiveis: ultra. */
const ULTRA_CHEAP = [
  "decal_quality", "deepsurface_quality", "particle_quality", "subsurface_scatter_quality", "tree_quality", "imposter_quality",
  "pom_quality", "fur_display_quality", "texture_streaming_quality", "people_texture_limit", "people_props_texture_limit",
  "vehicle_texture_limit", "weapon_texture_limit", "alpha_transmission", "lighting_quality", "timecycle_quality", "water_quality",
  "water_lighting_quality",
];
/** Pesadas (sombras, reflexos, iluminacao global, volumetria, cabelo, tesselacao, simulacao de agua): alto. */
const HIGH_HEAVY = [
  "directional_shadow_quality", "local_shadow_quality", "shadow_soft_shadows", "shadow_alpha_shadow_quality", "shadow_grass_shadows",
  "reflection_quality", "mirror_quality", "global_illumination_quality", "volumetrics_quality", "volumetrics_lighting_quality",
  "bvh_quality", "hair_simulation_quality", "hair_gpu_memory_budget", "tessellation", "water_tessellation_quality",
  "water_simulation_quality", "water_surface_wave_sim_quality",
];
/** Sombras em ray tracing: medio. */
const MEDIUM_RT = ["rt_directional_shadows", "rt_local_shadows"];
/** As de textura que pesam na memoria de video: alto em placa com menos de 10 GB. */
const VRAM_HUNGRY = new Set(["texture_streaming_quality", "people_texture_limit", "people_props_texture_limit", "vehicle_texture_limit", "weapon_texture_limit"]);
/** Abaixo disto (MB) a placa e "menos de 10 GB". */
export const LOW_VRAM_MB = 10240;

const ULTRA_PLAN: Record<string, Level> = Object.fromEntries([
  ...ULTRA_CHEAP.map((k) => [k, "ultra"] as const),
  ...HIGH_HEAVY.map((k) => [k, "high"] as const),
  ...MEDIUM_RT.map((k) => [k, "medium"] as const),
]);

/** A placa tem menos de 10 GB de VRAM (desconhecida ou 0: nao). */
export function lowVram(vramMb: number | null | undefined): boolean {
  return !!vramMb && vramMb > 0 && vramMb < LOW_VRAM_MB;
}

/** O nivel alvo do "Qualidade ultra" para uma chave do settings (fora do mapa: alto). */
export function ultraTarget(key: string, vramMb: number | null | undefined): Level {
  const t = ULTRA_PLAN[key] ?? "high";
  return t === "ultra" && VRAM_HUNGRY.has(key) && lowVram(vramMb) ? "high" : t;
}

/** Posicao do valor na escala (sem escolha, "default" ou desconhecido: -1, abaixo de tudo). */
export function levelRank(v: string | null | undefined): number {
  return LEVELS.indexOf((v ?? "").trim().toLowerCase() as Level);
}

/** Sobe so quando o atual esta abaixo do alvo: nunca rebaixa o que o jogador ja subiu. */
export function needsRaise(current: string | null | undefined, target: Level): boolean {
  return levelRank(current) < levelRank(target);
}

/** O lote gravado (id -> alvo), lido do localStorage: o formato antigo (lista de ids) era tudo em ultra. */
export function parseBatch(raw: string | null): Record<string, string | null> {
  if (!raw) return {};
  try {
    const v: unknown = JSON.parse(raw);
    if (Array.isArray(v)) return Object.fromEntries(v.filter((id): id is string => typeof id === "string").map((id) => [id, "ultra"]));
    if (v && typeof v === "object") {
      const out: Record<string, string | null> = {};
      for (const [k, t] of Object.entries(v as Record<string, unknown>)) if (typeof t === "string" || t === null) out[k] = t;
      return out;
    }
  } catch { /* lote ilegivel: nada para desfazer */ }
  return {};
}

/** Mesmo valor: numeros como numeros (0.5 e 0.50), palavras sem caixa. */
export function sameValue(a: string | null | undefined, b: string | null | undefined): boolean {
  const x = (a ?? "").trim(), y = (b ?? "").trim();
  const nx = Number(x), ny = Number(y);
  if (x !== "" && y !== "" && Number.isFinite(nx) && Number.isFinite(ny)) return Math.abs(nx - ny) < 1e-6;
  return x.toLowerCase() === y.toLowerCase();
}

export type VisualKey = "pretty" | "balanced" | "fast";
/** null = "Padrão" (tira a escolha: o valor do jogo). */
export type VisualPlan = Record<string, string | null>;

export const VISUAL_KEYS: VisualKey[] = ["pretty", "balanced", "fast"];

export const VISUAL: Record<VisualKey, VisualPlan> = {
  pretty: {
    "settings:object_detail_distance": null,
    "settings:people_texture_limit": null,
    "settings:people_props_texture_limit": null,
    "settings:upscaler_sharpening": "0.5",
    "settings:upscaler_mode": "quality",
  },
  balanced: {
    "settings:object_detail_distance": "0.75",
    "settings:people_texture_limit": "high",
    "settings:people_props_texture_limit": "high",
    "settings:upscaler_sharpening": "0.5",
    "settings:upscaler_mode": "quality",
  },
  fast: {
    "settings:object_detail_distance": "0.5",
    "settings:people_texture_limit": "high",
    "settings:people_props_texture_limit": "high",
    "settings:upscaler_sharpening": "0.3",
    "settings:upscaler_mode": "balanced",
  },
};

// Perfis de desempenho (Padrao / Console equilibrado / Maximo FPS): as opcoes "Nao testado" do settings.ini
// que mais pesam na placa, rebaixadas. Mesmas chaves e valores dos perfis "balanced_console" e "max_fps" do
// SHADDER v10 (shadder-launcher/Program.cs:2679-2722, GPL-3.0+), reescritos aqui. "Padrao" tira todas as
// escolhas (o valor do jogo).

export type PerfKey = "stock" | "console" | "maxfps";
export const PERF_KEYS: PerfKey[] = ["stock", "console", "maxfps"];

const PERF_CONSOLE: VisualPlan = {
  "settings:bvh_quality": "low",
  "settings:rt_local_shadows": "low",
  "settings:grass_lod": "0.75",
  "settings:small_cull_threshold": "1",
  "settings:shadow_grass_shadows": "low",
  "settings:shadow_particle_shadows": "off",
  "settings:tree_tessellation_enabled": "off",
  "settings:water_tessellation_quality": "low",
  "settings:volumetrics_lighting_quality": "low",
  "settings:volumetrics_raymarch_resolution_unclamped": "off",
  "settings:deepsurface_quality": "low",
  "settings:fur_display_quality": "low",
  "settings:hair_gpu_memory_budget": "low",
};

const PERF_MAX: VisualPlan = {
  ...PERF_CONSOLE,
  "settings:rt_directional_shadows": "low",
  "settings:rt_lod_light_shadows": "off",
  "settings:rt_dynamic_shadows": "off",
  "settings:grass_lod": "0.5",
  "settings:small_cull_threshold": "2",
  "settings:shadow_long_shadows": "off",
  "settings:water_simulation_quality": "low",
  "settings:volumetrics_quality": "low",
  "settings:hair_simulation_quality": "low",
  "settings:pom_quality": "low",
};

/** Todas as chaves dos perfis: o "Padrao" tira cada uma, e cada perfil tira as que nao rebaixa, para os
 *  tres serem a mesma lista e so um deles bater com o estado de agora. */
const PERF_IDS = Object.keys(PERF_MAX);

function perfPlan(p: VisualPlan): VisualPlan {
  return Object.fromEntries(PERF_IDS.map((id) => [id, p[id] ?? null]));
}

export const PERF: Record<PerfKey, VisualPlan> = {
  stock: perfPlan({}),
  console: perfPlan(PERF_CONSOLE),
  maxfps: perfPlan(PERF_MAX),
};

/** O perfil que o ajuste automatico sugere (autotune.rs suggest_profile), ou null para outro texto. */
export function perfKeyOf(v: string | null | undefined): PerfKey | null {
  return v === "console" || v === "maxfps" || v === "stock" ? v : null;
}

/** "Geracao de quadros 2x + DLSS INT8" (RTX 20 e 30): o pacote INT8 acelera o DLSS e gera os quadros
 *  ele mesmo (dlss_int8.rs), com o gerador DLSS em 2x no settings.ini. Mesmo atalho do SHADDER v10
 *  (Program.cs:2895-2913: LARP_DLSS_INT8=auto-int8 e LARP_DLSS_INT8_FG=1 com o gerador dlss). */
/** GeForce RTX das series 20 e 30 (2050 a 3090, de mesa ou notebook): o pacote DLSS INT8 e para elas. */
export function isRtx2030(name: string | null | undefined): boolean {
  return /\bRTX\s*[23]0[5-9]0\b/i.test(name ?? "");
}

export const INT8_PLAN: VisualPlan = {
  "env:LARP_DLSS_INT8": "auto-int8",
  "env:LARP_DLSS_INT8_FG": "1",
  "settings:frame_generator": "dlss",
  "settings:frame_generation": "2x",
};

// ---------- Geracao de quadros (aba Upscaling e quadros) ----------
// Um controle "Tecnologia" (Desligado / DLSS / DLSS INT8 / FSR / XeSS) e o multiplicador. A gravacao e do
// backend (options.rs fg_changes, comando options_set_frame_generation): gerador, multiplicador, as duas
// variaveis do INT8 e o Reflex num lote so. fgPlan e o mesmo lote em TS, para o mock e para o teste.

export type FgTech = "off" | "dlss" | "dlss-int8" | "fsr" | "xess";
export const FG_TECHS: FgTech[] = ["off", "dlss", "dlss-int8", "fsr", "xess"];

/** O que a tela sabe da placa: a classe (gpu.ts gpuClass), o nome, o desbloqueio de multiplicador do kit
 *  e se o larp.exe le as variaveis do DLSS INT8. */
export type FgGpu = { cls: string; name: string; unlocker: boolean; int8: boolean };
/** Por que a tecnologia nao vale nesta placa (null: vale). */
export type FgWhy = "rtx" | "rtx40" | null;
export type FgAvail = { tech: FgTech; why: FgWhy; hidden: boolean };

/** GeForce RTX 40 ou mais nova (4050 em diante): a geracao de quadros do DLSS roda sem desbloqueio. */
export function rtx40Plus(name: string | null | undefined): boolean {
  return /\bRTX\s*[4-9]0[5-9]0\b/i.test(name ?? "");
}

/** As tecnologias para esta placa: DLSS so em RTX (RTX 20/30 com o desbloqueio do kit), DLSS INT8 so em
 *  RTX 20/30 com a build que le as variaveis (fora disso nem aparece), FSR e XeSS em qualquer placa. */
export function fgTechs(g: FgGpu): FgAvail[] {
  return FG_TECHS.map((tech) => {
    if (tech === "dlss") {
      const why: FgWhy = g.cls !== "rtx" ? "rtx" : rtx40Plus(g.name) || g.unlocker ? null : "rtx40";
      return { tech, why, hidden: false };
    }
    if (tech === "dlss-int8") return { tech, why: null, hidden: !(g.int8 && isRtx2030(g.name)) };
    return { tech, why: null, hidden: false };
  });
}

/** Multiplicadores da tecnologia: `all` (os que a linha mostra) e `ok` (os que esta placa gera).
 *  FSR so 2x; DLSS INT8 so 2x (o pacote gera um quadro por quadro do jogo); XeSS 2x (ate 4x so em Intel Arc);
 *  DLSS 2x a 4x (5x e 6x com o desbloqueio ativo). */
export function fgMults(tech: FgTech, g: FgGpu): { all: string[]; ok: string[] } {
  const base = ["2x", "3x", "4x"];
  if (tech === "off") return { all: [], ok: [] };
  if (tech === "fsr") return { all: base, ok: ["2x"] };
  if (tech === "dlss-int8") return { all: ["2x"], ok: ["2x"] };
  if (tech === "xess") return { all: base, ok: g.cls === "intel_arc" ? base : ["2x"] };
  if (tech === "dlss" && g.unlocker) return { all: [...base, "5x", "6x"], ok: [...base, "5x", "6x"] };
  return { all: base, ok: base };
}

const low = (v: string | null | undefined) => {
  const s = (v ?? "").trim().toLowerCase();
  return s === "" || s === "default" ? null : s;
};

/** A tecnologia de agora a partir dos valores gravados (`get`: id -> valor atual). Multiplicador desligado
 *  ou sem escolha: Desligado. Gerador fora da lista (mvfg, ditto): "other". Sem gerador escolhido vale o
 *  padrao do jogo, "DLSS onde gera, senao FSR": com a placa (`g`) o DLSS so conta onde ele gera aqui. */
export function fgTechOf(get: (id: string) => string | null | undefined, g?: FgGpu): FgTech | "other" {
  const n = low(get("settings:frame_generation"));
  if (n === null || n === "off") return "off";
  const dlssHere = !g || fgTechs(g).find((a) => a.tech === "dlss")?.why === null;
  const gen = low(get("settings:frame_generator")) ?? (dlssHere ? "dlss" : "fsr");
  if (gen === "dlss") return low(get("env:LARP_DLSS_INT8_FG")) === "1" ? "dlss-int8" : "dlss";
  if (gen === "fsr" || gen === "xess") return gen;
  return "other";
}

/** O lote de uma escolha (o mesmo de options.rs fg_changes): id -> valor (null = tirar a escolha). */
export function fgPlan(tech: FgTech, mult: string | null, get: (id: string) => string | null | undefined): VisualPlan {
  const max = tech === "off" ? 0 : tech === "fsr" || tech === "dlss-int8" ? 2 : tech === "dlss" ? 6 : 4;
  const out: VisualPlan = {};
  if (max === 0) out["settings:frame_generation"] = "off";
  else {
    const want = Number((mult ?? "2x").replace(/x$/i, "")) || 2;
    out["settings:frame_generator"] = tech === "dlss-int8" ? INT8_PLAN["settings:frame_generator"] : tech;
    out["settings:frame_generation"] = `${Math.min(max, Math.max(2, want))}x`;
  }
  if (tech === "dlss-int8") {
    for (const id of ["env:LARP_DLSS_INT8", "env:LARP_DLSS_INT8_FG"]) if (low(get(id)) !== INT8_PLAN[id]) out[id] = INT8_PLAN[id];
  } else if (low(get("env:LARP_DLSS_INT8_FG")) !== null) out["env:LARP_DLSS_INT8_FG"] = null;
  if ((tech === "dlss" || tech === "dlss-int8") && low(get("settings:reflex")) === "off") out["settings:reflex"] = "on";
  return out;
}
