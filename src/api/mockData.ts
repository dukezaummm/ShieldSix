// Dados de mentira, mas montados a partir de medicoes reais desta maquina
// (RTX 3060 12 GB, Ryzen 5 5500, 16 GB). Deterministicos (semente fixa).
import type {
  KitStatus, Profile, Sample, Session, SessionSummary, UpdateInfo,
} from "./types";
import { median, tailFrameMs } from "../lib/stats";

// ---------- aleatorio com semente ----------
export function rng(seed: number) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

const r1 = (x: number) => Math.round(x * 10) / 10;
const r2 = (x: number) => Math.round(x * 100) / 100;
const clamp = (x: number, lo: number, hi: number) => Math.max(lo, Math.min(hi, x));

type GenSpec = {
  id: string;
  label: string;
  started_at: string; // ISO local
  duration_s: number;
  /** tempo jogado de verdade (abertura ate fechamento); ausente = sessao antiga */
  played_s?: number;
  n: number;
  fpsQ: [number, number, number, number, number]; // min, p10, p50, p90, max
  draws: [number, number];
  prep: [number, number];
  sleep: [number, number] | null;
  vram: [number, number];
  stutterLongest: number[]; // valores > 100 ms, um por janela travada
  streamlineStutters: number; // linhas "Frame rate over 100.00ms" (pode passar das janelas)
  outFactor: number | null;
  xessExecuted: number | null;
  threads: number | null;
  upscaler: string | null;
  frameGen: string | null;
  build: string | null;
  notes: string[];
  seed: number;
};

function invCdf(q: GenSpec["fpsQ"], u: number): number {
  const pts: [number, number][] = [[0, q[0]], [0.1, q[1]], [0.5, q[2]], [0.9, q[3]], [1, q[4]]];
  for (let i = 1; i < pts.length; i++) {
    const [u0, v0] = pts[i - 1];
    const [u1, v1] = pts[i];
    if (u <= u1) return v0 + ((u - u0) / (u1 - u0)) * (v1 - v0);
  }
  return q[4];
}

function clockOf(iso: string, plusS: number): string {
  const d = new Date(iso);
  d.setSeconds(d.getSeconds() + Math.round(plusS));
  const p = (x: number) => String(x).padStart(2, "0");
  return `${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}

export function genSamples(spec: GenSpec): { samples: Sample[]; stutterWindows: number[] } {
  const rand = rng(spec.seed);
  const { n } = spec;
  const win = spec.duration_s / n;
  // variavel latente suave (cenas mais leves e mais pesadas ao longo da volta)
  const z: number[] = [];
  let prev = 0;
  for (let i = 0; i < n; i++) {
    prev = 0.82 * prev + (rand() - 0.5) * 0.9;
    z.push(prev + Math.sin(i / 9) * 0.6);
  }
  const order = z.map((v, i) => ({ v, i })).sort((a, b) => a.v - b.v);
  const u = new Array<number>(n);
  order.forEach((o, rank) => { u[o.i] = n === 1 ? 0.5 : rank / (n - 1); });

  // janelas travadas: sorteadas entre as mais pesadas (u baixo = fps baixo)
  const heavy = order.slice(0, Math.max(spec.stutterLongest.length, Math.floor(n * 0.45))).map((o) => o.i);
  const stutterWindows: number[] = [];
  const pool = [...heavy];
  for (let k = 0; k < spec.stutterLongest.length && pool.length > 0; k++) {
    const j = Math.floor(rand() * pool.length);
    stutterWindows.push(pool.splice(j, 1)[0]);
  }
  const stutterVal = new Map<number, number>();
  stutterWindows.forEach((w, k) => stutterVal.set(w, spec.stutterLongest[k]));

  const [dlo, dhi] = spec.draws;
  const [plo, phi] = spec.prep;
  const vramPeakAt = Math.floor(n * 0.78);
  const samples: Sample[] = [];
  for (let i = 0; i < n; i++) {
    const fps = r1(u[i] === 0 ? spec.fpsQ[0] : invCdf(spec.fpsQ, u[i]));
    const draws = Math.round(clamp(dhi - u[i] * (dhi - dlo) + (rand() - 0.5) * 700, dlo, dhi));
    const dn = (draws - dlo) / (dhi - dlo);
    const prep = r1(clamp(plo + dn * (phi - plo) + (rand() - 0.5) * 1.6, plo, phi));
    const ms = 1000 / fps;
    const frames = Math.round(fps * win);
    const longest = stutterVal.get(i) ?? r1(66 + rand() * 33);
    const p99 = r1(Math.min(longest - 1, ms * (1.55 + rand() * 0.6)));
    const sleep = spec.sleep ? r1(clamp(spec.sleep[0] + Math.pow(u[i], 2.6) * (spec.sleep[1] - spec.sleep[0]) * (0.7 + rand() * 0.6), spec.sleep[0], spec.sleep[1])) : null;
    const prog = i / Math.max(1, n - 1);
    const vram = i === vramPeakAt ? spec.vram[1]
      : Math.round(spec.vram[0] + Math.sqrt(prog) * (spec.vram[1] - spec.vram[0] - 60) * (0.96 + rand() * 0.04));
    samples.push({
      t: r1(i * win),
      clock: clockOf(spec.started_at, 40 + i * win),
      fps,
      ms_frame: r1(ms),
      prep_ms: prep,
      draws,
      busy_pct: Math.round(95 + rand() * 4),
      present_median_ms: r1(ms * (0.97 + rand() * 0.05)),
      present_p99_ms: p99,
      present_longest_ms: longest,
      present_frames: frames,
      sleep_ms: sleep,
      vram_mb: Math.min(vram, spec.vram[1]),
      out_fps: spec.outFactor ? r1(fps * spec.outFactor * (0.98 + rand() * 0.03)) : null,
    });
  }
  return { samples, stutterWindows };
}

/** As contas do contrato ("Contas"), iguais as do backend. */
export function summarize(spec: GenSpec, samples: Sample[], stutterWindows: number[]): Session {
  const world = samples.filter((s) => s.draws >= 500);
  const win = spec.duration_s / spec.n;
  const frames = world.reduce((a, s) => a + (s.present_frames ?? 0), 0);
  const fpsAvg = frames > 0 ? frames / (world.length * win) : world.reduce((a, s) => a + s.fps, 0) / Math.max(1, world.length);
  const [p99, p999] = tailFrameMs(world);
  const windowTimes = stutterWindows.map((i) => samples[i].t).sort((a, b) => a - b);
  const stutterCount = Math.max(spec.streamlineStutters, windowTimes.length);
  const times = [...windowTimes];
  const rand = rng(spec.seed + 7);
  while (times.length < stutterCount) {
    const base = windowTimes.length > 0 ? windowTimes[Math.floor(rand() * windowTimes.length)] : rand() * spec.duration_s;
    times.push(r1(clamp(base + (rand() - 0.5) * win * 2, 0, spec.duration_s)));
  }
  times.sort((a, b) => a - b);
  const outs = world.map((s) => s.out_fps).filter((v): v is number => v !== null);
  const sleeps = world.map((s) => s.sleep_ms).filter((v): v is number => v !== null);
  const vrams = world.map((s) => s.vram_mb).filter((v): v is number => v !== null);
  const summary: SessionSummary = {
    id: spec.id,
    label: spec.label,
    started_at: spec.started_at,
    duration_s: Math.round(world.length * win),
    played_s: spec.played_s ?? null,
    build: spec.build,
    tech: { upscaler: spec.upscaler, frame_generator: spec.frameGen, recording_threads: spec.threads },
    fps_avg: r2(fpsAvg),
    fps_median: r2(median(world.map((s) => s.fps))),
    low1_fps: r2(1000 / p99),
    low01_fps: r2(1000 / p999),
    out_fps_avg: outs.length ? r2(outs.reduce((a, b) => a + b, 0) / outs.length) : null,
    stutters: stutterCount,
    longest_ms: Math.max(...world.map((s) => s.present_longest_ms ?? 0)),
    prep_ms_median: r2(median(world.map((s) => s.prep_ms))),
    draws_median: Math.round(median(world.map((s) => s.draws))),
    vram_max_mb: vrams.length ? Math.max(...vrams) : null,
    sleep_ms_median: sleeps.length ? r2(median(sleeps)) : null,
    xess_sr: spec.xessExecuted !== null ? { executed: spec.xessExecuted, failed: 0 } : null,
    xefg: spec.frameGen ? { ok: true, reason: null, per_present: spec.outFactor ? Math.round(spec.outFactor) : null, failed: 0 } : null,
    xell: spec.sleep ? { active: true, sleep_avg_ms: sleeps.length ? r2(sleeps.reduce((a, b) => a + b, 0) / sleeps.length) : null, reports_ok: true } : null,
    dstorage: "read",
    notes: spec.notes,
  };
  return { summary, samples, stutter_times: times };
}

export function buildSession(spec: GenSpec): Session {
  const { samples, stutterWindows } = genSamples(spec);
  return summarize(spec, samples, stutterWindows);
}

const BUILD = "build larpcity-1.3.0 native-A (duke-xess 0.9.4)";

export const SPECS: GenSpec[] = [
  {
    id: "20261207-214310-sessao-nativa-A3-1", label: "sessao-nativa-A3-1", started_at: "2026-12-07T21:43:10",
    duration_s: 660, played_s: 4335, n: 130, fpsQ: [14.3, 19.3, 22.6, 27, 30.4], draws: [2500, 7400], prep: [3.6, 12.9],
    sleep: [0.4, 31], vram: [6120, 7374],
    stutterLongest: [104, 108, 112, 118, 101, 125, 1312, 109, 116, 250, 121, 103, 114],
    streamlineStutters: 13, outFactor: 2.05, xessExecuted: 15069, threads: 8,
    upscaler: "XeSS 2.1 (Performance)", frameGen: "XeSS-FG 2x (unlocker)", build: BUILD,
    notes: ["build nativa etapa A", "uma travada de 1312 ms ao entrar no centro"], seed: 31,
  },
  {
    id: "20261205-193002-sessao-nativa-A", label: "sessao-nativa-A", started_at: "2026-12-05T19:30:02",
    duration_s: 288, n: 58, fpsQ: [12.8, 17.6, 20.9, 25.1, 28.2], draws: [2700, 7600], prep: [4.1, 13.8],
    sleep: [0.6, 28], vram: [6040, 7190],
    stutterLongest: [131, 104, 118, 160, 109, 122, 140, 101, 112, 178, 106, 115, 119, 129],
    streamlineStutters: 28, outFactor: 2.0, xessExecuted: 6533, threads: 8,
    upscaler: "XeSS 2.1 (Performance)", frameGen: "XeSS-FG 2x (unlocker)", build: BUILD,
    notes: ["cache de texturas apagado nesta sessao"], seed: 17,
  },
  {
    id: "20261208-202211-teste-ryzen-1-8threads", label: "teste-ryzen-1-8threads", started_at: "2026-12-08T20:22:11",
    duration_s: 300, played_s: 1262, n: 60, fpsQ: [14.9, 19.1, 22.4, 26.6, 29.8], draws: [2500, 7300], prep: [3.7, 12.6],
    sleep: null, vram: [6100, 7210], stutterLongest: [103, 112, 108, 140, 101, 119, 107, 126, 111],
    streamlineStutters: 9, outFactor: null, xessExecuted: 7020, threads: 8,
    upscaler: "XeSS 2.1 (Performance)", frameGen: null, build: BUILD, notes: ["teste padrao, 8 threads de gravacao"], seed: 101,
  },
  {
    id: "20261208-203540-teste-ryzen-2-6threads", label: "teste-ryzen-2-6threads", started_at: "2026-12-08T20:35:40",
    duration_s: 300, played_s: 2832, n: 60, fpsQ: [15.4, 19.7, 23.0, 27.1, 30.1], draws: [2500, 7300], prep: [3.5, 11.9],
    sleep: null, vram: [6090, 7180], stutterLongest: [102, 109, 117, 104, 133, 110, 106],
    streamlineStutters: 7, outFactor: null, xessExecuted: 7180, threads: 6,
    upscaler: "XeSS 2.1 (Performance)", frameGen: null, build: BUILD, notes: ["LARP_SUBRENDER_WORKERS=6"], seed: 202,
  },
  {
    id: "20261208-204905-teste-ryzen-3-5threads-async", label: "teste-ryzen-3-5threads-async", started_at: "2026-12-08T20:49:05",
    duration_s: 300, n: 60, fpsQ: [14.1, 18.8, 22.1, 26.2, 29.4], draws: [2500, 7300], prep: [3.9, 12.8],
    sleep: null, vram: [6150, 7260], stutterLongest: [105, 121, 108, 113, 150, 102, 118, 109, 124, 103, 111],
    streamlineStutters: 11, outFactor: null, xessExecuted: 6900, threads: 5,
    upscaler: "XeSS 2.1 (Performance)", frameGen: null, build: BUILD, notes: ["LARP_SUBRENDER_WORKERS=5", "async compute ligado"], seed: 303,
  },
];

/** Especificacao para a sessao ao vivo simulada do mock (amostra a amostra). */
export function liveSpec(id: string, label: string, startedAt: string, threads: number, seed: number): GenSpec {
  return {
    ...SPECS[0], id, label, started_at: startedAt, duration_s: 200, played_s: undefined, n: 40, seed, threads,
    stutterLongest: [107, 119, 230, 104], streamlineStutters: 4, notes: [],
  };
}

export const MOCK_KIT: KitStatus = {
  checks: [
    { level: "ok", text: "Pasta do jogo encontrada (bin\\larp.exe e bin\\launch.ps1)" },
    { level: "ok", text: "Kit DUKE-LARP-XESS 0.9.4 instalado" },
    { level: "ok", text: "Build nativa etapa C em uso (forBuild 1.3.0)" },
    { level: "ok", text: "libxess.dll 2.1 presente e assinada" },
    { level: "ok", text: "XeSS-FG nativo carregado (libxess_fg.dll)" },
    { level: "ok", text: "settings.ini: Upscaler XeSS, modo Balanced" },
    { level: "ok", text: "Heap do driver em 2048 MB" },
    { level: "warn", text: "Overlay do NVIDIA App ligado (custa cerca de 1 fps)" },
    { level: "info", text: "XeLL ligado pelo XeSS-FG nativo (reflex = boost)" },
    { level: "info", text: "XeSS-MFG 3x/4x: precisa de placa Intel Arc" },
  ],
  ok: 7, warn: 1, fail: 0,
  profile: "7-intel-nativo",
  // como o status -Json real: as capacidades da placa (RTX 3060) vem junto com as da instalacao
  capabilities: {
    nvidia: true, nvidia_rtx: true, xess_sr: true, xefg_native: true, xell: true, mfg_unlocker: true, streamline: true,
    xemfg_unlocker: true, xess_runtime: true, dlss: true, fsr: true, mvfg: true, optiscaler: true,
  },
  native_stage: "C",
  native_sha256: "91A75A00B8F8AD46126D45ECE92565A7FB4B3C51FDE1D4E63FDC8BCA3B97FFA5",
  official_kept: true,
  heap_mb: 2048,
  recommended_heap_mb: 2048,
  warnings: [],
  parts: {
    mfg_unlocker: { present: true, version: "1.2.0.0", sha256: "5D1E0F7A9C3B2E6D", source: "github.com/dashdogy/MFG-Unlocker (terceiro; o kit nao distribui)" },
    streamline: { ok: true, problems: [] },
  },
  needs_first_run: false,
  gpu: { vendor: "nvidia", name: "NVIDIA GeForce RTX 3060", vram_mb: 12288, driver: "576.88", hags: "on" },
  settings: {
    upscaler: "xess", upscaler_mode: "balanced", frame_generation: "2x", frame_generator: "xess",
    reflex: "boost", object_detail_distance: "0.5",
  },
  menu: { mfg_unlocker: "0", fg_backend: "ngx" },
  // como no PC do dono: Equilibrio e 0,5 postos a mao contam como ligado; desligar volta ao padrao do LARP
  tweaks: [{
    name: "desempenho", on: true,
    values: { upscaler_mode: "balanced", object_detail_distance: "0.5" },
    tweak_values: { upscaler_mode: "balanced", object_detail_distance: "0.5" },
    previous: { upscaler_mode: "default", object_detail_distance: "default" },
    previous_recorded: false,
  }],
  // RTX 3060 12 GB, jogado como Series S: o padrao do jogo (3977 MB) fica
  stream_budget: {
    current: "default", valid_choice: true, recommended: "default", vram_mb: 12288,
    title_own_mb: 3977, title_own_mb_series_x: 6236, effective_mb: 3977, effective_source: "title",
    console: "series-s", no_effect: false, chosen_by_kit: false, previous: null,
  },
  // Series S (o padrao): 12 GB cabe o Series X com orcamento menor, mas o recomendado segue S
  console: {
    current: "series-s", chosen_by_kit: false, recommended: "series-s", series_x_fit: "possible", vram_mb: 12288,
    title_stream_mb: 3977, menu_console: null, menu_overrides: false,
  },
  installed_build: "LarpCity v1.3.0 - Windows NVIDIA (UPDATE)",
  optiscaler: {
    profile: "9-optiscaler-dlss-xefg", version: "0.9.5-final.20261116", license: "GPL-3.0",
    package: "absent", active: false, dxgi: "absent",
    files: [
      { path: "bin/optiscaler/OptiScaler.dll", bytes: 26052912 },
      { path: "bin/optiscaler/OptiScaler.ini", bytes: 48609 },
      { path: "bin/optiscaler/libxess_fg.dll", bytes: 22957432 },
      { path: "bin/optiscaler/libxell.dll", bytes: 415368 },
    ],
    foreign: [], foreign_backup: [],
  },
};

/** Espelha os Profiles/*.json reais do kit (0 a 9; o 9 instala e ativa o OptiScaler). */
export const MOCK_PROFILES: Profile[] = [
  {
    id: "0-fsr-sem-fg", name: "FSR 3.1 sem geracao de frames (o mais leve, qualquer placa)", notes: "Ponto de partida seguro em qualquer placa: so o upscaler FSR 3.1, sem geracao de frames.",
    requires: ["fsr"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "fsr", frame_generator: null, frame_generation: "off" },
  },
  {
    id: "1-sem-fg", name: "LARP sem FG: DLSS, sem geracao de frames (referencia de desempenho real)", notes: "Mede o FPS real.",
    requires: ["nvidia_rtx", "dlss"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "dlss", frame_generator: null, frame_generation: "off" },
  },
  {
    id: "2-dlss-fg", name: "DLSS + DLSS FG 2x (via MFG Unlocker na RTX 30, backend Streamline)", notes: "Liga o MFG Unlocker e o backend Streamline.",
    requires: ["nvidia_rtx", "dlss", "mfg_unlocker", "streamline"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "dlss", frame_generator: "dlss", frame_generation: "2x" },
  },
  {
    id: "3-dlss-mvfg", name: "DLSS + MVFG 2x (gerador proprio da camada)", notes: "Comparacao sem o gerador da NVIDIA.",
    requires: ["nvidia_rtx", "dlss", "mvfg"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "dlss", frame_generator: "mvfg", frame_generation: "2x" },
  },
  {
    id: "4-fsr-fg", name: "FSR 3.1 + FSR FG 2x", notes: "Comparacao de ghosting e HUD contra DLSS FG.",
    requires: ["fsr"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "fsr", frame_generator: "fsr", frame_generation: "2x" },
  },
  {
    id: "5-xess-fg", name: "DLSS SR + XeSS-FG 2x (XeMFG do MFG Unlocker)", notes: "XeMFG em 2x pelo MFG Unlocker (o XeLL nao atua por esse caminho).",
    requires: ["nvidia_rtx", "dlss", "mfg_unlocker", "streamline", "xemfg_unlocker", "xess_runtime"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "dlss", frame_generator: "dlss", frame_generation: "2x" },
  },
  {
    id: "6-xess-sr", name: "Intel pelo unlocker: XeSS-SR + XeSS-FG 2x (build nativa + XeMFG do MFG Unlocker)", notes: "XeSS-SR pela build nativa + XeSS-FG 2x pelo MFG Unlocker.",
    requires: ["nvidia_rtx", "xess_sr", "mfg_unlocker", "streamline", "xemfg_unlocker", "xess_runtime"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "xess", frame_generator: "dlss", frame_generation: "2x" },
  },
  {
    id: "7-intel-nativo", name: "Tudo Intel nativo: XeSS-SR + XeSS-FG 2x + XeLL direto na camada (build nativa, sem Streamline nem MFG Unlocker)", notes: "XeSS-SR + XeSS-FG 2x + XeLL direto na camada.",
    requires: ["nvidia", "xess_sr", "xefg_native"], available: true, blocked_reason: null, active: true,
    tech: { upscaler: "xess", frame_generator: "xess", frame_generation: "2x" },
  },
  {
    id: "8-dlss-xefg-nativo", name: "DLSS nativo + XeSS-FG 2x + XeLL direto na camada (build nativa, sem Streamline, sem MFG Unlocker, sem DLL nova)", notes: "Igual ao 7, so troca quem escala: DLSS no lugar do XeSS-SR.",
    requires: ["nvidia_rtx", "dlss", "xefg_native"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "dlss", frame_generator: "xess", frame_generation: "2x" },
  },
  {
    id: "11-fsr-xefg-nativo", name: "FSR + XeSS-FG 2x + XeLL direto na camada (build nativa, qualquer placa com DP4a, inclusive AMD)", notes: "Igual ao 8, so troca quem escala: FSR no lugar do DLSS.",
    requires: ["fsr", "xefg_native"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "fsr", frame_generator: "xess", frame_generation: "2x" },
  },
  {
    id: "9-optiscaler-dlss-xefg", name: "OptiScaler: DLSS + XeSS-FG 2x + XeLL pelo OptiScaler (experimental, so NVIDIA RTX)", notes: "EXPERIMENTAL. Instala e ativa o OptiScaler 0.9.5 (bin/dxgi.dll); qualquer outro perfil desativa.",
    requires: ["nvidia_rtx", "dlss", "optiscaler"], available: true, blocked_reason: null, active: false,
    tech: { upscaler: "dlss", frame_generator: null, frame_generation: "off" },
  },
];

export function mockUpdate(): UpdateInfo {
  return {
    installed: "1.3.1", native_stage: "Z", checked_at: new Date().toISOString(), error: null, versao: null,
    natives: [
      { folder: "etapa-Z-v1.3.1", stage: "Z", title: "LarpCity v1.3.1 + etapa Z", based_on: "I", base_version: "v1.3.1", for_build: "LarpCity v1.3.1 - Windows NVIDIA", tests: "1754 passed, 0 failed, 57 ignored", installed: true, has_notes: true },
      { folder: "etapa-I-v1.3.1-rc.4", stage: "I", title: "LarpCity v1.3.1-rc.4 + etapa I", based_on: "J", base_version: "v1.3.1-rc.4", for_build: "LarpCity v1.3.1-rc.4 - Windows NVIDIA (release candidate)", tests: "1633/0/56", installed: false, has_notes: false },
    ],
  };
}

/** Linhas no formato do play.log (sem ANSI) a partir das amostras. */
export function logLines(s: Session): string[] {
  const out: string[] = [
    `[${s.samples[0]?.clock ?? "00:00:00"}] ${s.summary.build ?? "build ?"}`,
    `[${s.samples[0]?.clock ?? "00:00:00"}] XeSS: contexto criado (2.1.0), modo Performance, saida 2560x1440`,
  ];
  for (const x of s.samples) {
    out.push(
      `[${x.clock}] FPS ${x.fps.toFixed(1)} | ${x.ms_frame.toFixed(1)} ms | prep ${x.prep_ms.toFixed(1)} ms | draws ${x.draws} | busy ${x.busy_pct}% | ` +
      `present med ${x.present_median_ms?.toFixed(1)} p99 ${x.present_p99_ms?.toFixed(1)} max ${x.present_longest_ms?.toFixed(1)} (${x.present_frames} frames)` +
      (x.sleep_ms !== null ? ` | sleep ${x.sleep_ms.toFixed(1)} ms` : "") +
      (x.vram_mb !== null ? ` | vram ${x.vram_mb} MB` : "") +
      (x.out_fps !== null ? ` | out ${x.out_fps.toFixed(1)}` : ""),
    );
    if ((x.present_longest_ms ?? 0) > 100) out.push(`[${x.clock}] [Streamline] Frame rate over 100.00ms (${x.present_longest_ms?.toFixed(2)} ms)`);
  }
  return out;
}
