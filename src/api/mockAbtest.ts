// Comparar A/B do mock: as mesmas contas de src-tauri/src/abtest.rs (compare, first_after_update),
// para a tela no navegador mostrar o mesmo que o app.
import type { AbComparison, AbMetric, AbRow, AbSide, AbVerdict, AbWarn, AbWhich, QualityKey, QualitySettings, Session, SessionSummary } from "./types";

const MIN_S = 120;
const MAX_RATIO = 2.5;
const WARMUP_S = 60;
const TIE_PCT = 2;
const SAME = 0.01;
const KEYS: QualityKey[] = ["resolution", "upscaler", "upscaler_mode", "frame_generation", "reflex", "object_detail_distance", "frame_rate", "texture_detail"];
const METRICS: { m: AbMetric; lower: boolean; eps: number }[] = [
  { m: "fps_avg", lower: false, eps: 0 }, { m: "fps_screen", lower: false, eps: 0 },
  { m: "low1", lower: false, eps: 0 }, { m: "low01", lower: false, eps: 0 },
  { m: "stutters_pm", lower: true, eps: 0.1 }, { m: "longest_ms", lower: true, eps: 10 },
];
const r2 = (x: number) => Math.round(x * 100) / 100;
const fin = (v: number | null | undefined) => (v === null || v === undefined || !Number.isFinite(v) ? null : v);
const sha = (s: SessionSummary) => s.exe_build?.sha256?.toUpperCase() ?? null;
const settingsOf = (s: SessionSummary): QualitySettings | null => s.settings_effective ?? s.settings ?? null;

export function mockSide(s: Session): AbSide {
  const m = s.summary;
  const world = s.samples.length > 0 && m.fps_avg > 0;
  const dur = Math.max(0, m.duration_s);
  const warmup_out = world && dur >= 2 * WARMUP_S;
  let stutters_pm: number | null = null;
  let longest = m.longest_ms > 0 ? fin(m.longest_ms) : null;
  if (world) {
    if (warmup_out) {
      stutters_pm = s.stutter_times.filter((t) => t >= WARMUP_S).length / ((dur - WARMUP_S) / 60);
      const after = s.samples.filter((x) => x.t >= WARMUP_S).map((x) => x.present_longest_ms).filter((v): v is number => v !== null && Number.isFinite(v));
      if (after.length) longest = Math.max(...after);
    } else stutters_pm = m.stutters / Math.max(1 / 60, dur / 60);
  }
  return {
    id: m.id, label: m.label, started_at: m.started_at, duration_s: dur, world,
    fps_avg: world ? fin(m.fps_avg) : null,
    fps_screen: world ? fin(m.out_fps_avg ?? m.fps_avg) : null,
    generated: m.out_fps_avg !== null || !!m.tech.frame_generator,
    low1: world && m.low1_fps > 0 ? m.low1_fps : null,
    low01: world && m.low01_fps > 0 ? m.low01_fps : null,
    stutters_pm: stutters_pm === null ? null : r2(stutters_pm),
    longest_ms: world ? longest : null,
    warmup_out,
    resolution: settingsOf(m)?.resolution ?? null,
    build: sha(m),
  };
}

function row(def: (typeof METRICS)[number], a: AbSide, b: AbSide): AbRow {
  const va = a[def.m];
  const vb = b[def.m];
  let diff_pct: number | null = null;
  let better: AbWhich | null = null;
  if (va !== null && vb !== null) {
    const base = Math.max(Math.abs(va), def.eps);
    if (base > 0) diff_pct = r2(((vb - va) / base) * 100);
    const spread = Math.abs(vb - va) / Math.max(Math.abs(va), Math.abs(vb), def.eps, 1e-9);
    if (spread >= SAME) better = (vb < va) === def.lower ? "b" : "a";
  }
  return { metric: def.m, a: va, b: vb, diff_pct, lower_is_better: def.lower, better };
}

function verdictOf(a: number | null, b: number | null): AbVerdict {
  if (a === null || b === null || a <= 0 || b <= 0) return { kind: "no_data" };
  const [who, pct] = b >= a ? ["b" as const, (b / a - 1) * 100] : ["a" as const, (a / b - 1) * 100];
  return pct < TIE_PCT ? { kind: "tie", pct: r2(pct) } : { kind: "faster", who, pct: r2(pct) };
}

function steadierOf(rows: AbRow[]): AbWhich | null {
  const lowR = rows.find((r) => r.metric === "low1");
  const stR = rows.find((r) => r.metric === "stutters_pm");
  const low: AbWhich | null = lowR?.diff_pct != null && Math.abs(lowR.diff_pct) >= 5 ? (lowR.diff_pct > 0 ? "b" : "a") : null;
  let stut: AbWhich | null = null;
  if (stR && stR.a !== null && stR.b !== null) {
    const d = Math.abs(stR.a - stR.b);
    if (d >= 0.5 && d / Math.max(stR.a, stR.b) >= 0.25) stut = stR.b < stR.a ? "b" : "a";
  }
  if (low && stut && low !== stut) return null;
  return low ?? stut;
}

export function mockFirstAfterUpdate(list: SessionSummary[], id: string): boolean {
  const byTime = [...list].sort((a, b) => a.started_at.localeCompare(b.started_at) || a.id.localeCompare(b.id));
  const i = byTime.findIndex((s) => s.id === id);
  if (i < 0) return false;
  const cur = sha(byTime[i]);
  if (!cur) return false;
  // como abtest.rs: as partidas curtas da mesma versao antes desta nao contam como preparo
  for (let j = i - 1; j >= 0; j--) {
    const prev = sha(byTime[j]);
    if (!prev) continue;
    if (prev !== cur) return true;
    if (byTime[j].duration_s >= MIN_S) return false;
  }
  return false;
}

export function mockCompare(sa: Session, sb: Session, list: SessionSummary[], planned: boolean): AbComparison {
  const a = mockSide(sa);
  const b = mockSide(sb);
  const rows = METRICS.map((d) => row(d, a, b));
  const warnings: AbWarn[] = [];
  ([["a", a], ["b", b]] as const).forEach(([side, s]) => {
    if (!s.world) warnings.push({ kind: "no_world", side });
    else if (s.duration_s < MIN_S) warnings.push({ kind: "short", side, duration_s: s.duration_s });
    if (mockFirstAfterUpdate(list, s.id)) warnings.push({ kind: "first_after_update", side });
  });
  if (a.world && b.world && a.duration_s > 0 && b.duration_s > 0) {
    const ratio = Math.max(a.duration_s, b.duration_s) / Math.min(a.duration_s, b.duration_s);
    if (ratio > MAX_RATIO) warnings.push({ kind: "duration", ratio: r2(ratio) });
  }
  if (a.resolution && b.resolution && a.resolution !== b.resolution) warnings.push({ kind: "resolution", a: a.resolution, b: b.resolution });
  const x = settingsOf(sa.summary);
  const y = settingsOf(sb.summary);
  if (x && y) {
    const keys = KEYS.filter((k) => k !== "resolution" && (x[k] ?? null) !== (y[k] ?? null));
    if (keys.length) warnings.push({ kind: "preset", keys });
  }
  ([["a", sa], ["b", sb]] as const).forEach(([side, s]) => {
    const keys: QualityKey[] = [];
    for (const c of s.summary.settings_changes ?? []) if (!keys.includes(c.key as QualityKey)) keys.push(c.key as QualityKey);
    if (keys.length) warnings.push({ kind: "changed_during", side, keys });
  });
  if (a.build && b.build && a.build !== b.build) warnings.push({ kind: "build" });
  const comparable = warnings.every((w) => planned && w.kind === "preset");
  return { a, b, rows, verdict: verdictOf(a.fps_avg, b.fps_avg), steadier: steadierOf(rows), warnings, comparable };
}
