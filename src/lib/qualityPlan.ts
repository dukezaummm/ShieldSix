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
