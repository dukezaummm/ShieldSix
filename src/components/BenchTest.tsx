import { useEffect, useMemo, useState } from "react";
import { Gauge, Play } from "lucide-react";
import { api, type BenchMetrics, type BenchReport, type SessionSummary } from "../api";
import { Pane } from "./Panel";
import { Dropdown } from "./Dropdown";
import { tpl, useI18n } from "../i18n";

/** A tecla que o jogo usa para marcar o inicio e o fim de cada trecho (motor: larp_gpu::bench::KEY). */
export const BENCH_KEY = "F2";
/** Sufixo da pasta das sessoes do teste (bench.rs LABEL). */
const SUFFIX = /-teste-desempenho(?:-\d+)?$/;

export function isBenchSession(s: SessionSummary): boolean {
  return SUFFIX.test(s.id);
}

/** Linhas da tabela: os trechos na ordem, depois o geral (um trecho que so uma das partidas tem fica com "-"). */
export function benchRows(reports: BenchReport[]): { key: string; n: number | null }[] {
  const ns = [...new Set(reports.flatMap((r) => r.parts.map((p) => p.n)))].sort((a, b) => a - b);
  return [...ns.map((n) => ({ key: `p${n}`, n })), { key: "all", n: null }];
}

function metricsOf(r: BenchReport, n: number | null): BenchMetrics | null {
  if (n === null) return r.overall;
  return r.parts.find((p) => p.n === n)?.m ?? null;
}

/** "Teste de desempenho": o roteiro de 3 trechos, o botao que abre o jogo com o teste e o relatorio. */
export function BenchTest({ sessions, blocked, onPlay }: { sessions: SessionSummary[] | null; blocked: boolean; onPlay: () => void }) {
  const { t, f } = useI18n();
  const b = t.tests.bench;
  const runs = useMemo(() => (sessions ?? []).filter(isBenchSession), [sessions]);
  const [a, setA] = useState<string | null>(null);
  const [c, setC] = useState<string>("");
  const [reports, setReports] = useState<BenchReport[] | null>(null);

  // a partida mais nova por padrao; comparar com a anterior quando houver
  useEffect(() => {
    if (!runs.length) { setA(null); return; }
    if (!a || !runs.some((s) => s.id === a)) {
      setA(runs[0].id);
      setC(runs[1]?.id ?? "");
    }
  }, [runs, a]);

  useEffect(() => {
    if (!a) { setReports(null); return; }
    let live = true;
    const ids = c && c !== a ? [a, c] : [a];
    api.benchReport(ids).then((r) => { if (live) setReports(r); }).catch(() => { if (live) setReports(null); });
    return () => { live = false; };
  }, [a, c]);

  const items = runs.map((s) => ({ id: s.id, label: f.datetime(s.started_at) }));
  const nameOf = (id: string) => { const s = runs.find((x) => x.id === id); return s ? f.datetime(s.started_at) : id; };
  const partName = (n: number | null) => n === null ? b.overall : n === 1 ? b.part1 : n === 2 ? b.part2 : n === 3 ? b.part3 : tpl(b.partN, { n });
  const cell = (m: BenchMetrics | null, fn: (m: BenchMetrics) => string) => (m ? fn(m) : "-");
  const perMin = (count: number, m: BenchMetrics) => m.seconds > 0 ? tpl(b.perMin, { n: count, m: f.num((60 * count) / m.seconds, 1) }) : String(count);
  const rows = reports ? benchRows(reports) : [];
  const full: [string, (m: BenchMetrics) => string][] = [
    [b.colDur, (m) => `${f.num(m.seconds, 0)} s`],
    [b.colFrames, (m) => (m.frames === null ? "-" : f.num(m.frames, 0))],
    [b.colFps, (m) => f.num(m.fps, 1)],
    [b.colP99, (m) => `${f.num(m.p99_ms, 1)} ms`],
    [b.colP99w, (m) => `${f.num(m.p99_worst_ms, 1)} ms`],
    [b.colWorst, (m) => `${f.num(m.worst_ms, 0)} ms`],
    [b.colH50, (m) => perMin(m.h50, m)],
    [b.colH100, (m) => perMin(m.h100, m)],
    [b.colVram, (m) => (m.vram_peak_mb ? `${f.mb(m.vram_peak_mb)} / ${f.mb(m.vram_median_mb)}` : "-")],
  ];

  return (
    <div className="panes">
      <Pane label={b.title}>
        <p className="tst-p">{b.lead}</p>
        <ol className="tst-steps">
          {[b.step1, b.step2, b.step3].map((x, i) => (
            <li key={i}><span className="tst-step-n" aria-hidden>{i + 1}</span><span>{x}</span></li>
          ))}
        </ol>
        <p className="tst-p"><b>{tpl(b.key, { k: BENCH_KEY })}</b></p>
        <button type="button" className="btn-wide sm" disabled={blocked} onClick={onPlay}>
          <span className="btn-wide-t"><Play size={14} aria-hidden />{b.play}</span>
        </button>
        <p className="help-p pane-end">{b.once}</p>
      </Pane>
      <Pane label={<><Gauge size={14} aria-hidden /> {b.results}</>}>
        {!runs.length || !a ? (
          <p className="help-p top">{b.none}</p>
        ) : (
          <>
            <div className="bench-pick">
              <Dropdown label={b.run} items={items} value={a} onChange={(id) => { setA(id); if (id === c) setC(""); }} />
              <Dropdown label={b.compareWith} items={[{ id: "", label: b.noCompare }, ...items.filter((i) => i.id !== a)]} value={c} onChange={setC} />
            </div>
            {reports && (
              <>
                {rows.map((r) => {
                  const ms = reports.map((rep) => metricsOf(rep, r.n));
                  return (
                    <table key={r.key} className="tst-cmp bench-t">
                      <thead>
                        <tr><th scope="col">{partName(r.n)}</th>{reports.map((rep) => <th key={rep.id} scope="col">{nameOf(rep.id)}</th>)}</tr>
                      </thead>
                      <tbody>
                        <tr><th scope="row">{b.rowMain}</th>{ms.map((m, i) => <td key={i}>{cell(m, (m) => `${f.num(m.fps, 1)} / ${f.num(m.p99_ms, 1)} ms`)}</td>)}</tr>
                        <tr><th scope="row">{b.rowWorst}</th>{ms.map((m, i) => <td key={i}>{cell(m, (m) => `${f.num(m.p99_worst_ms, 1)} / ${f.num(m.worst_ms, 0)} ms`)}</td>)}</tr>
                      </tbody>
                    </table>
                  );
                })}
                {reports.some((r) => !r.marked) && <p className="help-p">{b.unmarked}</p>}
                <details className="bench-full">
                  <summary>{b.full}</summary>
                  {rows.map((r) => {
                    const ms = reports.map((rep) => metricsOf(rep, r.n));
                    return (
                      <table key={r.key} className="tst-cmp bench-t">
                        <thead>
                          <tr><th scope="col">{partName(r.n)}</th>{reports.map((rep) => <th key={rep.id} scope="col">{nameOf(rep.id)}</th>)}</tr>
                        </thead>
                        <tbody>
                          {full.map(([name, fn]) => (
                            <tr key={name}><th scope="row">{name}</th>{ms.map((m, i) => <td key={i}>{cell(m, fn)}</td>)}</tr>
                          ))}
                        </tbody>
                      </table>
                    );
                  })}
                </details>
                <p className="help-p pane-end">{b.p99What}</p>
              </>
            )}
          </>
        )}
      </Pane>
    </div>
  );
}
