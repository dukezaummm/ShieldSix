// Contas do contrato ("Contas"), iguais nos dois lados. Usadas pelo mock e pela sessao ao vivo.
import type { Sample, Session, SessionSummary } from "../api/types";

export function median(xs: number[]): number {
  if (xs.length === 0) return 0;
  const s = [...xs].sort((a, b) => a - b);
  const m = Math.floor(s.length / 2);
  return s.length % 2 ? s[m] : (s[m - 1] + s[m]) / 2;
}

/** Percentil ponderado (q de 0 a 1): ordena por valor e acumula o peso. */
export function weightedPercentile(pairs: { v: number; w: number }[], q: number): number {
  const s = pairs.filter((p) => p.w > 0).sort((a, b) => a.v - b.v);
  if (s.length === 0) return 0;
  const total = s.reduce((acc, p) => acc + p.w, 0);
  let cum = 0;
  for (const p of s) {
    cum += p.w;
    if (cum >= q * total) return p.v;
  }
  return s[s.length - 1].v;
}

const r2 = (x: number) => Math.round(x * 100) / 100;

/** k-esimo maior (1 = o maior; k limitado a lista). */
function kthLargest(xs: number[], k: number): number {
  if (xs.length === 0) return 0;
  const s = [...xs].sort((a, b) => b - a);
  return s[Math.min(Math.max(k, 1), s.length) - 1];
}

/**
 * A mesma conta do backend (perf::tail_frame_ms, contrato "Contas"): [ms no 1% mais lento, ms no 0,1% mais lento].
 * N = soma dos present_frames. 0,1%: k-esimo maior present_longest_ms, k = teto(N/1000).
 * 1%: cada janela de n quadros entra com teto(n/100) quadros (o maior uma vez, o resto no p99); k = teto(N/100).
 */
export function tailFrameMs(samples: Sample[]): [number, number] {
  const wins = samples.filter((s) => (s.present_frames ?? 0) > 0 && s.present_p99_ms !== null && s.present_longest_ms !== null);
  const total = wins.reduce((a, s) => a + (s.present_frames ?? 0), 0);
  if (total === 0) return [0, 0];
  const slowest: number[] = [];
  for (const s of wins) {
    slowest.push(s.present_longest_ms ?? 0);
    for (let i = 1; i < Math.ceil((s.present_frames ?? 0) / 100); i++) slowest.push(s.present_p99_ms ?? 0);
  }
  return [
    kthLargest(slowest, Math.ceil(total / 100)),
    kthLargest(wins.map((s) => s.present_longest_ms ?? 0), Math.ceil(total / 1000)),
  ];
}

/** Resumo da sessao em andamento, montado das amostras ao vivo (perf-sample). */
export function liveSession(samples: Sample[], startedAt: string | null): Session {
  const world = samples.filter((s) => s.draws >= 500);
  const win = world.length > 1 ? (world[world.length - 1].t - world[0].t) / (world.length - 1) : 5;
  const frames = world.reduce((a, s) => a + (s.present_frames ?? 0), 0);
  const fpsAvg = frames > 0 && world.every((s) => s.present_frames !== null)
    ? frames / Math.max(1e-9, world.length * win)
    : world.reduce((a, s) => a + s.fps, 0) / Math.max(1, world.length);
  const [p99, p999] = tailFrameMs(world);
  const stutterTimes = world.filter((s) => (s.present_longest_ms ?? 0) > 100).map((s) => s.t);
  const outs = world.map((s) => s.out_fps).filter((v): v is number => v !== null);
  const sleeps = world.map((s) => s.sleep_ms).filter((v): v is number => v !== null);
  const vrams = world.map((s) => s.vram_mb).filter((v): v is number => v !== null);
  const summary: SessionSummary = {
    id: "live",
    label: "live",
    started_at: startedAt ?? new Date().toISOString(),
    duration_s: Math.round(world.length * win),
    build: null,
    tech: { upscaler: null, frame_generator: null, recording_threads: null },
    fps_avg: r2(fpsAvg),
    fps_median: r2(median(world.map((s) => s.fps))),
    low1_fps: p99 > 0 ? r2(1000 / p99) : 0,
    low01_fps: p999 > 0 ? r2(1000 / p999) : 0,
    out_fps_avg: outs.length ? r2(outs.reduce((a, b) => a + b, 0) / outs.length) : null,
    stutters: stutterTimes.length,
    longest_ms: Math.max(0, ...world.map((s) => s.present_longest_ms ?? 0)),
    prep_ms_median: r2(median(world.map((s) => s.prep_ms))),
    draws_median: Math.round(median(world.map((s) => s.draws))),
    vram_max_mb: vrams.length ? Math.max(...vrams) : null,
    sleep_ms_median: sleeps.length ? r2(median(sleeps)) : null,
    xess_sr: null, xefg: null, xell: null, dstorage: null, notes: [],
  };
  return { summary, samples: world, stutter_times: stutterTimes };
}
