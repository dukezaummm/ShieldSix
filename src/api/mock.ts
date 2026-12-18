// Backend de mentira para desenvolver a tela no navegador (npm run dev), sem Tauri.
// Segue o contrato: mesmos comandos, mesmos eventos, mesmos erros em texto.
import {
  MOCK_KIT, MOCK_PROFILES, SPECS, buildSession, genSamples, liveSpec, logLines, mockUpdate, summarize,
} from "./mockData";
import { mockCompare } from "./mockAbtest";
import type {
  AbPlan,
  AutoPrepLast,
  AutoPrepStatus,
  AutoTuneStatus,
  ActionResult, AppInfo, Args, Backend, BuildIdentity, CommandName, EventMap, EventName, GameCheck, GameDirStatus, GameProblem, KitAction, KitStatus, KitStreamBudget, KitConsole, ConsoleChoice, SeriesXFit, NativeOffer, PlayMode,
  Pad, Prefs, Profile, Ret, Session, SetupTech, SetupTechId, UpdateInfo, HeapMb, StreamBudget,
} from "./types";
import { CONSOLES, STREAM_BUDGETS } from "./types";
import { downloadText, localIso, sessionMarkdown, tzOffset } from "../lib/mdExport";
import { mockModsCatalog, mockModsInstall, mockModsList, mockModsRemove, mockModsRollback, mockModsUpdate } from "./mockMods";
import { mockPcFix, mockPcSetup, mockPcUndo } from "./mockPcSetup";
import { mockCompPlan, mockCompRestore, mockCompUndo, mockCompUpdate, mockComponents } from "./mockComponents";
import { mockOptionsApply, mockOptionsFrameGen, mockOptionsReset, mockOptionsSet, mockOptionsStatus, mockRtApply, mockTuned, mockTweakLines } from "./mockOptions";
import { mockWallAdd, mockWallData, mockWallList, mockWallRemove } from "./mockWallpapers";
import { mockCrashBrief, mockCrashText, mockImportApply, mockImportLast, mockImportPlan, mockImportUndo, mockMemoryCheck, mockSavesRestore, mockSavesStatus } from "./mockSaves";
import type { RuntimeItem, RuntimeOutcome, RuntimesStatus } from "./runtimes";

const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));
const mockFlag = (v: string) => typeof location !== "undefined" && new URLSearchParams(location.search).getAll("mock").includes(v);
const MOCK_GAME_DIR = "D:\\Jogos\\Titulo";
/** Texto de cada GameProblem (o mesmo de onboard::problem_text no Rust). */
const PICK_AGAIN = "Escolha a pasta da sua cópia do jogo (com game_scarlett_master.exe).";
function mockProblemText(code: GameProblem, missing: string | null): string {
  switch (code) {
    case "exe_missing": return `Esta pasta não tem o game_scarlett_master.exe. ${PICK_AGAIN}`;
    case "exe_cloud": return "O game_scarlett_master.exe desta pasta está só na nuvem (OneDrive, arquivo sob demanda). Marque a pasta como \"Sempre manter neste dispositivo\" ou copie o jogo para fora do OneDrive.";
    case "exe_small": return `O game_scarlett_master.exe desta pasta tem menos de 1 MB: não é o programa do jogo. ${PICK_AGAIN}`;
    case "exe_unreadable": return `Esta pasta não tem uma cópia do jogo que o ShieldSix consegue abrir. ${PICK_AGAIN}`;
    case "files_missing": return `Faltam arquivos do jogo nesta pasta: ${missing ?? ""}. Sem eles o jogo fecha ao abrir. ${PICK_AGAIN}`;
    case "bracket": return "O jogo não abre de pastas com [ ou ] no caminho. Renomeie a pasta (sem colchetes) e escolha de novo.";
    case "launch_unreadable": return "A pasta do jogo foi salva num formato que o ShieldSix não lê direito. Escolha a pasta do jogo de novo para salvar outra vez.";
    case "not_set": return "A pasta do jogo não está configurada.";
  }
}
/**
 * No mock a pasta do jogo e valida quando nao e a do LARP e nao tem [ ou ].
 * Nomes com "nuvem", "pequeno", "ilegivel" ou "incompleto" simulam os outros problemas da checagem funda.
 */
function mockGame(path: string): GameCheck {
  const dir = path.trim().replace(/^"|"$/g, "").replace(/\\+$/, "");
  const low = dir.toLowerCase();
  const problem: GameProblem | null = !dir || /larp/.test(low) ? "exe_missing"
    : /[[\]]/.test(dir) ? "bracket"
    : /nuvem/.test(low) ? "exe_cloud"
    : /pequeno/.test(low) ? "exe_small"
    : /ilegivel/.test(low) ? "exe_unreadable"
    : /incompleto/.test(low) ? "files_missing"
    : null;
  const exe = problem !== "exe_missing" && problem !== "bracket";
  const missing = problem === "files_missing" ? "appdata0.rpf" : null;
  return { dir, exe, config: exe, valid: problem === null, problem, missing };
}

// ---------- eventos ----------
type Listener<E extends EventName> = (p: EventMap[E]) => void;
const listeners: { [E in EventName]: Set<Listener<E>> } = {
  "kit-output": new Set(),
  "game-state": new Set(),
  "perf-sample": new Set(),
  "game-exit": new Set(),
  "game-crash": new Set(),
  "crash-report": new Set(),
  "launcher-update-progress": new Set(),
  "dist-synced": new Set(),
  "quit-ask": new Set(),
  "show-home": new Set(),
  "autotune-changed": new Set(),
};
// gancho do modo navegador: simula eventos da janela (bandeja) nos testes da tela
if (typeof window !== "undefined") (window as unknown as { __mockEmit?: (n: EventName, p: unknown) => void }).__mockEmit = (n, p) => emit(n, p as never);
function emit<E extends EventName>(name: E, payload: EventMap[E]) {
  const set: Set<Listener<E>> = listeners[name];
  set.forEach((cb) => cb(payload));
}

// ---------- estado ----------
const PREFS_KEY = "shieldsix_mock_prefs";
const defaultPrefs: Prefs = {
  lang: "pt", close_on_play: false, live_monitor: true, larp_dir: "C:\\Jogos\\Larp",
  check_updates: true, vault_dir: null, onboarded: false, save_backup: true,
};
function loadPrefs(): Prefs {
  try {
    const raw = localStorage.getItem(PREFS_KEY);
    if (raw) return { ...defaultPrefs, ...(JSON.parse(raw) as Partial<Prefs>) };
  } catch { /* localStorage indisponivel: usa o padrao */ }
  return { ...defaultPrefs };
}

const state = {
  prefs: loadPrefs(),
  kit: structuredClone(MOCK_KIT) as KitStatus,
  profiles: structuredClone(MOCK_PROFILES) as Profile[],
  // ?mock=tests0 tira as sessoes de teste; ?mock=tests2 deixa so A e B (capturas da aba Testes)
  sessions: SPECS.filter((s) => !(mockFlag("tests0") && s.label.startsWith("teste-ryzen-"))
    && !(mockFlag("tests2") && s.label.startsWith("teste-ryzen-3"))).map(buildSession) as Session[],
  update: mockUpdate() as UpdateInfo,
  running: false,
  padSdl: false,
  liveSession: null as Session | null,
  installedNative: true,
  /** "Voltar ao LARP oficial" pedido (state.json nativeOptOut): nada poe a build do ShieldSix de volta sozinho */
  optedOut: false,
  rebuilding: false,
  vaultSynced: null as string | null,
  distDone: false,
  pkgProg: null as { id: string; done: number; total: number | null } | null,
  cacheAway: null as string | null,
  gameDir: null as string | null,
  autotune: mockAutoTune(),
  // Comparar A/B: ?mock=abwait = teste esperando a proxima partida; ?mock=abready = teste pronto (A e B)
  abPlan: (mockFlag("abready") ? { a: "20261208-202211-teste-ryzen-1-8threads", at: "2026-12-08T20:30:00", b: "20261208-203540-teste-ryzen-2-6threads" }
    : mockFlag("abwait") ? { a: "20261208-203540-teste-ryzen-2-6threads", at: "2026-12-14T19:05:00", b: null } : null) as AbPlan | null,
};

// o passo de streaming do mock esta gravado no options.ini (a linha das Opcoes mostra Automatico: 3000 MB)
for (const a of state.autotune.enabled ? state.autotune.active : []) if (a.knob === "stream") mockTuned("options:stream_budget", a.value);

/** Ajuste automatico do mock: uma decisao recente (memoria de video curta em duas partidas) e o ajuste
 *  esperando a proxima partida. ?mock=autotune0: nada decidido ainda; ?mock=autotuneoff: desligado. */
function mockAutoTune(): AutoTuneStatus {
  const change = {
    at: "2026-12-13T23:58:12", kind: "change" as const, knob: "stream", from: null, to: "3000",
    sessions: ["20261213-222832", "20261213-235014"],
    msg: {
      pt: "Reduzimos o uso de memória de vídeo para texturas porque ela faltou nas duas últimas partidas.",
      en: "We lowered the video memory used for textures because it ran short in the last two games.",
    },
  };
  if (mockFlag("autotune0")) return { enabled: true, last: null, active: [], pending: false, counted: 1, history: [] };
  // ?mock=autotunequiet: duas partidas parecidas lidas e nada a ajustar
  if (mockFlag("autotunequiet")) return { enabled: true, last: null, active: [], pending: false, counted: 2, history: [] };
  if (mockFlag("autotuneoff")) {
    const off = { at: "2026-12-14T09:10:00", kind: "off" as const, knob: null, from: null, to: null, sessions: [], msg: { pt: "Ajuste automático desligado: tudo voltou ao que era antes.", en: "Automatic adjustment off: everything is back as it was." } };
    return { enabled: false, last: off, active: [], pending: false, counted: 0, history: [off, change] };
  }
  // ?mock=suggest: a placa ficou no limite nas ultimas partidas: o perfil "Console equilibrado" e oferecido
  const suggest = mockFlag("suggest")
    ? { profile: "console", why: { pt: "Nas últimas partidas a placa ficou no limite e o jogo rodou abaixo de 60 quadros por segundo.", en: "In the last games the card was at its limit and the game ran under 60 frames per second." } }
    : null;
  return {
    enabled: true, last: change, pending: true, counted: 0, history: [change], suggest,
    active: [{ knob: "stream", value: "3000", text: { pt: "Memória de vídeo para texturas: 3000 MB", en: "Video memory for textures: 3000 MB" } }],
  };
}

/** Como o kit real: sem a build nativa os perfis 6, 7 e 8 ficam indisponiveis. */
function setNative(on: boolean) {
  state.kit = {
    ...state.kit, native_stage: on ? "C" : null, native_sha256: on ? MOCK_NATIVE_SHA : null,
    capabilities: { ...state.kit.capabilities, xess_sr: on, xefg_native: on },
  };
  state.installedNative = on;
  state.profiles = state.profiles.map((p) => (/^[678]-/.test(p.id)
    ? { ...p, available: on, blocked_reason: on ? null : `this install lacks: ${p.requires.filter((r) => r === "xess_sr" || r === "xefg_native").join(", ")} (build nativa)` }
    : p));
}
const MOCK_NATIVE_SHA = "91A75A00B8F8AD46126D45ECE92565A7FB4B3C51FDE1D4E63FDC8BCA3B97FFA5";
// ?mock=official: LARP v1.3.0 oficial recem-baixado (build nativa do kit serve, ainda nao instalada)
// ?mock=official131: LARP de outra versao (a build nativa do kit nao serve)
const OFFICIAL_131 = mockFlag("official131");
if (mockFlag("official") || OFFICIAL_131) {
  setNative(false);
  // exe oficial: nenhuma etapa nativa registrada (o cartao de Atualizacoes volta a oferecer Instalar)
  state.update.native_stage = null;
  state.profiles = state.profiles.map((p) => ({ ...p, active: p.id === "5-xess-fg" }));
  state.kit = {
    ...state.kit, profile: "5-xess-fg", official_kept: false,
    installed_build: OFFICIAL_131 ? "LarpCity v1.3.1 - Windows NVIDIA (UPDATE)" : state.kit.installed_build,
    settings: { ...state.kit.settings, upscaler: "dlss", frame_generator: "xemfg", frame_generation: "2x" },
  };
}
// ?mock=amd e ?mock=igpu: o kit le outra placa (as capacidades da NVIDIA somem, os perfis NVIDIA ficam bloqueados)
if (mockFlag("amd") || mockFlag("igpu")) {
  const igpu = mockFlag("igpu");
  const caps: Record<string, boolean> = { ...state.kit.capabilities, nvidia: false, nvidia_rtx: false, dlss: false, streamline: false, amd: !igpu, igpu };
  state.kit = {
    ...state.kit, capabilities: caps, recommended: "0-fsr-sem-fg", recommended_heap_mb: null,
    gpu: igpu ? { vendor: "intel", name: "Intel(R) UHD Graphics 770", vram_mb: 128, driver: null, hags: "unknown" }
      : { vendor: "amd", name: "AMD Radeon RX 6700 XT", vram_mb: 12272, driver: null, hags: "on" },
  };
  state.profiles = state.profiles.map((p) => {
    const miss = p.requires.filter((r) => !caps[r]);
    return miss.length ? { ...p, available: false, active: false, blocked_reason: miss.some((r) => r.startsWith("nvidia")) ? `Precisa de placa NVIDIA RTX (esta e ${state.kit.gpu?.name})` : `this install lacks: ${miss.join(", ")}` } : p;
  });
}
// ?mock=hags: HAGS desligado e driver antigo (os avisos que o kit da para os perfis com Streamline)
if (mockFlag("hags")) {
  const w = [
    "Agendamento de GPU acelerado por hardware (HAGS) esta desligado: a geracao de quadros do DLSS pelo Streamline precisa dele. Ligue em Configuracoes > Sistema > Tela > Elementos graficos e reinicie o PC.",
    "Driver NVIDIA 552.44 e anterior ao 566: o DLSS 310 do Streamline pede 566 ou mais novo. Atualize pelo site da NVIDIA ou pelo app NVIDIA.",
  ];
  state.kit = { ...state.kit, gpu: { ...state.kit.gpu!, driver: "552.44", hags: "off" } };
  state.profiles = state.profiles.map((p) => (p.requires.includes("streamline") ? { ...p, warnings: w } : p));
  state.kit = { ...state.kit, warnings: state.profiles.find((p) => p.id === state.kit.profile)?.warnings ?? [] };
}
// ?mock=hybrid: o aviso de duas placas com o monitor na integrada (perfil com XeSS-FG), dispensavel no Inicio
if (mockFlag("hybrid")) {
  const w = ["Duas placas e o monitor na integrada (saida da placa-mae): o jogo e a geracao de quadros funcionam igual, mas a latencia so cai com o monitor ligado na saida da placa de video."];
  state.kit = { ...state.kit, warnings: [...(state.kit.warnings ?? []), ...w] };
}
// ?mock=tweakoff: o ajuste extra de desempenho desligado (modo quality, distancia 1)
if (mockFlag("tweakoff")) {
  state.kit = {
    ...state.kit, settings: { ...state.kit.settings, upscaler_mode: "quality", object_detail_distance: "1" },
    tweaks: (state.kit.tweaks ?? []).map((t) => ({ ...t, on: false, values: { upscaler_mode: "quality", object_detail_distance: "1" }, previous: { upscaler_mode: "quality", object_detail_distance: "1" } })),
  };
}
/** stream_budget como o duke.ps1 calcula (Get-StreamBudgetInfo): recomendado default em toda placa; um numero abaixo do pool do jogo (3977 MB Series S, 6236 Series X) escala texturas e geometria para baixo. */
function mockStreamBudget(current: string, vram: number, chosen: boolean, previous: string | null, console: ConsoleChoice = "series-s"): KitStreamBudget {
  const own = console === "series-x" ? 6236 : 3977;
  const rec = "default";
  let eff = own, source: KitStreamBudget["effective_source"] = "title", noEffect = false;
  const n = Number(current);
  if (current !== "default" && n > 0) { if (n < own) { eff = n; source = "asked"; } else noEffect = true; }
  else if (current === "default" && vram > 0 && vram < 10240 && Math.floor(vram / 3) < own) { eff = Math.floor(vram / 3); source = "auto"; }
  return {
    current, valid_choice: (STREAM_BUDGETS as readonly string[]).includes(current), recommended: rec, vram_mb: vram || null,
    console, title_own_mb: own, title_own_mb_series_x: 6236, effective_mb: eff, effective_source: source, no_effect: noEffect, chosen_by_kit: chosen, previous,
  };
}
/** console como o duke.ps1 calcula (Get-ConsoleInfo / Get-SeriesXFit): Series S salvo se o Series X foi escolhido. */
function mockConsole(current: ConsoleChoice, vram: number, chosen: boolean, igpu = false): KitConsole {
  const fit: SeriesXFit = igpu ? "blocked" : vram <= 0 ? "unknown" : vram >= 15000 ? "recommended" : vram >= 11000 ? "possible" : "not_recommended";
  return {
    current, chosen_by_kit: chosen, recommended: fit === "recommended" ? "series-x" : "series-s", series_x_fit: fit, vram_mb: vram || null,
    title_stream_mb: current === "series-x" ? 6236 : 3977, menu_console: null, menu_overrides: false,
  };
}
// ?mock=vram8: placa de 8 GB (recomendado 2500; no padrao o LARP pega um terco sozinho; Series X nao recomendado)
if (mockFlag("vram8")) {
  state.kit = { ...state.kit, gpu: { ...state.kit.gpu!, name: "NVIDIA GeForce RTX 3070", vram_mb: 8192 }, stream_budget: mockStreamBudget("default", 8192, false, null), console: mockConsole("series-s", 8192, false) };
}
// ?mock=vram16: placa de 16 GB (Series X recomendado; o padrao continua Series S)
if (mockFlag("vram16")) {
  state.kit = { ...state.kit, gpu: { ...state.kit.gpu!, name: "NVIDIA GeForce RTX 4080", vram_mb: 16376 }, stream_budget: mockStreamBudget("default", 16376, false, null), console: mockConsole("series-s", 16376, false) };
}
// ?mock=igpu: graficos integrados (Series X bloqueado)
if (mockFlag("igpu")) {
  state.kit = { ...state.kit, gpu: { ...state.kit.gpu!, vendor: "intel", name: "Intel(R) UHD Graphics 770", vram_mb: 128 }, console: mockConsole("series-s", 128, false, true) };
}
// ?mock=seriesx: o Series X ja escolhido (o orcamento do jogo passa a 6236 MB)
if (mockFlag("seriesx")) {
  const vram = state.kit.gpu?.vram_mb ?? 0;
  state.kit = { ...state.kit, stream_budget: mockStreamBudget(state.kit.stream_budget?.current ?? "default", vram, false, null, "series-x"), console: mockConsole("series-x", vram, true) };
}
// ?mock=firstrun: o jogo nunca rodou nesta pasta (sem settings.ini); fecha o jogo uma vez e as configuracoes aparecem
// ?mock=gamebad: a pasta do jogo salva nao passa na checagem funda (Jogar recusa com o motivo)
if (mockFlag("gamebad")) state.gameDir = "D:\\Jogos\\Titulo incompleto";
if (mockFlag("firstrun")) state.kit = { ...state.kit, needs_first_run: true };
// ?mock=kitproblems: verificacao com falhas que o Reaplicar kit corrige
if (mockFlag("kitproblems")) {
  const checks = state.kit.checks.map((c) => c.text.startsWith("libxess.dll") ? { level: "fail" as const, text: "libxess.dll ausente na pasta bin" }
    : c.text.startsWith("settings.ini") ? { level: "warn" as const, text: "settings.ini: Upscaler diferente do perfil (FSR)" } : c);
  state.kit = { ...state.kit, checks, ok: checks.filter((c) => c.level === "ok").length, warn: checks.filter((c) => c.level === "warn").length, fail: checks.filter((c) => c.level === "fail").length };
}
// ?mock=xessother: build nativa no lugar, mas o perfil em uso e outro (5): a linha XeSS 2x oferece "Ativar"
if (mockFlag("xessother")) {
  state.profiles = state.profiles.map((p) => ({ ...p, active: p.id === "5-xess-fg" }));
  state.kit = { ...state.kit, profile: "5-xess-fg", recommended: "7-intel-nativo", settings: { ...state.kit.settings, upscaler: "dlss", frame_generator: "dlss", frame_generation: "2x" }, menu: { mfg_unlocker: "1", fg_backend: "streamline" }, xemfg_standalone: "1" };
}
// ?mock=nodp4a: GTX 970 (Maxwell, sem DP4a): o XeSS da Intel nao roda; os perfis 7 e 8 recusados pelo kit
if (mockFlag("nodp4a")) {
  const caps: Record<string, boolean> = { ...state.kit.capabilities, nvidia_rtx: false, dlss: false, streamline: false, dp4a: false, xess_sr: false, xefg_native: false };
  state.installedNative = false;
  state.kit = {
    ...state.kit, capabilities: caps, native_stage: null, native_sha256: null, profile: "4-fsr-fg", recommended: "4-fsr-fg", recommended_heap_mb: 1024,
    gpu: { vendor: "nvidia", name: "NVIDIA GeForce GTX 970", vram_mb: 4096, driver: "576.88", hags: "on" },
    settings: { ...state.kit.settings, upscaler: "fsr", frame_generator: "fsr", frame_generation: "2x" },
    stream_budget: mockStreamBudget("default", 4096, false, null), console: mockConsole("series-s", 4096, false),
  };
  const dp = "Precisa de placa com DP4a (NVIDIA GTX 10 / Pascal ou mais nova): GTX 9xx (Maxwell) e mais velhas nao rodam o XeSS da Intel";
  state.profiles = state.profiles.map((p) => {
    const req = /^[78]-/.test(p.id) ? [...p.requires.filter((r) => r !== "dp4a"), "dp4a"] : p.requires;
    const miss = req.filter((r) => !caps[r]);
    return { ...p, requires: req, active: p.id === "4-fsr-fg", available: !miss.length, blocked_reason: miss.length ? (miss.includes("dp4a") ? dp : `this install lacks: ${miss.join(", ")}`) : null };
  });
}
// ?mock=kitok: verificacao do kit sem avisos nem falhas
if (mockFlag("kitok")) {
  const checks = state.kit.checks.filter((c) => c.level === "ok" || c.level === "info");
  state.kit = { ...state.kit, checks, ok: checks.filter((c) => c.level === "ok").length, warn: 0, fail: 0 };
}

// Compatibilidade pela VERSAO da pasta (BUILD.txt + arquivos-chave), como o backend: qualquer exe
// (oficial, personalizado) numa pasta v1.3.0 recebe a build do ShieldSix no primeiro perfil.
// ?mock=official131: LARP v1.3.1 (outra versao: o exe nao e tocado, 7 e 8 indisponiveis com o motivo)
// ?mock=optout: o dono voltou ao LARP oficial (7 e 8 indisponiveis ate instalar de novo em Kit)
// ?mock=heal: o atualizador do LARP trocou o exe; na abertura a build volta com um aviso calmo
let healing = false;
const MOCK_LINE = OFFICIAL_131 ? "LarpCity v1.3.1 - Windows NVIDIA (UPDATE)" : "LarpCity v1.3.0 - Windows NVIDIA (UPDATE)";
function nativeOffer(): NativeOffer {
  const v131 = OFFICIAL_131;
  const compatible = !v131;
  const ok = !state.installedNative && compatible && !state.optedOut;
  return {
    ok, in_place: state.installedNative, has_builds: true, compatible, opted_out: state.optedOut,
    reason: compatible ? null : "Sua versão é v1.3.1; a build do ShieldSix é para v1.3.0. Nada foi mudado no larp.exe.",
    build_line: MOCK_LINE, missing_files: [],
    folder: v131 ? null : "etapa-C-xefg-xell", stage: v131 ? null : "C",
    for_version: "v1.3.0", installed_version: v131 ? "v1.3.1" : "v1.3.0",
    file: "bin\\larp.exe", bytes: v131 ? null : 18115072, sha256: v131 ? null : MOCK_NATIVE_SHA, source: !v131,
    // como o XeSS\MANIFEST.json do kit (as mesmas DLLs do pacote oficial da Intel v3.0.2)
    dll_origin: "https://github.com/intel/xess v3.0.2",
    dlls: [
      { name: "libxess_fg.dll", component: "XeSS-FG (frame generation)", version: "1.3.1.78", bytes: 22957432, sha256: "EC5E0C65E075570C6EDE72618BB666D0BE0C2E10B2EA9762C0FE8CB8E375AB27", signer: "Intel Corporation" },
      { name: "libxell.dll", component: "XeLL (low latency)", version: "1.3.2.10", bytes: 415368, sha256: "D2030DCD694FDA8F2EC7E044B13E6DB8F0B56D4BA9113A5EFAD334E3F3DED8C7", signer: "Intel Corporation" },
      { name: "libxess.dll", component: "XeSS-SR (upscaling)", version: "2.0.2.68", bytes: 77795704, sha256: "251659DD84A3E84DE67C886A4186E01F3ECA49B00641906FE38BB6B807E5D5B7", signer: "Intel Corporation" },
    ],
  };
}

// ?mock=build-unknown: larp.exe personalizado (hash desconhecido, BUILD.txt diz v1.3.0)
// ?mock=build-native: a build nativa C do kit no lugar (o padrao do mock tambem, enquanto installedNative)
const MOCK_OFFICIAL_SHA = "486050EC3B81A4688138F298DB549116249FFE67E558EEB55B51638903C4115C";
const MOCK_CUSTOM_SHA = "ABCD1234E5F60718293A4B5C6D7E8F90112233445566778899AABBCCDDEEFF00";
function buildOf(kind: "official" | "native" | "unknown", version = "v1.3.0"): BuildIdentity {
  const sha = kind === "native" ? MOCK_NATIVE_SHA : kind === "official" ? MOCK_OFFICIAL_SHA : MOCK_CUSTOM_SHA;
  const base = { sha256: sha, short: sha.slice(0, 8), variant: "nvidia", accepted: false, build_txt: version };
  if (kind === "native") {
    const stage = state.update.native_stage ?? "C";
    const features = stage === "A" ? "XeSS-SR" : "XeSS-FG + XeLL";
    return { ...base, kind, version, stage, features, accepted: stage === "C", label: `Nativa ${stage} (${features}) sobre ${version}` };
  }
  if (kind === "official") return { ...base, kind, version, stage: null, features: null, label: `Oficial ${version}` };
  return { ...base, kind, version: null, variant: null, stage: null, features: null, label: `Personalizada (hash ${sha.slice(0, 8)})` };
}
function mockBuild(): BuildIdentity {
  if (mockFlag("build-unknown")) return buildOf("unknown");
  if (mockFlag("build-native")) return buildOf("native");
  const v = (state.update.installed ?? "1.3.0").replace(/^v?/, "v");
  return buildOf(state.installedNative ? "native" : "official", OFFICIAL_131 ? "v1.3.1" : v);
}
// As sessoes do mock: a mais antiga sem build registrada; com ?mock=build-unknown a segunda e personalizada.
state.sessions.forEach((s, i, all) => {
  s.summary.exe_build = i === all.length - 1 ? null : mockFlag("build-unknown") && i === 1 ? buildOf("unknown") : buildOf("native");
});
// Qualidade de cada sessao (o resumo novo grava): 1080p, XeSS em Desempenho, geracao de quadros so nas nativas
state.sessions.forEach((s) => {
  s.summary.settings = { resolution: "1920x1080", upscaler: "xess", upscaler_mode: "performance", frame_generation: s.summary.tech.frame_generator ? "2x" : "off" };
  // ?mock=abwarn: a C em 1440p e no modo Equilibrado (os avisos do Comparar A/B)
  if (mockFlag("abwarn") && s.summary.id.includes("teste-ryzen-3")) s.summary.settings = { ...s.summary.settings, resolution: "2560x1440", upscaler_mode: "balanced" };
});
// personalizada: nenhuma build nativa no lugar (o hash nao e de nenhuma), como no backend
if (mockFlag("build-unknown")) {
  setNative(false);
  state.update.native_stage = null;
  state.profiles = state.profiles.map((p) => ({ ...p, active: p.id === "5-xess-fg" }));
  state.kit = { ...state.kit, profile: "5-xess-fg" };
}
// ?mock=native-upd: build nativa C no lugar (Atualizacoes mostra a etapa)
// com calma ("aguarde a versao ShieldSix") e o Instalar fica no "Avancado"
// ?mock=optout: voltou ao LARP oficial pelo Kit
if (mockFlag("optout")) {
  setNative(false);
  state.optedOut = true;
  state.update.native_stage = null;
  state.profiles = state.profiles.map((p) => ({ ...p, active: p.id === "5-xess-fg" }));
  state.kit = { ...state.kit, profile: "5-xess-fg" };
}
// ?mock=heal: o atualizador do LARP pos o exe oficial de novo (mesma versao); a build volta na abertura
if (mockFlag("heal")) {
  setNative(false);
  state.update.native_stage = null;
}
if (mockFlag("native-upd")) {
  state.update.native_stage = "C";
}
state.update.build = mockBuild();

function gameStatus(): GameDirStatus {
  const l = state.prefs.larp_dir;
  return {
    larp_dir: l, file: l ? `${l}\\game-dir.txt` : null, file_exists: !!state.gameDir, saved: state.gameDir,
    saved_check: state.gameDir ? mockGame(state.gameDir) : null,
  };
}

function info(): AppInfo {
  const dir = state.prefs.larp_dir;
  return {
    version: "2.0.0-dev",
    larp_dir: dir,
    kit_dir: dir ? `${dir}\\DUKE-LARP-XESS` : null,
    larp_found: !!dir,
    // ?mock=nokit: pasta do LARP sem o kit (a tela Kit oferece Instalar kit)
    kit_found: !!dir && !mockFlag("nokit"),
    game_running: state.running,
    rebuilding: state.rebuilding,
    kit_busy: false,
    // ?mock=amd e ?mock=igpu simulam outras placas (portabilidade)
    ...(mockFlag("amd")
      ? { gpu: "AMD Radeon RX 6700 XT", vram_gb: 12, gpu_vendor: "amd" as const, gpu_vendor_id: 0x1002, vram_mb: 12272, gpu_integrated: false }
      : mockFlag("igpu")
        ? { gpu: "Intel(R) UHD Graphics 770", vram_gb: 0.1, gpu_vendor: "intel" as const, gpu_vendor_id: 0x8086, vram_mb: 128, gpu_integrated: true }
        : { gpu: "NVIDIA GeForce RTX 3060", vram_gb: 12, gpu_vendor: "nvidia" as const, gpu_vendor_id: 0x10de, vram_mb: 12288, gpu_integrated: false }),
    // ?mock=cpu8 e ?mock=cpu4 simulam outros processadores (aba Testes)
    ...(mockFlag("cpu8")
      ? { cpu: "AMD Ryzen 7 5800X3D 8-Core Processor", threads: 16, cores: 8 }
      : mockFlag("cpu4")
        ? { cpu: "Intel(R) Core(TM) i3-10100F CPU @ 3.60GHz", threads: 8, cores: 4 }
        : { cpu: "AMD Ryzen 5 5500", threads: 12, cores: 6 }),
    gpus: mockFlag("hybrid") ? ["AMD Radeon(TM) Graphics", "NVIDIA GeForce RTX 3060"] : undefined,
    ram_gb: 16,
    build: dir ? mockBuild() : null,
  };
}

function ok(output: string): ActionResult { return { ok: true, exit_code: 0, output, outcome: "ok", note: null }; }

/** Bytes do cache de shaders de mentira (12 GB, como o PC do dono). */
let mockShaderCache = 12_400_000_000;

/** Preparar shaders sozinho do mock. ?mock=prep: versao nova, contagem para comecar sozinho;
 *  ?mock=prepon: preparando em segundo plano (perto de 40%); ?mock=prepoff: desligado, so a oferta. */
const mockPrep = {
  enabled: !mockFlag("prepoff"),
  pending: mockFlag("prep") || mockFlag("prepon") || mockFlag("prepoff"),
  startedAt: mockFlag("prepon") ? Date.now() - 10_000 : null as number | null,
  dismissed: false,
  expected: 24 as number | null,
  last: null as AutoPrepLast | null,
};
function prepFinish(state_: AutoPrepLast["state"], secs: number) {
  mockPrep.startedAt = null;
  if (state_ === "done") { mockPrep.pending = false; mockPrep.expected = secs; }
  mockPrep.last = { seq: (mockPrep.last?.seq ?? 0) + 1, state: state_, secs, made: state_ === "done" ? 12_480 : null, message: null, code_text: null, pipelines_done: state_ === "done" };
}
function prepStatus(): AutoPrepStatus {
  if (mockPrep.startedAt !== null && mockPrep.expected && Date.now() - mockPrep.startedAt >= mockPrep.expected * 1000 && !mockFlag("prepon")) {
    prepFinish("done", mockPrep.expected);
  }
  const running = mockPrep.startedAt !== null;
  const elapsed = running ? Math.floor((Date.now() - mockPrep.startedAt!) / 1000) : null;
  return {
    enabled: mockPrep.enabled, pending: mockPrep.pending, running, manual: false,
    auto: mockPrep.pending && mockPrep.enabled && !mockPrep.dismissed,
    can_start: mockPrep.pending && !running && !state.running, dismissed: mockPrep.dismissed,
    elapsed_s: elapsed, expected_s: mockPrep.expected,
    percent: elapsed !== null && mockPrep.expected ? Math.min(95, Math.floor((elapsed * 100) / mockPrep.expected)) : null,
    queued: running ? 12_480 : null, last: mockPrep.last ? { ...mockPrep.last } : null,
  };
}

async function stream(action: EventMap["kit-output"]["action"], lines: string[], step = 140): Promise<string> {
  for (const line of lines) {
    await wait(step);
    emit("kit-output", { action, line });
  }
  return lines.join("\n");
}

const KIT_LINES: Record<KitAction, string[]> = {
  check: [
    "duke.ps1 check",
    "LARP: C:\\Jogos\\Larp (bin\\larp.exe ok, bin\\launch.ps1 ok)",
    "kit: 0.9.4",
    "build nativa: etapa A (forBuild 1.3.0)",
    "libxess.dll 2.1.0 ok",
    "libxess_fg.dll ok",
    "heap do driver: 1024 MB (aviso: 2048 recomendado)",
    "resultado: 6 ok, 2 avisos, 1 falha",
  ],
  update: ["duke.ps1 update", "lendo build.txt: LarpCity v1.3.0", "reaplicando perfil 7-intel-nativo", "settings.ini atualizado", "pronto"],
  native_install: ["duke.ps1 native install", "native build: stage C (etapa-C-xefg-xell)", "official exe kept: Backups\\larp-exe-original\\486050EC3B81A468\\larp.exe", "native build in place: bin\\larp.exe, unsigned, self-built", "pronto"],
  native_remove: ["duke.ps1 native remove", "official exe back in place: bin\\larp.exe (stage C removed)", "perfis 7 e 8 indisponiveis ate instalar a build do ShieldSix de novo; perfil volta para 5-xess-fg", "pronto"],
  diag: ["duke.ps1 diag", "build: LarpCity v1.3.0 - Windows NVIDIA (UPDATE)", "--- last run: setup", "--- warnings and errors: 3; most repeated:", "report: C:\\Jogos\\Larp\\DUKE-LARP-XESS\\Diagnostics\\diag-20261209-101500.txt"],
  export: ["duke.ps1 export", "packing 196 files, 158 MB (the Intel DLLs take a while)...", "exported: C:\\Jogos\\Larp\\DUKE-LARP-XESS-kit-20261209.zip", "  on the other PC: extract it into the Larp folder (it makes DUKE-LARP-XESS\\ there) and run INSTALAR-TUDO.bat"],
  restore: ["backups (put one back with: duke.ps1 restore -Name <name>):", "  20261209-033019      2026-12-09T03:30:19  4 file(s)  first install  <-- the first one", "  20261209-071435      2026-12-09T07:14:35  4 file(s)  before profile 7-intel-nativo"],
  rebuild: ["DUKE-LARP-XESS: reconstruir a build nativa (etapa C)", "[a] Conferindo ferramentas, disco e jogo", "[b] baixando o fonte", "[c] git apply --3way", "[d] cargo build --release", "[e] testes ok", "pronto: Fonte\\etapa-C-v1.3.0"],
};

// ---------- jogo ao vivo (simulado) ----------
const TEST_LABEL: Record<string, string> = {
  "ryzen-1": "teste-ryzen-1-8threads", "ryzen-2": "teste-ryzen-2-6threads", "ryzen-3": "teste-ryzen-3-5threads-async",
};
const TEST_THREADS: Record<string, number> = { "ryzen-1": 8, "ryzen-2": 6, "ryzen-3": 5 };

function stamp(d: Date) {
  const p = (x: number) => String(x).padStart(2, "0");
  return `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
}
function isoLocal(d: Date) {
  const p = (x: number) => String(x).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

async function runGame(mode: PlayMode) {
  const now = new Date();
  const label = mode.kind === "test" ? TEST_LABEL[mode.test] : `sessao-${stamp(now)}`;
  const id = `${stamp(now)}-${label}`;
  const spec = liveSpec(id, label, isoLocal(now), mode.kind === "test" ? TEST_THREADS[mode.test] : 8, now.getSeconds() + 7);
  const { samples, stutterWindows } = genSamples(spec);
  state.running = true;
  emit("game-state", { running: true, pid: 18244, started_at: isoLocal(now), mode });
  await wait(2500);
  // ?mock=early: fecha logo, sem amostras (como o jogo que cai ao abrir)
  for (const s of mockFlag("early") ? [] : samples) {
    if (!state.running) break;
    if (state.prefs.live_monitor) emit("perf-sample", s);
    await wait(1500);
  }
  const session = summarize(spec, samples, stutterWindows);
  session.summary.settings = { ...state.sessions[0]?.summary.settings };
  state.sessions.unshift(session);
  // "Testar um ajuste" esperando: esta partida (com mundo) vira a B
  if (state.abPlan && !state.abPlan.b && samples.length > 0 && state.abPlan.a !== session.summary.id) state.abPlan = { ...state.abPlan, b: session.summary.id };
  state.running = false;
  // a primeira abertura cria data\<id>\settings.ini
  state.kit = { ...state.kit, needs_first_run: false };
  emit("game-state", { running: false, pid: null, started_at: null, mode: null });
  const crash = mockCrashBrief();
  // ?mock=early: o jogo fechou ao abrir (sem janela, menos de 20 s)
  const early = mockFlag("early")
    ? { secs: 4, problem: null, missing: null, hint: null, detail: "Error: D3D12CreateDevice failed", message: "O jogo fechou ao abrir (4 s, sem chegar a mostrar a janela): último erro registrado: Error: D3D12CreateDevice failed" }
    : null;
  emit("game-exit", { code: crash?.exit_code ?? 0, session_id: session.summary.id, error: null, early });
  if (crash) {
    emit("game-crash", crash);
    if (state.prefs.crash_reports !== false) window.setTimeout(() => emit("crash-report", { id: crash.id, state: mockFlag("offline") ? "queued" : "sent" }), 900);
  }
}

// ?mock=crash / crash-exit / headless: o cartao do Inicio logo depois de abrir (como se o jogo tivesse acabado de fechar)
if (typeof window !== "undefined" && mockCrashBrief()) {
  window.setTimeout(() => {
    const c = mockCrashBrief();
    if (!c) return;
    emit("game-crash", c);
    // o relatorio vai ao time sozinho (?mock=offline: fica na fila)
    if (state.prefs.crash_reports !== false) window.setTimeout(() => emit("crash-report", { id: c.id, state: mockFlag("offline") ? "queued" : "sent" }), 900);
  }, 1500);
}

// ---------- runtimes ----------
// ?mock=rt-missing: Visual C++ x64 faltando (sem as copias em bin), WebView2 ok; "Instalar" resolve.
// ?mock=rt-bundled: Visual C++ velho no Windows, mas as copias em bin\ servem. ?mock=rt-ok (e o padrao): tudo instalado.
// ?mock=rt-uac: o pedido de administrador e recusado.
const RT_VC_URL = "https://aka.ms/vs/17/release/vc_redist.x64.exe";
const RT_WV_URL = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
let rtVc: { installed: string | null; bundled: string | null } | null = null;
function rtState() {
  if (!rtVc) rtVc = mockFlag("rt-missing") ? { installed: null, bundled: null }
    : mockFlag("rt-bundled") ? { installed: "14.38.33135.0", bundled: "14.50.35719.0" }
    : { installed: "14.51.36247.0", bundled: "14.50.35719.0" };
  return rtVc;
}
function mockRuntimes(): RuntimesStatus {
  const vc = rtState();
  const atLeast = (v: string | null) => !!v && Number(v.split(".")[1]) >= 44 && Number(v.split(".")[0]) >= 14;
  const vcStatus: RuntimeItem["status"] = atLeast(vc.installed) ? "ok" : atLeast(vc.bundled) ? "bundled" : vc.installed ? "old" : "missing";
  const items: RuntimeItem[] = [
    { id: "vcredist", required: true, needed_by: "larp", status: vcStatus, installed: vc.installed, min: "14.44", bundled: vc.bundled,
      source_url: RT_VC_URL, publisher: "Microsoft Corporation", file: "vc_redist.x64.exe", can_install: vcStatus !== "ok" },
    { id: "webview2", required: true, needed_by: "launcher", status: "ok", installed: "158.0.4370.61", min: null, bundled: null,
      source_url: RT_WV_URL, publisher: "Microsoft Corporation", file: "MicrosoftEdgeWebview2Setup.exe", can_install: false },
  ];
  const missing = items.filter((i) => i.required && (i.status === "missing" || i.status === "old")).length;
  return { items, missing_required: missing, game_running: state.running, busy: false };
}
function mockRuntimesInstall(ids: string[]): { results: RuntimeOutcome[]; status: RuntimesStatus } {
  const before = mockRuntimes();
  const want = ids.length ? ids : before.items.filter((i) => i.status === "missing" || i.status === "old").map((i) => i.id);
  const results = want.map((id): RuntimeOutcome => {
    if (state.running) return { id, ok: false, code: "game_running", detail: null, reboot: false };
    if (mockFlag("rt-uac")) return { id, ok: false, code: "cancelled", detail: null, reboot: false };
    if (id === "vcredist") { rtState().installed = "14.51.36247.0"; return { id, ok: true, code: "done", detail: null, reboot: false }; }
    if (id === "webview2") return { id, ok: true, code: "already", detail: null, reboot: false };
    return { id, ok: false, code: "unknown", detail: null, reboot: false };
  });
  return { results, status: mockRuntimes() };
}

// ---------- comandos ----------
type Handlers = { [K in CommandName]: (args: Args<K>) => Promise<Ret<K>> };

const handlers: Handlers = {
  async pcsetup_status() { await wait(250); return mockPcSetup(state.kit.heap_mb); },
  async pcsetup_fix({ fix }) { await wait(600); return mockPcFix(fix); },
  async pcsetup_undo({ fix }) { await wait(600); return mockPcUndo(fix); },
  async runtimes_status() { await wait(200); return mockRuntimes(); },
  async runtimes_install({ ids }) { await wait(1800); return mockRuntimesInstall(ids); },
  // ?mock=comp-missing / ?mock=comp-different: componentes faltando ou trocados
  async components_status() { await wait(300); return mockComponents(mockFlag("comp-missing"), mockFlag("comp-different")); },
  async components_open() { await wait(40); return null; },
  // ?mock=pad-foreign: outro SDL3.dll em bin
  async padsdl_status() {
    await wait(60);
    return mockFlag("pad-foreign")
      ? { state: "foreign" as const, installed: false, version: "3.4.22", available: true, wanted: true, why: "pad" as const, pad: "DualSense", kit_installed: true, opted_out: false }
      : { state: "kit" as const, installed: true, version: "3.4.22", available: true, wanted: true, why: "pad" as const, pad: "DualSense", kit_installed: true, opted_out: false };
  },
  // so os controles ligados (aba Mods): as mesmas flags do passo Controle
  async pads_now() {
    await wait(120);
    const kind = mockFlag("pad-xbox") ? "xbox" : mockFlag("pad-generic") ? "generic" : mockFlag("pad-none") ? null : "playstation";
    return (kind === "playstation" ? [{ kind, name: "DualSense" }] : kind === "xbox" ? [{ kind, name: "Xbox Series X|S" }] : kind === "generic" ? [{ kind, name: "XInput" }] : []) as Pad[];
  },
  // ?mock=pad-ps / pad-xbox / pad-generic / pad-none: o que esta ligado no passo Controle
  async pad_detect() {
    await wait(900);
    const kind = mockFlag("pad-xbox") ? "xbox" : mockFlag("pad-generic") ? "generic" : mockFlag("pad-none") ? null : "playstation";
    const pads = kind === "playstation" ? [{ kind, name: "DualSense" }] : kind === "xbox" ? [{ kind, name: "Xbox Series X|S" }] : kind === "generic" ? [{ kind, name: "XInput" }] : [];
    const inst = state.padSdl;
    return {
      pads: pads as Pad[],
      sdl: { state: inst ? "kit" as const : "absent" as const, installed: inst, version: "3.4.22", available: true, wanted: kind === "playstation", why: kind === "playstation" ? "pad" as const : null, pad: kind === "playstation" ? "DualSense" : null, kit_installed: true, opted_out: false },
      sha256: "6CFFCF8ABEA2D0368AC7685E1E9BDF02A4F8D02BC33F623801F5898DE70C9AA1", origin: "libsdl-org/SDL release-3.4.22, asset SDL3-3.4.22-win32-x64.zip",
      can_install: !inst && !state.running, can_remove: inst && !state.running,
    };
  },
  async padsdl_set({ on }) {
    await wait(700);
    state.padSdl = on;
    return ok(on ? "PlayStation controller support installed: bin\\SDL3.dll (SDL 3.4.22)" : "remove: bin\\SDL3.dll");
  },
  // ?mock=amd / rtx40 / gtx: a recomendacao por placa (a regra de verdade e a do mysetup.rs, com testes)
  async hw_recommend() {
    await wait(200);
    const amd = mockFlag("amd");
    const r40 = mockFlag("rtx40");
    const i = info();
    const vram = amd ? 16368 : i.vram_mb ?? 0;
    const rtx = !amd && /RTX/i.test(i.gpu);
    const profiles = amd ? ["4-fsr-fg", "11-fsr-xefg-nativo", "0-fsr-sem-fg"] : rtx ? ["7-intel-nativo", "5-xess-fg", "8-dlss-xefg-nativo", ...(r40 ? ["2-dlss-fg"] : []), "1-sem-fg", "4-fsr-fg", "0-fsr-sem-fg"] : ["4-fsr-fg", "0-fsr-sem-fg"];
    return {
      profiles, upscaler: amd ? "fsr" as const : rtx ? "xess" as const : "fsr" as const, frame_gen: amd ? "fsr" as const : rtx ? "xess" as const : "fsr" as const,
      quality: vram >= 10240 ? "quality" as const : vram >= 6144 ? "balanced" as const : "performance" as const,
      console: vram >= 15000 ? "series-x" as const : "series-s" as const,
      stream_budget: "default" as StreamBudget,
      heap_mb: amd ? null : (vram < 11000 ? 1024 : 2048) as HeapMb, rebar: null, world_density: i.threads > 0 && i.threads < 8 ? "75%" : null,
      picture: [
        { id: "settings:upscaler_sharpening", value: "0.3", keep: ["0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1"] },
        { id: "settings:global_illumination_quality", value: vram > 0 && vram < 8192 ? "medium" : "high", keep: [null, "medium", "high"] },
        { id: "settings:rt_local_shadows", value: "low", keep: [null, "low"] },
        ...(vram > 0 && vram < 9000 ? [vram < 7000 ? { id: "settings:texture_detail", value: "2 levels down", keep: ["2 levels down"] } : { id: "settings:texture_detail", value: "1 level down", keep: ["1 level down", "2 levels down"] }] : []),
        ...(vram > 0 && vram < 10240 ? [{ id: "settings:mirror_quality", value: "medium", keep: ["low", "medium"] }] : []),
      ],
      why: [rtx ? "rtx" : amd ? "amd" : "nvidia", ...(amd && vram >= 9000 ? ["amd_stream"] : [])],
    };
  },
  async components_restore_plan({ paths }) { await wait(200); return mockCompPlan(paths, state.running); },
  async components_restore({ paths }) { await wait(700); return mockCompRestore(paths, state.running); },
  async components_undo({ id }) { await wait(400); return mockCompUndo(id, state.running); },
  async components_upstream() { await wait(300); return false; },
  // ?mock=comp-update / ?mock=comp-published: pacote validado mais novo / release nova no GitHub
  async components_update({ package: p, release }) { await wait(900); return mockCompUpdate(p, release, state.running); },
  async options_status() { await wait(150); return mockOptionsStatus(); },
  async options_set({ id, value }) {
    await wait(200);
    const r = mockOptionsSet(id, value);
    // como o backend: com o modo do upscaler trocado, o "Ray tracing" em Automatico acompanha
    return id === "settings:upscaler_mode" ? mockRtApply(state.prefs.rt_mode ?? "auto") : r;
  },
  async rt_set_mode({ mode }) {
    await wait(200);
    if (state.running) throw "Feche o jogo antes de mudar opções do jogo.";
    state.prefs = { ...state.prefs, rt_mode: mode };
    try { localStorage.setItem(PREFS_KEY, JSON.stringify(state.prefs)); } catch { /* sem localStorage: fica so em memoria */ }
    return mockRtApply(mode);
  },
  async autotune_status() { await wait(120); return structuredClone(state.autotune); },
  async autotune_set_enabled({ on }) {
    await wait(200);
    if (state.running) throw "Feche o jogo antes de mudar opções do jogo.";
    if (state.autotune.enabled === on) return structuredClone(state.autotune);
    const e = {
      at: localIso(new Date()).slice(0, 19), kind: on ? "on" as const : "off" as const, knob: null, from: null, to: null, sessions: [],
      msg: on
        ? { pt: "Ajuste automático ligado: as próximas partidas serão lidas.", en: "Automatic adjustment on: the next games will be read." }
        : { pt: "Ajuste automático desligado: tudo voltou ao que era antes.", en: "Automatic adjustment off: everything is back as it was." },
    };
    if (!on) mockTuned("options:stream_budget", null);
    state.autotune = { ...state.autotune, enabled: on, last: e, active: on ? state.autotune.active : [], pending: on && state.autotune.pending, counted: 0, history: [e, ...state.autotune.history].slice(0, 10) };
    return structuredClone(state.autotune);
  },
  async autotune_undo() {
    await wait(200);
    if (state.running) throw "Feche o jogo antes de mudar opções do jogo.";
    const e = {
      at: localIso(new Date()).slice(0, 19), kind: "undo_all" as const, knob: null, from: null, to: null, sessions: [],
      msg: {
        pt: "Os ajustes automáticos foram desfeitos e esses valores não serão usados de novo. O ajuste continua ligado para o resto: desligue a chave se não quiser nenhum.",
        en: "The automatic adjustments were undone and those values will not be used again. The adjustment stays on for the rest: switch it off if you want none.",
      },
    };
    mockTuned("options:stream_budget", null);
    state.autotune = { ...state.autotune, last: e, active: [], pending: false, counted: 0, history: [e, ...state.autotune.history].slice(0, 10) };
    return structuredClone(state.autotune);
  },
  async options_reset({ ids, mode }) { await wait(200); return mockOptionsReset(ids, mode); },
  async options_apply({ changes }) { await wait(250); return mockOptionsApply(changes); },
  async options_set_frame_generation({ tech, mult }) { await wait(250); return mockOptionsFrameGen(tech, mult); },
  async app_info() { await wait(80); return info(); },
  async set_larp_dir({ path }) {
    await wait(200);
    if (!/larp/i.test(path)) throw "Essa pasta não tem o larp.exe e o launch.ps1 em bin.";
    state.prefs = { ...state.prefs, larp_dir: path };
    return info();
  },
  async get_prefs() { await wait(40); return { ...state.prefs }; },
  async finish_onboarding() {
    await wait(40);
    state.prefs = { ...state.prefs, onboarded: true };
    try { localStorage.setItem(PREFS_KEY, JSON.stringify(state.prefs)); } catch { /* sem localStorage: fica so em memoria */ }
    return { ...state.prefs };
  },
  async set_prefs({ prefs }) {
    await wait(60);
    // como o backend (prefs::merge_screen): as pastas e o onboarded ficam como estao gravados
    state.prefs = { ...prefs, larp_dir: state.prefs.larp_dir, legacy_larp_dir: state.prefs.legacy_larp_dir, onboarded: state.prefs.onboarded, rt_mode: state.prefs.rt_mode, capture_quiet: state.prefs.capture_quiet, driver_quiet: state.prefs.driver_quiet };
    try { localStorage.setItem(PREFS_KEY, JSON.stringify(state.prefs)); } catch { /* sem localStorage: fica so em memoria */ }
    return { ...state.prefs };
  },
  async kit_status() {
    await wait(260);
    // a pasta e a da build do ShieldSix (?mock=nodist = uma pasta antiga, sem a build propria)
    const k = structuredClone(state.kit);
    return mockFlag("nodist") ? k : { ...k, dist: true, native_stage: k.native_stage ?? "Z" };
  },
  async list_profiles() { await wait(160); return structuredClone(state.profiles); },
  async apply_profile({ id }) {
    // como o backend: o primeiro perfil numa pasta compativel poe a build do ShieldSix (uma vez so)
    if (nativeOffer().ok && !state.running && !state.kit.needs_first_run) return handlers.native_install_apply({ id });
    const p = state.profiles.find((x) => x.id === id);
    if (!p) throw `Perfil desconhecido: ${id}`;
    if (!p.available) throw p.blocked_reason ?? "Perfil indisponivel nesta maquina";
    if (state.running) throw "Feche o jogo antes de trocar de perfil";
    if (state.kit.needs_first_run) return { ok: false, exit_code: 1, output: "no data\\<id>\\settings.ini yet: start the game once, then run this again.", outcome: "fail", note: "no data\\<id>\\settings.ini yet: start the game once, then run this again." };
    const out = await stream("profile", [`duke.ps1 profile ${id}`, `Upscaler = ${p.tech.upscaler ?? "-"}`, `FrameGenerator = ${p.tech.frame_generator ?? "-"}`, `FrameGeneration = ${p.tech.frame_generation ?? "-"}`, "settings.ini gravado (backup em settings.ini.bak)", "pronto"]);
    state.profiles = state.profiles.map((x) => ({ ...x, active: x.id === id }));
    // como o kit real: o perfil 9 instala e ativa o OptiScaler; qualquer outro desativa (o pacote fica inerte)
    const opti = state.kit.optiscaler;
    const on = p.requires.includes("optiscaler");
    state.kit = {
      ...state.kit, profile: id,
      optiscaler: opti ? { ...opti, package: on || opti.package === "installed" ? "installed" : opti.package, active: on, dxgi: on ? "ours" : "absent" } : opti,
      settings: { ...state.kit.settings, upscaler: p.tech.upscaler, frame_generator: p.tech.frame_generator, frame_generation: p.tech.frame_generation },
    };
    return ok(out);
  },
  async kit_tweak({ name, on }) {
    const t = (state.kit.tweaks ?? []).find((x) => x.name === name);
    if (!t) throw `Ajuste desconhecido: ${name}`;
    if (state.running) throw "Feche o jogo antes: o ajuste muda a configuracao do jogo.";
    if (state.kit.needs_first_run) return { ok: false, exit_code: 3, outcome: "warn", output: "FALTA UM PASSO: abra o jogo uma vez.", note: "Abra o jogo uma vez pelo Jogar e feche: o jogo cria a configuração na primeira vez." };
    if (t.on === on) return ok(await stream("tweak", [`duke.ps1 tweak -Name ${name} ${on ? "-On" : "-Off"}`, `nothing to change: tweak '${name}' is already ${on ? "on" : "off"}`]));
    const before = { ...t.values };
    const now = on ? { ...t.tweak_values } : { ...t.previous };
    const out = await stream("tweak", [
      `duke.ps1 tweak -Name ${name} ${on ? "-On" : "-Off"}`,
      "backup: Backups\\20261210-120000 (4 files)",
      on ? "change in data\\7952987A\\settings.ini:" : "put back in data\\7952987A\\settings.ini:",
      ...Object.keys(now).map((k) => `  ${k} = ${before[k] ?? "(no line)"}  ->  ${k} = ${now[k]}`),
    ]);
    const tweaks = (state.kit.tweaks ?? []).map((x) => x.name !== name ? x : {
      ...x, on, values: now,
      previous: on ? (x.previous_recorded ? x.previous : before) : { upscaler_mode: "default", object_detail_distance: "default" },
      previous_recorded: on,
    });
    mockTweakLines(now);
    state.kit = { ...state.kit, tweaks, settings: { ...state.kit.settings, upscaler_mode: now.upscaler_mode ?? null, object_detail_distance: now.object_detail_distance ?? null } };
    return ok(out);
  },
  async kit_stream_budget({ value }) {
    if (!(STREAM_BUDGETS as readonly string[]).includes(value)) throw `Valor de memória de streaming desconhecido: ${value}`;
    if (state.running) return { ok: false, exit_code: null, outcome: "fail", output: "Feche o jogo antes: a memória de streaming muda o options.ini do jogo.", note: null };
    const b = state.kit.stream_budget;
    const cur = b?.current ?? "default";
    const vram = state.kit.gpu?.vram_mb ?? 0;
    if (cur === value) {
      const out = await stream("stream-budget", [`duke.ps1 option -Key stream_budget -Value ${value}`, `nothing to change: stream_budget is already ${value}`]);
      state.kit = { ...state.kit, stream_budget: mockStreamBudget(value, vram, true, b?.chosen_by_kit ? b.previous : cur) };
      return ok(out);
    }
    const next = mockStreamBudget(value, vram, true, b?.chosen_by_kit ? b.previous : cur);
    const out = await stream("stream-budget", [
      `duke.ps1 option -Key stream_budget -Value ${value}`,
      "backup: Backups\\20261210-120000 (4 files)",
      "change in options.ini:",
      `  stream_budget = ${cur}  ->  stream_budget = ${value}`,
      next.no_effect ? `  ${value} MB is not below the game's own 3977 MB (as a Series S): the game keeps its own, the number changes nothing.`
        : next.effective_source === "asked" ? `  The game's own 3977 MB is lowered to ${value} MB.` : "  the game's own budget stands: 3977 MB as a Series S.",
    ]);
    state.kit = { ...state.kit, stream_budget: next };
    return ok(out);
  },
  async kit_console({ value }) {
    if (!(CONSOLES as readonly string[]).includes(value)) throw `Console desconhecido: ${value}`;
    if (state.running) return { ok: false, exit_code: null, outcome: "fail", output: "Feche o jogo antes: o console vale na próxima abertura.", note: null };
    const c = state.kit.console ?? mockConsole("series-s", state.kit.gpu?.vram_mb ?? 0, false);
    const vram = state.kit.gpu?.vram_mb ?? 0;
    if (value === "series-x" && c.series_x_fit === "blocked") {
      return { ok: false, exit_code: 1, outcome: "fail", output: "option: Series X is not offered on integrated graphics (out of card memory, WaterTarget). Nothing was changed.", note: null };
    }
    if (c.current === value && (c.chosen_by_kit || value === "series-s")) {
      return ok(await stream("console", [`duke.ps1 option -Key console -Value ${value}`, `nothing to change: console is already ${value}`]));
    }
    const sb = state.kit.stream_budget;
    const nextSb = sb ? mockStreamBudget(sb.current, vram, sb.chosen_by_kit, sb.previous, value) : sb;
    const out = await stream("console", [
      `duke.ps1 option -Key console -Value ${value}`,
      value === "series-x" ? "start the game as an Xbox Series X (series-x.cmd; launch.ps1 without -SeriesS)" : "start the game as an Xbox Series S (series-s.cmd; launch.ps1 -SeriesS)",
      ...(value === "series-x" && c.series_x_fit === "not_recommended" ? [`WARNING: this card has ${vram} MB of its own memory: the official guide says series-s under 12 GB; as a Series X the game streams up to 6236 MB and can stop with Device Lost (0x887A0005) or WaterTarget.`] : []),
      nextSb ? `  stream budget: the game's own budget stands: ${nextSb.title_own_mb} MB as a Series ${value === "series-x" ? "X" : "S"}.` : "",
    ].filter(Boolean));
    state.kit = { ...state.kit, console: mockConsole(value, vram, true, c.series_x_fit === "blocked"), stream_budget: nextSb };
    return ok(out);
  },
  async kit_action({ action }) {
    if (state.running && action !== "check" && action !== "diag") throw "Feche o jogo antes de mexer nos arquivos do jogo";
    const out = await stream(action, KIT_LINES[action]);
    if (action === "native_install" && !nativeOffer().compatible) {
      return { ok: false, exit_code: 1, output: `${out}\nnative build not installed: sua versao e 'LarpCity v1.3.1 - Windows NVIDIA (UPDATE)'. Nothing was changed.`, outcome: "fail", note: nativeOffer().reason ?? null };
    }
    if (action === "native_remove" || action === "native_install") {
      setNative(action === "native_install");
      state.optedOut = action === "native_remove";
    }
    return ok(out);
  },
  async native_available() { await wait(120); return nativeOffer(); },
  async native_heal() {
    // como o lock do kit no backend: uma chamada por vez (o StrictMode do dev chama o efeito duas vezes)
    if (healing) return null;
    healing = true;
    await wait(200);
    if (!mockFlag("heal") || state.running || state.installedNative || !nativeOffer().ok) { healing = false; return null; }
    const out = await stream("native_install", ["O bin\\larp.exe foi trocado; a pasta continua na mesma versão: a build do ShieldSix volta para o lugar.", "native build: stage C (etapa-C-xefg-xell)", "official exe kept: Backups\\larp-exe-original\\486050EC3B81A468\\larp.exe", "native build in place: bin\\larp.exe, unsigned, self-built"]);
    setNative(true);
    healing = false;
    return ok(out);
  },
  async native_install_apply({ id }) {
    const p = state.profiles.find((x) => x.id === id);
    if (!p) throw `Perfil desconhecido: ${id}`;
    if (state.running) throw "Feche o jogo antes: esta ação troca o executável do jogo e muda o perfil.";
    const o = nativeOffer();
    const needs = p.requires.some((r) => r === "xess_sr" || r === "xefg_native");
    if (!o.ok && !o.in_place && needs) throw o.opted_out ? "Arquivos do ShieldSix incompletos. Reinstale o ShieldSix. Nada foi mudado." : (o.reason ?? "A build do ShieldSix não serve para esta pasta do jogo.");
    if (!o.ok && !o.in_place) return handlers.apply_profile({ id });
    let out = "";
    if (!o.in_place) {
      out = await stream("native_install", ["Build nativa escolhida: etapa-C-xefg-xell", "native build: stage C (etapa-C-xefg-xell)", "official exe kept: Backups\\larp-exe-original\\486050EC3B81A468\\larp.exe", "native build in place: bin\\larp.exe (91A75A00B8F8AD46...), unsigned, self-built"]);
      if (mockFlag("nativefail")) {
        const undo = await stream("native_install", ["Desfazendo: o larp.exe oficial volta para o lugar.", "official exe back in place: bin\\larp.exe (stage C removed)"]);
        return { ok: false, exit_code: 2, output: `${out}\n${undo}`, outcome: "fail", note: "A build nativa NAO foi instalada: libxell.dll is not there as Intel's file" };
      }
      setNative(true);
    }
    const r = await handlers.apply_profile({ id });
    return { ...r, output: out ? `${out}\n${r.output}` : r.output };
  },
  // ?mock=heapfail = a leitura falhou; ?mock=heapok = ja no recomendado
  async heap_read() {
    await wait(400);
    const nvidia = info().gpu_vendor === "nvidia";
    const vram = info().vram_mb ?? 0;
    const rec = vram >= 11 * 1024 ? 2048 : 1024;
    if (!nvidia) return { nvidia, state: "no_build" as const, mb: null, rec, why: null };
    if (state.running) return { nvidia, state: "game_running" as const, mb: null, rec, why: null };
    if (mockFlag("heapfail")) return { nvidia, state: "failed" as const, mb: null, rec, why: "timeout" as const };
    const mb = mockFlag("heapok") ? rec : state.kit.heap_mb;
    return mb ? { nvidia, state: "set" as const, mb, rec, why: null } : { nvidia, state: "default" as const, mb: 512, rec, why: null };
  },
  // ?mock=oldcpu = processador sem AVX2; ?mock=amd = placa AMD; ?mock=rtx40 = RTX 4070
  async my_setup() {
    await wait(150);
    const i = info();
    const amd = mockFlag("amd");
    const r40 = mockFlag("rtx40");
    const gpu = amd ? "AMD Radeon RX 7800 XT" : r40 ? "NVIDIA GeForce RTX 4070" : i.gpu;
    const nv = !amd && i.gpu_vendor === "nvidia";
    const T = (id: SetupTechId, status: SetupTech["status"], code: SetupTech["code"]): SetupTech => ({ id, status, code, min_driver: null });
    const intel = (id: SetupTechId) => T(id, "ok", "ok");
    return {
      gpu, vendor: amd ? "amd" : i.gpu_vendor, vram_mb: amd ? 16368 : i.vram_mb, integrated: false, driver: nv ? "572.83" : "32.0.21001.9005",
      cpu: i.cpu, threads: i.threads, cpu_ok: !mockFlag("oldcpu"), cpu_lacks: mockFlag("oldcpu") ? ["avx2", "bmi2", "fma"] : [], ram_gb: i.ram_gb, ram_low: i.ram_gb < 15,
      techs: mockFlag("oldcpu") ? (["xess_sr", "xess_fg", "xell", "dlss_sr", "dlss_fg"] as SetupTechId[]).map((x) => T(x, "no", "cpu")) : [intel("xess_sr"), intel("xess_fg"), intel("xell"), nv ? T("dlss_sr", "ok", "ok") : T("dlss_sr", "no", "not_nvidia"),
        nv ? (r40 ? T("dlss_fg", "ok", "ok") : T("dlss_fg", "need", "unlocker")) : T("dlss_fg", "no", "not_nvidia")],
      dxr: mockFlag("igpu") ? null : amd ? "1.1" : "1.2",
    };
  },
  // ?mock=nomonitor: sem EDID (so os seletores); ?mock=noscreen: nada lido; ?mock=screen1080: tela 1920x1080 a 144 Hz
  async display_info() {
    await wait(80);
    if (mockFlag("noscreen")) return null;
    const small = mockFlag("screen1080");
    return { name: mockFlag("nomonitor") ? null : small ? "24G4" : "LG ULTRAGEAR", width: small ? 1920 : 2560, height: small ? 1080 : 1440, hz: small ? 144 : 180 };
  },
  async onboard_screen_apply({ resolution, frameRate, upscaler }) {
    await wait(150);
    if (state.running) throw "Feche o jogo antes de mudar opções do jogo: o larp.exe está aberto e regravaria os arquivos.";
    if (resolution) await mockOptionsSet("settings:resolution", resolution);
    if (frameRate) await mockOptionsSet("options:frame_rate", frameRate);
    if (upscaler) console.info(`[mock] settings.ini upscaler = ${upscaler}`);
    return mockOptionsStatus();
  },
  async set_heap({ mb }) {
    if (state.running) throw "Feche o jogo antes de mudar o heap";
    if (info().gpu_vendor !== "nvidia") return { ok: false, exit_code: null, output: "O heap de shader e um ajuste do driver NVIDIA.", outcome: "fail", note: null };
    const out = await stream("heap", ["pedindo administrador (UAC)", `heap do driver: ${state.kit.heap_mb ?? "?"} MB -> ${mb} MB`, "valor gravado no registro", "pronto: vale na proxima abertura"]);
    state.kit = { ...state.kit, heap_mb: mb };
    return ok(out);
  },
  // Kit > Ferramentas (larp zip-logs e cache de shaders); o cache de mentira some depois de limpo
  async zip_logs() {
    if (!state.prefs.larp_dir) throw "Escolha a pasta do jogo (com bin\\larp.exe e bin\\launch.ps1).";
    const zip = `${state.prefs.larp_dir}\\logs\\larp-logs-1765400000.zip`;
    const out = await stream("zip_logs", ["in the zip: logs/play.log", "in the zip: options.ini", "in the zip: data/<title>/settings.ini", `Logs zipped (184 KB): ${zip}`, "Review the ZIP before sharing. File names and other personal information may remain."]);
    return { ok: true, zip, kb: 184, files: 3, output: out };
  },
  async shader_cache_info() {
    await wait(120);
    const bytes = mockShaderCache;
    return { dir: `${state.prefs.larp_dir ?? "C:\\Jogos\\Larp"}\\cache`, exists: true, bytes, files: bytes ? 41_230 : 0, list: bytes > 0 };
  },
  async saves_status() { await wait(120); return mockSavesStatus(state.prefs.save_backup !== false); },
  async saves_restore({ id }) { await wait(500); return mockSavesRestore(id, state.running); },
  async saves_open() { await wait(40); return null; },
  async memory_check() { await wait(80); return mockMemoryCheck(!!state.running); },
  async saves_import_plan({ path }) { await wait(300); return mockImportPlan(path); },
  async saves_import_apply({ path }) { await wait(700); return mockImportApply(path, state.running); },
  async saves_import_undo() { await wait(500); return mockImportUndo(state.running); },
  async saves_import_last() { await wait(60); return mockImportLast(); },
  async crash_report_text({ id }) { await wait(60); return mockCrashText(id); },
  // ?mock=offline: sem internet (o modal guarda o texto); ?mock=fbrate: limite do servidor
  async feedback_send({ input }) {
    await wait(700);
    if (mockFlag("offline")) throw "feedback:offline";
    if (mockFlag("fbrate")) throw "feedback:rate:12";
    if (input.message.trim().length < 3) throw "feedback:empty";
    console.info(`[mock] feedback ${input.kind}: ${input.message.length} letras, ${input.images.length} imagens, logs ${input.include_logs}`);
    return { files: true };
  },
  async report_info() { await wait(40); return { available: !mockFlag("noreports"), crash_reports: state.prefs.crash_reports !== false, queued: mockFlag("offline") ? 1 : 0 }; },
  // ?mock=unfinished: a ultima sessao nao terminou bem (o PC desligou com o jogo aberto)
  async crash_unfinished() {
    await wait(200);
    if (!mockFlag("unfinished")) return null;
    const d = new Date(Date.now() - 3 * 3600_000);
    const p = (n: number) => String(n).padStart(2, "0");
    const id = `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
    return { id, kind: "unfinished", code: null, location: null, exit_code: null, at: d.toISOString().slice(0, 19), head: null };
  },
  async crash_repair() {
    await wait(900);
    if (state.running) throw "Feche o jogo antes de reparar.";
    return ["Cache de shaders do driver: 3f2a91c415ef4990.nvph (412 MB) separado; o driver faz um novo. Apagado em 7 dias."];
  },
  async crash_report_open({ id }) { await wait(40); console.info(`[mock] abrir relatorio ${id}`); return null; },
  async shader_cache_clear() {
    if (state.running) throw "Feche o jogo antes de limpar o cache de shaders.";
    const freed = mockShaderCache;
    const out = await stream("shader_cache", ["shaders: limpo", "pipelines: limpo"]);
    mockShaderCache = 0;
    return { ok: true, freed, files: freed ? 41_230 : 0, failed: 0, output: out };
  },
  // ?mock=prepfail: a janela do jogo fechada antes do fim; ?mock=preperr: fez as pipelines e fechou com erro
  async shader_prepare() {
    if (state.running) throw "Feche o jogo antes de preparar os shaders.";
    if (mockPrep.startedAt !== null) throw "Os shaders já estão sendo preparados.";
    const none = { code: null, code_text: null, pipelines_done: false };
    if (!mockShaderCache) return { state: "no_list" as const, secs: 0, made: null, ...none };
    const fail = mockFlag("prepfail");
    const err = mockFlag("preperr");
    const last = err ? "O jogo fez as 12480 pipelines, mas fechou com erro (código 0xc0000005). Os shaders já estão prontos."
      : fail ? "A preparação não terminou: o jogo fechou antes do fim (código 1)." : "Shaders prontos. Aperte Jogar. Preparados em 94 s (12480 pipelines).";
    await stream("shader_prepare", ["Preparando os shaders: a janela do jogo abre e fecha sozinha no fim.", last]);
    if (!fail && !err) { mockPrep.pending = false; mockPrep.expected = 94; }
    if (err) return { state: "unfinished" as const, secs: 94, made: 12_480, code: -1073741819, code_text: "0xc0000005", pipelines_done: true };
    return fail ? { state: "unfinished" as const, secs: 31, made: null, code: 1, code_text: "1", pipelines_done: false }
      : { state: "done" as const, secs: 94, made: 12_480, code: 0, code_text: "0", pipelines_done: true };
  },
  async autoprep_status() { await wait(40); return prepStatus(); },
  async autoprep_start() {
    await wait(120);
    if (state.running) throw "Feche o jogo e espere as outras tarefas terminarem para preparar os shaders.";
    if (!mockPrep.pending) throw "Os shaders desta versão já estão preparados.";
    if (mockPrep.startedAt === null) {
      mockPrep.startedAt = Date.now();
      emit("kit-output", { action: "shader_prepare", line: "Nova versão do jogo: preparando os shaders em segundo plano, com prioridade baixa." });
    }
    return prepStatus();
  },
  async autoprep_cancel() {
    await wait(120);
    if (mockPrep.startedAt !== null) {
      mockPrep.dismissed = true;
      prepFinish("cancelled", Math.floor((Date.now() - mockPrep.startedAt) / 1000));
      emit("kit-output", { action: "shader_prepare", line: "Preparação dos shaders interrompida: ela recomeça mais tarde." });
    }
    return prepStatus();
  },
  async autoprep_dismiss() { await wait(40); mockPrep.dismissed = true; return prepStatus(); },
  async autoprep_set_enabled({ on }) { await wait(120); mockPrep.enabled = on; return prepStatus(); },
  async kit_bundle_info() {
    await wait(60);
    const kit_found = !!state.prefs.larp_dir && !mockFlag("nokit");
    const bundled = !mockFlag("nobundle");
    const installed_version = kit_found ? (mockFlag("oldkit") ? "2026.11.1.1000" : "2026.12.10.1226") : null;
    return {
      bundled, has_sha: true, larp_found: !!state.prefs.larp_dir, kit_found,
      version: bundled ? "2026.12.10.1226" : null, installed_version, update_available: bundled && kit_found && mockFlag("oldkit") && !mockFlag("devkit"), dev: kit_found && mockFlag("devkit"),
    };
  },
  async kit_install({ zip }) {
    if (!state.prefs.larp_dir) throw "Escolha a pasta do jogo (com bin\\larp.exe e bin\\launch.ps1).";
    const out = await stream("kit_install", [zip ? "Abrindo o zip do kit..." : "Conferindo o SHA-256 do zip do kit...", "214 arquivos no zip. Copiando para a pasta do kit...", "Kit copiado: 214 novos, 0 trocados, 0 iguais."]);
    return { ok: true, outcome: "ok", added: 214, replaced: 0, same: 0, backup: null, setup: null, note: null, output: out };
  },
  async play({ mode }) {
    if (state.running) throw "O jogo ja esta aberto";
    // o jogo primeiro: a preparacao em segundo plano para e recomeca depois
    if (mockPrep.startedAt !== null) { await wait(400); prepFinish("paused", Math.floor((Date.now() - mockPrep.startedAt) / 1000)); }
    if (!state.prefs.larp_dir) throw "Escolha a pasta do jogo em Sobre";
    // a mesma pre-checagem do Rust (onboard::ready_to_play): pasta salva com problema nao abre
    const saved = gameStatus().saved_check;
    if (saved?.problem) throw `[game_dir:${saved.problem}] O jogo não foi aberto: ${mockProblemText(saved.problem, saved.missing)}`;
    void runGame(mode);
    await wait(200);
    // ?mock=capture: OBS e RivaTuner abertos no Jogar (aviso, o jogo abre igual)
    const capture = mockFlag("capture") ? (["obs", "rtss"] as const).filter((c) => !(state.prefs.capture_quiet ?? []).includes(c)) : [];
    return { started: true, capture };
  },
  async driver_quiet({ version }) {
    await wait(60);
    const q = state.prefs.driver_quiet ?? [];
    state.prefs = { ...state.prefs, driver_quiet: q.includes(version) ? q : [...q, version] };
    try { localStorage.setItem(PREFS_KEY, JSON.stringify(state.prefs)); } catch { /* sem localStorage: fica so em memoria */ }
    return { ...state.prefs };
  },
  async capture_quiet({ id }) {
    await wait(60);
    const q = state.prefs.capture_quiet ?? [];
    state.prefs = { ...state.prefs, capture_quiet: q.includes(id) ? q : [...q, id] };
    try { localStorage.setItem(PREFS_KEY, JSON.stringify(state.prefs)); } catch { /* sem localStorage: fica so em memoria */ }
    return { ...state.prefs };
  },
  async list_sessions() { await wait(120); return state.sessions.map((s) => structuredClone(s.summary)); },
  async get_session({ id }) {
    await wait(220);
    const s = state.sessions.find((x) => x.summary.id === id);
    if (!s) throw `Sessao nao encontrada: ${id}`;
    return structuredClone(s);
  },
  async bench_report({ ids }) {
    await wait(120);
    return ids.map((id, k) => {
      const one = (fps: number, n: number) => ({
        frames: Math.round(fps * 60), seconds: 60, fps, p99_ms: 1000 / fps * 1.6, p99_worst_ms: 1000 / fps * 2.1,
        worst_ms: 90 + 20 * n + 10 * k, h50: 2 + n, h100: n - 1 + k, vram_peak_mb: 6900 + 120 * n, vram_median_mb: 6700 + 100 * n, exact: true,
      });
      const parts = [1, 2, 3].map((n) => ({ n, m: one([48, 31, 27][n - 1] - k * 1.5, n) }));
      return { id, parts, overall: { ...one(34 - k * 1.5, 2), seconds: 180, frames: Math.round((34 - k * 1.5) * 180) }, marked: true };
    });
  },
  async abtest_compare({ a, b }) {
    await wait(160);
    if (a === b) throw "Escolha duas sessões diferentes para comparar.";
    const sa = state.sessions.find((x) => x.summary.id === a);
    const sb = state.sessions.find((x) => x.summary.id === b);
    if (!sa || !sb) throw `Sessao nao encontrada: ${!sa ? a : b}`;
    const planned = state.abPlan?.a === a && state.abPlan?.b === b;
    return mockCompare(sa, sb, state.sessions.map((x) => x.summary), planned);
  },
  async abtest_plan() { await wait(60); return state.abPlan ? { ...state.abPlan } : null; },
  async abtest_plan_start({ a }) {
    await wait(120);
    const list = [...state.sessions].map((x) => x.summary).sort((x, y) => y.started_at.localeCompare(x.started_at));
    const id = a ?? list[0]?.id;
    if (!id || !list.some((x) => x.id === id)) throw a ? "Essa sessão não foi encontrada." : "Jogue uma partida antes: ela vira a sessão A.";
    state.abPlan = { a: id, at: isoLocal(new Date()), b: null };
    return { ...state.abPlan };
  },
  async abtest_plan_clear() { await wait(60); state.abPlan = null; return null; },
  async import_sessions() { await wait(700); return { imported: 0 }; },
  async rename_session({ id, label }) {
    const s = state.sessions.find((x) => x.summary.id === id);
    if (!s) throw `Sessao nao encontrada: ${id}`;
    s.summary.label = label;
    return structuredClone(s.summary);
  },
  async read_log({ lines }) {
    await wait(120);
    const s = state.sessions[0];
    return s ? logLines(s).slice(-lines).join("\n") : "";
  },
  async open_path({ which }) { await wait(40); console.info(`[mock] abrir pasta ${which}`); return null; },
  // Navegador: sem PrintToPdf; o dialogo de impressao do navegador usa o mesmo CSS (@media print).
  async export_pdf({ path }) { window.print(); return { path, bytes: 0 }; },
  async open_file({ path }) { await wait(40); console.info(`[mock] abrir arquivo ${path}`); return null; },
  async pdf_selftest() { return null; },
  // Navegador: gera o mesmo .md no TS (lib/mdExport.ts) e baixa pelo navegador.
  async export_log({ path }) { await wait(80); console.info(`[mock] exportar play.log em ${path}`); return { path, bytes: 0 }; },
  async export_md({ id, path, live }) {
    await wait(120);
    const s = live ?? state.sessions.find((x) => x.summary.id === id);
    if (!s) throw `Sessao nao encontrada: ${id}`;
    const hw = info();
    const md = sessionMarkdown(s, {
      partial: !!live, generatedAt: localIso(), tzOffset: tzOffset(), launcherVersion: hw.version,
      pc: { gpu: hw.gpu, vram_gb: hw.vram_gb, cpu: hw.cpu, threads: hw.threads, ram_gb: hw.ram_gb },
      header: [], unlockerJson: null,
    });
    const name = path.split(/[\\/]/).pop() || "sessao.md";
    downloadText(name, md);
    return { path, bytes: new TextEncoder().encode(md).length };
  },
  async open_defender_settings() { await wait(100); return null; },
  async quit_app() { await wait(50); console.info("[mock] quit_app: o launcher fecharia aqui"); return null; },
  async open_url({ url }) {
    if (!url.startsWith("https://")) throw "So links https";
    window.open(url, "_blank", "noopener");
    return null;
  },
  async check_update() {
    await wait(200);
    state.update = { ...state.update, checked_at: new Date().toISOString(), build: mockBuild() };
    return structuredClone(state.update);
  },
  async native_notes({ folder }) {
    await wait(80);
    const n = state.update.natives?.find((x) => x.folder === folder && x.has_notes);
    if (!n) throw "Essa build nativa nao tem NOTAS.txt no Fonte do kit.";
    return `ETAPA ${n.stage}\n\nO que entra, a base e os testes desta build (texto de exemplo do mock).`;
  },
  // launcher: versao nova falsa para as capturas; ?mock=launcher-off = canal nao configurado, ?mock=launcher-ok = em dia
  async launcher_update_check() {
    await wait(300);
    const configured = !mockFlag("launcher-off");
    const available = configured && !mockFlag("launcher-ok") ? {
      version: "0.5.0",
      notes: "- Aviso quando sai uma versão nova do launcher, com atualização pela aba Atualizações.\n- Mods: catálogo com atualizações.\n- O cofre agora fica na pasta de dados do usuário.",
      date: "2026-12-08T18:00:00Z",
    } : null;
    // ?mock=launcher-fail = busca falhou (como o backend manda: error sempre null, motivo em error_code)
    if (configured && mockFlag("launcher-fail")) {
      return { configured, current: "0.4.0", available: null, checked_at: new Date().toISOString(), error: null,
        error_code: "offline", error_detail: "error sending request for url (mock)", portable: mockFlag("portable") };
    }
    // ?mock=portable = copia portatil (zip): "Baixar nova versao" abre a pagina da release
    return { configured, current: "0.4.0", available, checked_at: new Date().toISOString(), error: null, error_code: null, error_detail: null, portable: mockFlag("portable") };
  },
  async launcher_update_install() {
    // portatil: o app de verdade so abre a pagina de download da release mais recente
    if (mockFlag("portable")) { window.open("https://github.com/dukezaummm/ShieldSix/releases/latest", "_blank"); return null; }
    if (state.running) throw "Feche o jogo (larp.exe) antes de atualizar o launcher.";
    const total = 9_400_000;
    for (let i = 1; i <= 25; i++) {
      await wait(100);
      emit("launcher-update-progress", { bytes: Math.round((total * i) / 25), total });
    }
    // no app de verdade o launcher fecha aqui e o instalador abre a versao nova
    await wait(600);
    location.reload();
    return null;
  },
  async rebuild_info() {
    await wait(60);
    return { available: true, script: "C:\\Jogos\\Larp\\DUKE-LARP-XESS\\Installer\\reconstruir.ps1", tag: OFFICIAL_131 ? "v1.3.1" : "v1.3.0", needed: !state.installedNative && !nativeOffer().ok, ready: nativeOffer().ok, native_in_place: state.installedNative, running: state.rebuilding, missing_tools: [] };
  },
  async rebuild_native() {
    if (state.running) throw "Feche o jogo antes de reconstruir a build nativa.";
    state.rebuilding = true;
    const out = await stream("rebuild", KIT_LINES.rebuild, 400);
    state.rebuilding = false;
    return { ...ok(out), tag: "v1.3.0", work_dir: "C:\\ShieldSix\\rebuild\\v1.3.0", conflicts: null };
  },
  // a build do ShieldSix: ?mock=noroot = ainda sendo posta na pasta, ?mock=legacy = vinha de uma pasta do LarpCity
  async dist_status() {
    await wait(80);
    const syncing = mockFlag("noroot") && !state.distDone;
    return {
      bundled: true, build_id: "v1.3.1-duke-z",
      build_line: "ShieldSix build v1.3.1-duke-z (own distribution, not an official LarpCity build)",
      ready: !syncing, root_short: "...\\ShieldSix\\game", up_to_date: !syncing, synced_at: syncing ? null : "2026-12-11T10:00:00",
      legacy: mockFlag("legacy") ? "D:\\Jogos\\Larp" : null, legacy_short: mockFlag("legacy") ? "D:\\Jogos\\Larp" : null,
      syncing, progress: syncing ? [120, 304] as [number, number] : null, sync_error: null,
      cpu_ok: !mockFlag("oldcpu"), cpu_lacks: mockFlag("oldcpu") ? ["avx2", "bmi2", "fma"] : [], problem: null,
      health: { onedrive: mockFlag("onedrive"), brackets: false, free_mb: 120_000, low_space: false, cache_away: state.cacheAway },
      // ?mock=kit-unreg = o kit nao conseguiu se preparar (texto do backend, kit.rs REGISTER_FAILED)
      kit_error: mockFlag("kit-unreg") ? "O kit nao conseguiu se preparar nesta pasta. Feche o jogo e tente de novo; se continuar, abra o launcher de novo." : null,
      // ?mock=kit-vanished / kit-placefail = o kit faltando depois da abertura (lib.rs, kit_place)
      kit_place: mockFlag("kit-vanished") ? { code: "vanished", note: null } : mockFlag("kit-placefail") ? { code: "failed", note: "zip do kit nao confere" } : null,
    };
  },
  async dist_retry() { state.distDone = true; return handlers.dist_status({} as never); },
  async dist_move_cache({ dest }) {
    if (state.running) throw "Feche o jogo antes de mover o cache.";
    await wait(800);
    state.cacheAway = dest ? `${dest}\\ShieldSix-cache` : null;
    return { moved_files: 41_230, moved_mb: 5_812, now: state.cacheAway ?? "...\\ShieldSix\\game\\cache" };
  },
  async dist_import_cache() { await wait(600); return { copied_files: 41_230, copied_mb: 5_812, skipped: false }; },
  async pkg_status() {
    await wait(120);
    const st = (id: string) => (mockFlag("nopkg") && ["agility", "dlss", "fsr", "xess"].includes(id) ? "missing" as const : "ok" as const);
    const row = (id: string, title: string, publisher: string, required: boolean) => ({ id, title, publisher, required, status: st(id), missing: [], other: [], source_url: "https://github.com/", compatibility: "" });
    return [
      row("agility", "Direct3D 12 Agility SDK 1.620.2", "Microsoft", true), row("dlss", "NVIDIA DLSS 310.9.16", "NVIDIA", true),
      row("fsr", "AMD FidelityFX 2.4.0", "AMD", true), row("xess", "Intel XeSS 3.0.2 (XeSS-SR, XeSS-FG, XeLL)", "Intel", true),
      row("streamline", "NVIDIA Streamline 2.14.16", "NVIDIA", false), row("mfg", "Universal MFG-Unlocker 1.7.3", "dashdogy/MFG-Unlocker (third party)", false),
      row("dlss-int8", "DLSS INT8 Accelerator 0.4.3-bugfix2", "sdli1995", false),
      row("sdl", "SDL3 3.4.22", "libsdl-org", false),
    ];
  },
  async pkg_progress() { return state.pkgProg; },
  async pkg_install({ ids }) {
    for (const id of ids.length ? ids : ["agility", "dlss", "fsr", "xess"]) {
      for (let p = 0; p <= 10; p++) { state.pkgProg = { id, done: p * 4_000_000, total: 40_000_000 }; await wait(120); }
    }
    state.pkgProg = null;
    await stream("kit_install", ["Baixando do site de cada fabricante...", "SHA-256 e assinatura conferidos."], 300);
    return (ids.length ? ids : ["agility", "dlss", "fsr", "xess"]).map((id) => ({ id, ok: true, code: "done", detail: null, reboot: false }));
  },
  async saves_import_candidates() {
    await wait(150);
    return mockFlag("legacy") ? [{ path: "D:\\Jogos\\LarpCity", short: "D:\\Jogos\\LarpCity", kind: "larpcity" as const, titles: 1, has_cache: true }] : [];
  },
  async vault_status() {
    await wait(80);
    return {
      dir: "C:\\Jogos\\ShieldSix\\cofre", source: "exe" as const, writable: true, last_sync: state.vaultSynced,
      files: state.vaultSynced ? 196 : 0, bytes: state.vaultSynced ? 166_000_000 : 0, larp_dir: state.prefs.larp_dir,
      snapshot: state.vaultSynced ? {
        taken_at: state.vaultSynced, larp_version: "v1.3.0", native_stage: "C", native_sha256: null, profile: "7-intel-nativo", heap_mb: 2048,
        settings: { object_detail_distance: "0.5", upscaler_mode: "balanced", reflex: "boost" }, menu_style: {}, options: { stream_budget: "default" }, unlocker: {},
      } : null,
      busy: false, error: null,
    };
  },
  async vault_sync() {
    const out = await stream("vault", ["Cofre: C:\\Jogos\\ShieldSix\\cofre", "196 arquivos copiados, 0 iguais, 0 retirados (196 arquivos, 158 MB).", "Cofre em dia."]);
    state.vaultSynced = isoLocal(new Date());
    return { ok: true, copied: 196, removed: 0, unchanged: 0, files: 196, bytes: 166_000_000, synced_at: state.vaultSynced, dir: "C:\\Jogos\\ShieldSix\\cofre", output: out };
  },
  async vault_restore() {
    if (state.running) throw "Feche o jogo antes de restaurar.";
    if (!state.vaultSynced) throw "O cofre esta vazio: salve no outro PC primeiro.";
    const out = await stream("vault", ["=== 1/3 perfil", "=== 2/3 ajustes salvos", "=== 3/3 heap do driver"], 300);
    return {
      ok: true, larp_dir: state.prefs.larp_dir ?? "", output: out, heap_saved: 2048, heap_current: 1024, profile_applied: "7-intel-nativo",
      steps: [
        { id: "profile", status: "ok" as const, text: "Perfil 7-intel-nativo aplicado (o mesmo do cofre)." },
        { id: "settings", status: "warn" as const, text: "1 valores diferentes do cofre esperam sua confirmacao." },
        { id: "heap", status: "warn" as const, text: "Heap do driver 1024 MB aqui, 2048 MB no cofre." },
      ],
      settings_diff: [{ key: "object_detail_distance", current: "1.0", saved: "0.5" }],
    };
  },
  async vault_apply_settings({ keys }) {
    const out = await stream("vault", [...keys.map((k) => `${k} gravado`), "Ajustes gravados (uma copia dos anteriores foi guardada)."]);
    return ok(out);
  },
  // primeira execucao: ?mock=nolarp na URL simula o "nao encontrei" (a pasta do jogo nunca e buscada)
  async detect_larp() {
    await wait(1400);
    if (mockFlag("nolarp")) return { found: null, others: [], elapsed_ms: 3000, timed_out: true };
    const dir = state.prefs.larp_dir ?? "C:\\Jogos\\Larp";
    const v = state.update.installed;
    return {
      found: { dir, version: v ? `v${v.replace(/^v/, "")}` : null, kit_found: true, configured: dir === state.prefs.larp_dir },
      others: [], elapsed_ms: 1400, timed_out: false,
    };
  },
  async detect_game() {
    await wait(1600);
    const status = gameStatus();
    // sem busca no disco: so a pasta salva, valida (candidates) ou com o motivo (rejected)
    const saved = status.saved_check;
    if (saved) return { status, candidates: saved.valid ? [saved] : [], rejected: saved.valid ? [] : [saved], elapsed_ms: 20, timed_out: false };
    return { status, candidates: [], rejected: [], elapsed_ms: 20, timed_out: false };
  },
  async game_dir_status() { await wait(40); return gameStatus(); },
  async check_game_dir({ path }) {
    await wait(120);
    // como o Rust (onboard::check_picked): a pasta que nao serve volta com o motivo, sem erro
    if (!path.trim()) throw "Escolha a pasta do jogo.";
    return mockGame(path);
  },
  async set_game_dir({ path }) {
    await wait(200);
    if (!state.prefs.larp_dir) throw "Escolha a pasta do jogo (com bin\\larp.exe e bin\\launch.ps1).";
    if (state.running) throw "Feche o jogo antes de trocar a pasta do jogo.";
    const g = mockGame(path);
    if (g.problem) throw mockProblemText(g.problem, g.missing);
    const changed = state.gameDir !== g.dir;
    const backup = changed && state.gameDir ? `${state.prefs.larp_dir}\\game-dir.txt.bak-${stamp(new Date())}` : null;
    state.gameDir = g.dir;
    return { status: gameStatus(), changed, backup };
  },
  async mods_list() {
    const l = await mockModsList();
    const custom = mockBuild().kind === "unknown";
    return custom ? { ...l, larp_version: null, build_custom: true, packages: l.packages.map((p) => ({ ...p, compat: { ...p.compat, installed: null, ok: null, status: "unknown" as const } })) } : l;
  },
  async mods_install({ id }) { return mockModsInstall(id, state.running); },
  async mods_remove({ id }) { return mockModsRemove(id, state.running); },
  async mods_open_licenses({ id }) { await wait(40); console.info(`[mock] abrir licencas do mod ${id}`); return null; },
  async mods_catalog() { return mockModsCatalog(); },
  async mods_update({ id }) { return mockModsUpdate(id, state.running); },
  // ?mock=lafyzip (release do autor com o zip do mod) / lafynet (release nunca lido)
  async lafy_upstream() {
    await wait(150);
    if (mockFlag("lafynet")) return null;
    return { version: "1.3.0", has_zip: mockFlag("lafyzip"), has_installer: true, installer_bytes: 17_293_312, installer_checked: true };
  },
  async lafy_installer_open() {
    await wait(700);
    if (state.running) throw new Error("Feche o jogo antes de abrir o instalador do Lafy.");
    return "Instalador do Lafy Music 1.3.0 aberto.";
  },
  async mods_rollback({ id }) { return mockModsRollback(id, state.running); },
  async wallpaper_list() { return mockWallList(); },
  async wallpaper_add({ path }) { return mockWallAdd(path); },
  async wallpaper_remove({ name }) { return mockWallRemove(name); },
  async wallpaper_data({ name }) { return mockWallData(name); },
};

export const mockBackend: Backend = {
  kind: "mock",
  async call<K extends CommandName>(cmd: K, args: Args<K>): Promise<Ret<K>> {
    const h: (a: Args<K>) => Promise<Ret<K>> = handlers[cmd];
    try {
      return await h(args);
    } catch (e) {
      throw typeof e === "string" ? e : String(e);
    }
  },
  async listen<E extends EventName>(name: E, cb: (payload: EventMap[E]) => void) {
    const set: Set<Listener<E>> = listeners[name];
    set.add(cb);
    return () => { set.delete(cb); };
  },
  async pickFolder(title: string) {
    await wait(150);
    // o dialogo da pasta do jogo cita o jogo; o do LARP, o LARP (?mock=pickbad: a pasta do jogo escolhida nao serve)
    if (/larp/i.test(title)) return "C:\\Jogos\\Larp";
    return mockFlag("pickbad") ? "D:\\Jogos\\Titulo incompleto" : MOCK_GAME_DIR;
  },
  async pickFile(_title: string, _filterName: string, extensions: string[]) {
    await wait(120);
    // o seletor de imagens (Meus wallpapers) devolve uma foto; o resto, o zip do kit
    if (extensions.includes("png")) return "C:\\Imagens\\paisagem.jpg";
    return "C:\\Downloads\\DUKE-LARP-XESS-kit.zip";
  },
  async pickSave(_title: string, defaultPath: string) {
    await wait(80);
    return defaultPath;
  },
};
