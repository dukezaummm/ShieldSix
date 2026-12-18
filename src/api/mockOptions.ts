// Mock das Opcoes do LARP (options_status / options_set / options_reset): os valores desta maquina
// (catalogo owner_current), escrita so em memoria, as mesmas recusas do backend.
// ?mock=opts-running: jogo aberto; ?mock=opts-firstrun: LARP nunca rodou; ?mock=opts-nokit: sem kit;
// ?mock=opts-native: build nativa do kit (XeSS) instalada; ?mock=opts-tweakoff: tweak desempenho desligado
// (upscaler_mode = quality, livre para escolher); ?mock=opts-upscaleroff: upscaler do titulo (off).
import { OPT_BY_ID, OPTS, canWrite, checkValue, upscalerModes } from "../lib/larpOptions";
import { FG_TECHS, fgPlan, type FgTech } from "../lib/qualityPlan";
import type { OptChange, OptionsStatus, OptTxt } from "./types";

const ini: Record<string, string> = {
  "settings:language": "pt-BR", "settings:resolution": "1920x1080", "settings:upscaler": "xess", "settings:upscaler_mode": "balanced",
  "settings:frame_generation": "2x", "settings:frame_generator": "xess", "settings:reflex": "boost", "settings:first_person": "off",
  "settings:object_detail_distance": "0.5", "settings:frame_rate": "default", "settings:upscaler_sharpening": "default",
  "menu:fg_backend": "ngx", "menu:mfg_unlocker": "0", "menu:style": "new", "menu:display_mode": "borderless",
  "controls:vehicle_auto_center": "0", "options:frame_rate": "60", "options:stream_budget": "default",
};
const flag = (v: string) => typeof location !== "undefined" && new URLSearchParams(location.search).getAll("mock").includes(v);
if (flag("opts-tweakoff")) ini["settings:upscaler_mode"] = "quality";
if (flag("opts-upscaleroff")) { ini["settings:upscaler"] = "off"; ini["settings:upscaler_mode"] = "quality"; }
// ?mock=res-uw: saida ultrawide escolhida nas Opcoes (sem pilula no assistente); ?mock=mode-native: upscaler_mode native
if (flag("res-uw")) ini["settings:resolution"] = "3440x1440";
if (flag("mode-native")) ini["settings:upscaler_mode"] = "native";
/** Linhas que o Ajuste automatico do mock segura (como autotune.rs file_values): id -> valor. */
const tunedRows: Record<string, string> = {};
/** O Ajuste automatico do mock grava (v) ou devolve (null) uma linha de arquivo, como apply_file. */
export function mockTuned(id: string, v: string | null) {
  if (v !== null) { tunedRows[id] = v; ini[id] = v; return; }
  if (tunedRows[id] !== undefined && ini[id] === tunedRows[id]) { if (id === "options:stream_budget") ini[id] = "default"; else delete ini[id]; }
  delete tunedRows[id];
}
const env: Record<string, string> = {};
let intro: string | null = null;
const hist: Record<string, string | null> = {};

/** ?mock=opts-native: a build nativa do kit (XeSS) no bin\larp.exe; sem ela, o exe oficial do LARP 1.3.0. */
const native = () => flag("opts-native");
const MODERN_BIND = (id: string) => id.startsWith("controls:bind:") || id === "controls:walk";
/** Um pedaco do Classic PC do LARP (mouse.rs CLASSIC_PRESET), so para o mock mostrar a troca. */
const CLASSIC_SOME: Record<string, string> = {
  "controls:bind:move_up": "W", "controls:bind:move_down": "S", "controls:bind:move_left": "A", "controls:bind:move_right": "D",
  "controls:walk": "G", "controls:bind:sprint": "SPACE", "controls:bind:jump": "B", "controls:bind:crouch": "SHIFT", "controls:bind:enter_vehicle": "F, E",
};

function cur(id: string): string | null {
  const o = OPT_BY_ID.get(id);
  if (!o) return null;
  if (o.store === "env") return env[o.envName ?? o.key] ?? null;
  if (o.store === "intro") return intro;
  return ini[id] ?? null;
}

/** O tweak desempenho do kit, como o duke.ps1 le (options.rs tweak_on): as duas linhas com os valores dele. */
function tweakOn(): boolean {
  return !flag("opts-nokit") && ini["settings:upscaler_mode"]?.toLowerCase() === "balanced" && Number(ini["settings:object_detail_distance"]) === 0.5;
}

/** O kit_tweak do mock grava as linhas do tweak no settings.ini, como o duke.ps1 (null/"default" tira a linha). */
export function mockTweakLines(now: Record<string, string | null>) {
  for (const [k, v] of Object.entries(now)) {
    const id = `settings:${k}`;
    if (v === null || v === "default") delete ini[id]; else ini[id] = v;
  }
}

export function mockOptionsStatus(): OptionsStatus {
  const values: OptionsStatus["values"] = {};
  for (const o of OPTS) {
    const c = cur(o.id);
    if (c === null && o.access !== "write" && !["settings.ini", "menu_style.ini", "controls.ini", "options.ini"].includes(o.src)) continue;
    // como o backend (auto_env): sem escolha, a placa NVIDIA do mock liga a geometria em grupos menores e o XeSS-FG abre em fallback
    const auto = c !== null || !native() ? null : o.id === "env:LARP_MESH_FOLD32" ? "1" : o.id === "env:LARP_XEFG_HUDLESS" ? "fallback" : null;
    values[o.id] = { current: c, modified: !!c && c !== "default", undo: o.id in hist, undo_value: hist[o.id] ?? null, auto_value: auto };
  }
  const notes: Record<string, OptTxt> = {};
  // a saida: LARP_NATIVE_OUTPUT, depois LARP_NATIVE_SIZE, depois LARP_RESOLUTION (como o backend)
  const resVar = ["LARP_NATIVE_OUTPUT", "LARP_NATIVE_SIZE", "LARP_RESOLUTION"].find((n) => env[n]);
  if (resVar) notes["settings:resolution"] = { pt: `${resVar} = ${env[resVar]} está nas opções de abertura e vence esta linha (e o F10).`, en: `${resVar} = ${env[resVar]} is set in the start options and wins over this line (and F10).` };
  if (intro === "1" && Object.keys(env).length) notes["launch:-Intro"] = { pt: "Com opções de abertura ativas o jogo abre pelo medir.ps1 do kit, que sempre pula a intro.", en: "With start options set the game starts through the kit's medir.ps1, which always skips the intro." };
  return {
    larp_dir: "C:\\Users\\voce\\Desktop\\Jogos\\Larp", larp_ran: true, kit_state: !flag("opts-nokit"), medir: !flag("opts-nokit"),
    running: flag("opts-running"), kit_busy: false, native: native(), tweak_on: tweakOn(), series_s: !flag("opts-seriesx"),
    files: { settings: "C:\\...\\Larp\\data\\7952987A\\settings.ini", menu: "C:\\...\\Larp\\data\\7952987A\\menu_style.ini", controls: "C:\\...\\Larp\\controls.ini", options: "C:\\...\\Larp\\options.ini" },
    values, env_active: Object.entries(env).map(([k, v]) => `${k}=${v}`), notes,
    tuned: Object.fromEntries(Object.entries(tunedRows).filter(([id, v]) => ini[id] === v)),
    backups_dir: "C:\\Users\\voce\\AppData\\Local\\ShieldSix\\larp-opcoes\\backups",
    // a marca da placa como o resto do mock (?mock=amd / igpu); ?mock=opts-u: a build do ShieldSix 0.4.x (etapa U)
    gpu_vendor: flag("amd") ? "amd" : flag("igpu") ? "intel" : "nvidia",
    ...(flag("opts-u") ? { builds: ["U"] } : {}),
  };
}

/** `cleanup`: so tirar (padrao), o que o backend deixa mesmo sem a build nativa. */
function guard(ids: string[], cleanup = false) {
  const s = mockOptionsStatus();
  if (s.running) throw "Feche o jogo antes de mudar opções do jogo: o larp.exe está aberto e regravaria os arquivos.";
  for (const id of ids) {
    const o = OPT_BY_ID.get(id);
    if (!o) throw `Opção desconhecida: ${id}`;
    if (!canWrite(o, s)) throw o.access === "kit" && o.rule ? `${id} é do tweak desempenho do kit, que está ligado: desligue em Tecnologias para escolher aqui.` : `${id} não é mudada por esta tela (é do perfil, do kit ou só informativa).`;
    if (o.native && !s.native && !cleanup) throw `${id} só existe na build nativa do kit (XeSS), que não está instalada: a versão oficial 1.3.0 não lê esta variável.`;
    if ((o.store === "env" || o.store === "intro") && !s.kit_state) throw "As opções de abertura ficam nos registros do kit (Backups\\state.json): instale o kit (Kit > Instalar) primeiro.";
  }
}

/** O modo do upscaler so com um upscaler da camada (options.rs upscaler_modes). */
function checkMode(id: string, v: string | null): string | null {
  const o = OPT_BY_ID.get(id)!;
  if (v === null || o.key !== "upscaler_mode") return v;
  return upscalerModes(o, ini["settings:upscaler"] ?? null).includes(v) ? v : null;
}

function put(id: string, v: string | null) {
  const o = OPT_BY_ID.get(id)!;
  hist[id] = cur(id);
  if (id === "controls:profile") {
    // como o F10 (e o backend): Modern tira todas as teclas, Classic grava o Classic PC; padrao = Classic
    const p = v ?? "classic";
    if (p !== "custom") for (const k of Object.keys(ini)) if (MODERN_BIND(k)) delete ini[k];
    if (p === "classic") Object.assign(ini, CLASSIC_SOME);
    ini[id] = p;
    return;
  }
  if (o.store === "env") { const k = o.envName ?? o.key; if (v === null) delete env[k]; else env[k] = v; }
  else if (o.store === "intro") intro = v === "1" ? "1" : null;
  else if (v === null) { if (o.store === "settings" && ini[id] !== undefined) ini[id] = "default"; else delete ini[id]; }
  else ini[id] = v;
}

export function mockOptionsSet(id: string, value: string): OptionsStatus {
  guard([id]);
  const o = OPT_BY_ID.get(id)!;
  const v = checkMode(id, checkValue(o, value));
  if (v === null) throw `Valor que o jogo não aceita em ${id}: ${value}`;
  put(id, v);
  return mockOptionsStatus();
}

/** "Ray tracing" (rt.rs, sem o registro do que foi trocado): Automatico abaixa so as sombras do sol em
 *  equilibrado/desempenho, Ligado poe os valores do console, Desligado desliga (LARP_RT so na build nativa). */
export function mockRtApply(mode: "auto" | "on" | "off"): OptionsStatus {
  const m = ini["settings:upscaler_mode"] ?? "default";
  const lowers = ini["settings:upscaler"] !== "off" && ["default", "balanced", "performance", "ultra performance"].includes(m);
  if (mode === "off") {
    put("settings:rt_directional_shadows", "low"); put("settings:rt_local_shadows", "low");
    put("settings:rt_lod_light_shadows", "off"); put("settings:rt_dynamic_shadows", "off");
    if (native()) put("env:LARP_RT", "off");
  } else {
    if (cur("env:LARP_RT") !== null) put("env:LARP_RT", null);
    if (mode === "on") for (const id of ["settings:rt_local_shadows", "settings:rt_lod_light_shadows", "settings:rt_dynamic_shadows"]) if (cur(id) !== null && cur(id) !== "default") put(id, null);
    put("settings:rt_directional_shadows", mode === "auto" && lowers ? "low" : null);
  }
  return mockOptionsStatus();
}

/** Lote: confere tudo antes (mesmas recusas do backend), depois aplica na ordem. */
export function mockOptionsApply(changes: OptChange[]): OptionsStatus {
  if (!changes.length || new Set(changes.map((c) => c.id)).size !== changes.length) throw "lote de opções vazio ou repetido";
  guard(changes.filter((c) => c.op !== "default").map((c) => c.id));
  guard(changes.filter((c) => c.op === "default").map((c) => c.id), true);
  const plan = changes.map((c) => {
    if (c.op !== "set") {
      if (c.op === "previous" && !(c.id in hist)) throw `${c.id}: nada para desfazer.`;
      return { id: c.id, v: c.op === "previous" ? hist[c.id] : null };
    }
    const v = checkMode(c.id, checkValue(OPT_BY_ID.get(c.id)!, c.value));
    if (v === null) throw `Valor que o jogo não aceita em ${c.id}: ${c.value}`;
    return { id: c.id, v };
  });
  for (const p of plan) put(p.id, p.v);
  return mockOptionsStatus();
}

export function mockOptionsReset(ids: string[], mode: "default" | "previous"): OptionsStatus {
  guard(ids, mode === "default");
  for (const id of ids) {
    if (mode === "previous") {
      if (!(id in hist)) throw `${id}: nada para desfazer.`;
      put(id, hist[id]);
    } else put(id, null);
  }
  return mockOptionsStatus();
}

/** Geracao de quadros (options_set_frame_generation): o mesmo lote do backend (fgPlan = options.rs fg_changes);
 *  voltar do XeSS para DLSS devolve as duas linhas do menu que o XeSS gravou (como options.rs fg_menu_back). */
const menuBeforeXess: Record<string, string | null> = {};
export function mockOptionsFrameGen(tech: string, mult: string | null): OptionsStatus {
  if (!FG_TECHS.includes(tech as FgTech)) throw `Geração de quadros desconhecida: ${tech}.`;
  const plan = fgPlan(tech as FgTech, mult, cur);
  const st = mockOptionsApply(Object.entries(plan).map(([id, v]) => (v === null ? { id, op: "default" as const } : { id, op: "set" as const, value: v })));
  const gen = plan["settings:frame_generator"];
  if (gen === "xess") {
    for (const [k, v] of [["menu:mfg_unlocker", "0"], ["menu:fg_backend", "ngx"]] as const) {
      if (ini[k] !== v) { menuBeforeXess[k] = ini[k] ?? null; ini[k] = v; }
    }
  } else if (gen === "dlss") {
    for (const [k, v] of [["menu:mfg_unlocker", "0"], ["menu:fg_backend", "ngx"]] as const) {
      if (k in menuBeforeXess && ini[k] === v) { const p = menuBeforeXess[k]; if (p === null) delete ini[k]; else ini[k] = p; delete menuBeforeXess[k]; }
    }
  }
  return gen ? mockOptionsStatus() : st;
}
