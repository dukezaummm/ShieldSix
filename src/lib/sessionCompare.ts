// Veredito da comparacao de sessoes: quem foi melhor, por quanto e quanto da para confiar nisso.
// Sem React: so contas, para a tela (ComparePanel) e para conferir no node.
//
// Pontuacao (0 a 100, documentada aqui e no "?" da tela):
//   cada metrica da a cada sessao uma nota relativa a melhor sessao daquela metrica
//     maior e melhor: valor / melhor            (ex.: 20 fps contra 25 fps = 0,80)
//     menor e melhor: (melhor + e) / (valor + e) (e evita divisao por zero: 0 travadas/min)
//   nota final = soma(peso x nota) / soma dos pesos das metricas que TODAS as sessoes tem, x 100.
//   Pesos (latencia e fluidez primeiro, a pedido do dono):
//     1% low 25 · travadas/min 25 · FPS base medio 18 · latencia (sleep XeLL/Reflex) 12
//     0,1% low 8 · maior travada 6 · FPS exibido (com geracao de quadros) 4 · pico de VRAM 2
//   O FPS exibido pesa pouco: quadros gerados nao respondem ao controle como os do jogo.
//
// Aquecimento: travadas e maior travada ignoram os primeiros 60 s do mundo (compilacao de shaders),
// quando a sessao tem tempo de sobra (>= 2 min no mundo); as stutter_times e os t das amostras
// contam do primeiro quadro no mundo, como o backend (perf.rs) grava.
//
// Latencia: o sleep do XeLL e o do Reflex medem coisas diferentes, e com geracao de quadros ligada
// o sleep tambem muda de sentido. Se as sessoes diferem nisso, a linha aparece mas fica fora da nota
// ("nao comparavel").

import type { QualityKey, Session, SessionSummary } from "../api/types";

export const WARMUP_S = 60;
export const MIN_RELIABLE_S = 180;
export const MAX_DURATION_RATIO = 3;
/** Diferenca de nota abaixo disto: empate tecnico. */
export const TIE_POINTS = 2;

export type MetricKey = "low1" | "stutMin" | "fpsBase" | "latency" | "low01" | "longest" | "fpsOut" | "vram";

export type MetricDef = { key: MetricKey; weight: number; lowerIsBetter: boolean; eps: number; digits: number };

/** Ordem = ordem das linhas na tela. */
export const METRICS: MetricDef[] = [
  { key: "fpsBase", weight: 18, lowerIsBetter: false, eps: 0, digits: 1 },
  { key: "fpsOut", weight: 4, lowerIsBetter: false, eps: 0, digits: 1 },
  { key: "low1", weight: 25, lowerIsBetter: false, eps: 0, digits: 1 },
  { key: "low01", weight: 8, lowerIsBetter: false, eps: 0, digits: 2 },
  { key: "stutMin", weight: 25, lowerIsBetter: true, eps: 0.1, digits: 2 },
  { key: "longest", weight: 6, lowerIsBetter: true, eps: 10, digits: 0 },
  { key: "latency", weight: 12, lowerIsBetter: true, eps: 1, digits: 1 },
  { key: "vram", weight: 2, lowerIsBetter: true, eps: 1, digits: 0 },
];

export type SessionMetrics = Record<MetricKey, number | null> & {
  /** os 60 s iniciais ficaram de fora das travadas */
  warmupExcluded: boolean;
  /** tem amostras no mundo */
  hasWorld: boolean;
  durationS: number;
};

const fin = (v: number | null | undefined): number | null => (v === null || v === undefined || !Number.isFinite(v) ? null : v);

export function sessionMetrics(s: Session): SessionMetrics {
  const sm = s.summary;
  const hasWorld = s.samples.length > 0 && sm.fps_avg > 0;
  const dur = Math.max(0, sm.duration_s);
  const warmupExcluded = hasWorld && dur >= 2 * WARMUP_S;
  let stutMin: number | null = null;
  // 0 = sem dado de apresentacao (o backend soma a partir de 0): falta de medida, nao "0 ms"
  let longest: number | null = sm.longest_ms > 0 ? fin(sm.longest_ms) : null;
  if (hasWorld) {
    if (warmupExcluded) {
      const n = s.stutter_times.filter((x) => x >= WARMUP_S).length;
      stutMin = n / ((dur - WARMUP_S) / 60);
      const after = s.samples.filter((x) => x.t >= WARMUP_S).map((x) => x.present_longest_ms).filter((v): v is number => v !== null && Number.isFinite(v));
      if (after.length > 0) longest = Math.max(...after);
    } else {
      stutMin = sm.stutters / Math.max(1 / 60, dur / 60);
    }
  }
  return {
    fpsBase: hasWorld ? fin(sm.fps_avg) : null,
    fpsOut: hasWorld ? fin(sm.out_fps_avg) : null,
    low1: hasWorld && sm.low1_fps > 0 ? sm.low1_fps : null,
    low01: hasWorld && sm.low01_fps > 0 ? sm.low01_fps : null,
    stutMin,
    longest: hasWorld ? longest : null,
    latency: hasWorld ? fin(sm.sleep_ms_median) : null,
    vram: hasWorld ? fin(sm.vram_max_mb) : null,
    warmupExcluded,
    hasWorld,
    durationS: dur,
  };
}

/** Nota 0..1 de um valor contra o melhor da linha. */
export function relScore(def: MetricDef, v: number, best: number): number {
  if (def.lowerIsBetter) return Math.min(1, (best + def.eps) / Math.max(1e-9, v + def.eps));
  return best > 0 ? Math.min(1, v / best) : 0;
}

export type Row = {
  def: MetricDef;
  values: (number | null)[];
  /** indice da melhor (null: sem valor ou todas iguais) */
  best: number | null;
  /** diferenca de cada uma contra a melhor, em %, com sinal do valor (ex.: -12 = 12% menos fps; +50 = 50% mais travadas) */
  deltaPct: (number | null)[];
  /** a linha entra na nota (todas as sessoes ranqueadas tem o valor) */
  scored: boolean;
  /** valores medidos de jeitos diferentes (latencia com XeLL x Reflex, ou FG ligado x desligado): fora da nota */
  incomparable?: boolean;
};

export type Part = { key: MetricKey; weight: number; scores: (number | null)[] };

/** up: so no ponto fraco de "menor e melhor": quanto a vencedora tem a mais, em %, com base minima eps (0 contra 0,5 nao vira infinito) */
export type Reason = { key: MetricKey; lowerIsBetter: boolean; pct: number; times: number | null; up?: number };

export type Caveat =
  | { kind: "short"; idx: number; durationS: number }
  | { kind: "noWorld"; idx: number }
  | { kind: "durationRatio"; ratio: number }
  | { kind: "builds" }
  | { kind: "tech" }
  | { kind: "close"; points: number }
  | { kind: "settingsChanged"; idx: number; keys: QualityKey[] };

export type Verdict = {
  metrics: SessionMetrics[];
  rows: Row[];
  parts: Part[];
  /** nota 0..100 (null: fora do ranking, sem amostras no mundo) */
  scores: (number | null)[];
  winner: number | null;
  runnerUp: number | null;
  /** ate 3 vantagens da vencedora sobre a segunda, da que mais pesa para a que menos pesa */
  reasons: Reason[];
  /** maior desvantagem da vencedora (que pesa), para o veredito nao esconder nada */
  weakness: Reason | null;
  caveats: Caveat[];
  confident: boolean;
};

/** linhas com diferenca menor que 1% nao ganham coroa */
const SAME = 0.01;

export function compareSessions(sessions: Session[], opts: { buildsDiffer?: boolean } = {}): Verdict {
  const metrics = sessions.map(sessionMetrics);
  const ranked = metrics.map((m, i) => (m.hasWorld ? i : -1)).filter((i) => i >= 0);
  const latencyKinds = new Set(ranked.map((i) => latencyKind(sessions[i].summary)));

  const rows: Row[] = METRICS.map((def) => {
    const values = metrics.map((m) => m[def.key]);
    const present = values.map((v, i) => ({ v, i })).filter((x): x is { v: number; i: number } => x.v !== null);
    let best: number | null = null;
    if (present.length > 1) {
      const sorted = [...present].sort((a, b) => (def.lowerIsBetter ? a.v - b.v : b.v - a.v));
      const top = sorted[0].v;
      const bottom = sorted[sorted.length - 1].v;
      const spread = Math.abs(top - bottom) / Math.max(1e-9, Math.abs(top) + def.eps);
      if (spread > SAME) best = sorted[0].i;
    }
    const ref = best !== null ? values[best] : null;
    const deltaPct = values.map((v) => (v === null || ref === null || ref === 0 ? null : ((v - ref) / Math.abs(ref)) * 100));
    const incomparable = def.key === "latency" && latencyKinds.size > 1;
    const scored = !incomparable && ranked.length > 1 && ranked.every((i) => values[i] !== null);
    return { def, values, best: incomparable ? null : best, deltaPct: incomparable ? values.map(() => null) : deltaPct, scored, incomparable };
  });

  const parts: Part[] = rows.filter((r) => r.scored).map((r) => {
    const vals = ranked.map((i) => r.values[i] as number);
    const best = r.def.lowerIsBetter ? Math.min(...vals) : Math.max(...vals);
    return { key: r.def.key, weight: r.def.weight, scores: r.values.map((v, i) => (ranked.includes(i) && v !== null ? relScore(r.def, v, best) : null)) };
  });
  const wsum = parts.reduce((a, p) => a + p.weight, 0);
  const scores = sessions.map((_, i) => (ranked.includes(i) && wsum > 0 ? (parts.reduce((a, p) => a + p.weight * (p.scores[i] ?? 0), 0) / wsum) * 100 : null));

  const order = ranked.filter((i) => scores[i] !== null).sort((a, b) => (scores[b] as number) - (scores[a] as number));
  const winner = order.length > 1 ? order[0] : null;
  const runnerUp = order.length > 1 ? order[1] : null;

  const reasons: Reason[] = [];
  let weakness: Reason | null = null;
  if (winner !== null && runnerUp !== null) {
    const cands: (Reason & { w: number; weight: number })[] = [];
    const cons: (Reason & { w: number; weight: number })[] = [];
    for (const r of rows) {
      if (!r.scored) continue;
      const a = r.values[winner] as number;
      const b = r.values[runnerUp] as number;
      if (a === b) continue;
      const better = r.def.lowerIsBetter ? a < b : a > b;
      const hi = Math.max(a, b);
      const lo = Math.min(a, b);
      // menor e melhor: "x vezes menos" quando passa de 2x; senao % de reducao. Maior e melhor: % de ganho.
      const pct = r.def.lowerIsBetter ? ((hi - lo) / Math.max(1e-9, hi)) * 100 : ((hi - lo) / Math.max(1e-9, lo)) * 100;
      const times = r.def.lowerIsBetter && lo > 0 && hi / lo >= 2 ? hi / lo : null;
      if (pct < 2) continue;
      const up = !better && r.def.lowerIsBetter ? ((hi - lo) / Math.max(lo, r.def.eps, 1e-9)) * 100 : undefined;
      const item = { key: r.def.key, lowerIsBetter: r.def.lowerIsBetter, pct, times, up, weight: r.def.weight, w: r.def.weight * Math.min(pct, 100) };
      (better ? cands : cons).push(item);
    }
    cands.sort((x, y) => y.w - x.w);
    cons.sort((x, y) => y.w - x.w);
    reasons.push(...cands.slice(0, 3).map(({ w: _w, weight: _k, ...r }) => r));
    const c = cons.find((x) => x.weight >= 8);
    if (c) { const { w: _w, weight: _k, ...r } = c; weakness = r; }
  }

  const caveats: Caveat[] = [];
  metrics.forEach((m, i) => {
    if (!m.hasWorld) caveats.push({ kind: "noWorld", idx: i });
    else if (m.durationS < MIN_RELIABLE_S) caveats.push({ kind: "short", idx: i, durationS: m.durationS });
  });
  const durs = ranked.map((i) => metrics[i].durationS).filter((d) => d > 0);
  if (durs.length > 1) {
    const ratio = Math.max(...durs) / Math.min(...durs);
    if (ratio > MAX_DURATION_RATIO) caveats.push({ kind: "durationRatio", ratio });
  }
  const builds = new Set(sessions.map((s) => s.summary.build ?? ""));
  if (opts.buildsDiffer || builds.size > 1) caveats.push({ kind: "builds" });
  const techs = new Set(sessions.map((s) => `${s.summary.tech.upscaler ?? ""}|${s.summary.tech.frame_generator ?? ""}`));
  if (techs.size > 1) caveats.push({ kind: "tech" });
  sessions.forEach((s, i) => {
    const keys = changedKeys(s.summary);
    if (keys.length > 0) caveats.push({ kind: "settingsChanged", idx: i, keys });
  });
  if (winner !== null && runnerUp !== null) {
    const gap = (scores[winner] as number) - (scores[runnerUp] as number);
    if (gap < TIE_POINTS) caveats.push({ kind: "close", points: gap });
  }

  return { metrics, rows, parts, scores, winner, runnerUp, reasons, weakness, caveats, confident: winner !== null && caveats.length === 0 };
}

/** Com geracao de quadros nesta sessao: gerador no resumo, FPS exibido medido, ou frame_generation ligado. */
function fgOn(sm: SessionSummary): boolean {
  if (sm.tech.frame_generator || sm.out_fps_avg != null) return true;
  const fg = sm.settings_effective?.frame_generation ?? sm.settings?.frame_generation;
  return !!fg && fg !== "off";
}

/** De onde vem o sleep da latencia: XeLL ou Reflex, com ou sem geracao de quadros. */
export function latencyKind(sm: SessionSummary): string {
  return `${sm.xell?.active ? "xell" : "reflex"}|${fgOn(sm) ? "fg" : "nofg"}`;
}

/** Chaves de qualidade mudadas no menu durante a sessao (sem repetir, na ordem). */
export function changedKeys(sm: SessionSummary): QualityKey[] {
  const out: QualityKey[] = [];
  for (const c of sm.settings_changes ?? []) if (!out.includes(c.key as QualityKey)) out.push(c.key as QualityKey);
  return out;
}

/**
 * Um ajuste de qualidade da sessao para mostrar: o efetivo (o que valeu na maior parte do tempo no mundo);
 * mudou durante a sessao: "efetivo (inicio → fim)", ou "inicio → fim" quando o log nao diz quando mudou.
 * null: resumo antigo ou ajuste fora do log.
 */
export function settingText(sm: SessionSummary, key: QualityKey): string | null {
  const start = sm.settings?.[key] ?? null;
  const changes = (sm.settings_changes ?? []).filter((c) => c.key === key);
  if (changes.length === 0) return start;
  const from = start ?? changes[0].from;
  const last = changes[changes.length - 1].to;
  const eff = sm.settings_effective?.[key] ?? null;
  return eff ? `${eff} (${from} → ${last})` : `${from} → ${last}`;
}

/** O chip de modo do upscaler: efetivo, com "*" quando mudou durante a sessao. */
export function modeChip(sm: SessionSummary): string | null {
  const changed = (sm.settings_changes ?? []).some((c) => c.key === "upscaler_mode");
  const v = sm.settings_effective?.upscaler_mode ?? sm.settings?.upscaler_mode ?? null;
  if (!v) return null;
  return changed ? `${v}*` : v;
}

// Campos que mudam entre as sessoes (para mostrar o motivo da diferenca).
export type DiffKey = "upscaler" | "frameGen" | "upscalerMode" | "lod" | "frameRate" | "threads" | "build";
export function differingFields(sessions: Session[]): { key: DiffKey; values: (string | null)[] }[] {
  const get: Record<DiffKey, (s: Session) => string | null> = {
    upscaler: (s) => s.summary.tech.upscaler,
    frameGen: (s) => s.summary.tech.frame_generator,
    upscalerMode: (s) => settingText(s.summary, "upscaler_mode"),
    lod: (s) => settingText(s.summary, "object_detail_distance"),
    frameRate: (s) => settingText(s.summary, "frame_rate"),
    threads: (s) => (s.summary.tech.recording_threads === null ? null : String(s.summary.tech.recording_threads)),
    build: (s) => s.summary.build,
  };
  // Ajustes de qualidade so quando todas tem o resumo novo (um antigo nao diz o modo, nao e "nenhum").
  const allSettings = sessions.every((s) => !!s.summary.settings);
  const fromSettings: DiffKey[] = ["upscalerMode", "lod", "frameRate"];
  return (Object.keys(get) as DiffKey[])
    .filter((key) => allSettings || !fromSettings.includes(key))
    .map((key) => ({ key, values: sessions.map(get[key]) }))
    .filter((d) => new Set(d.values.map((v) => v ?? "")).size > 1);
}
