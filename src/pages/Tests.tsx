import { useMemo } from "react";
import { Cpu, Play, ShieldCheck, TriangleAlert, Trophy } from "lucide-react";
import type { SessionSummary, TestId } from "../api";
import { SERIES } from "../components/charts/common";
import { PageHead, Pane } from "../components/Panel";
import { BenchTest } from "../components/BenchTest";
import { tpl, useI18n, type Dict } from "../i18n";
import { useStore } from "../state/store";

type Letter = "A" | "B" | "C";
type T = Dict["tests"];
/** Os textos das opcoes (o "bench" e o bloco do teste de desempenho). */
type K = Exclude<keyof T, "bench">;

// Os ids "ryzen-N" e os nomes de pasta "teste-ryzen-N-..." ficam como estao (sessoes antigas e os .bat
// do kit); a tela nunca os mostra. A = 8 threads (padrao do LARP), B = 6, C = 5 com async compute.
const RUNS: { id: TestId; prefix: string; letter: Letter; name: K; what: K; when: K }[] = [
  { id: "ryzen-1", prefix: "teste-ryzen-1", letter: "A", name: "optA", what: "optAWhat", when: "optAWhen" },
  { id: "ryzen-2", prefix: "teste-ryzen-2", letter: "B", name: "optB", what: "optBWhat", when: "optBWhen" },
  { id: "ryzen-3", prefix: "teste-ryzen-3", letter: "C", name: "optC", what: "optCWhat", when: "optCWhen" },
];

/** Dica pelo numero de nucleos fisicos (qualquer CPU): 4 ou menos = C, 5 a 7 = B, 8 ou mais = A. */
export function suggestFor(cores: number): Letter | null {
  if (!cores || cores < 1) return null;
  if (cores <= 4) return "C";
  if (cores < 8) return "B";
  return "A";
}

type Row = { letter: Letter; s: SessionSummary; stutMin: number; frameMs: number };
type Decided = "byLow1" | "byStut" | "byAvg";

/** Vencedora: 1% low primeiro, depois travadas por minuto, depois FPS medio; diferenca menor que 2% empata. */
export function pickWinner(rows: Row[]): { letter: Letter; by: Decided } | null {
  if (rows.length < 2) return null;
  const TOL = 0.02;
  const bestLow = Math.max(...rows.map((r) => r.s.low1_fps));
  let pool = rows.filter((r) => r.s.low1_fps >= bestLow * (1 - TOL));
  if (pool.length === 1) return { letter: pool[0].letter, by: "byLow1" };
  const bestStut = Math.min(...pool.map((r) => r.stutMin));
  // travadas: 2% ou 0,1 por minuto, o que for maior (contagens pequenas)
  pool = pool.filter((r) => r.stutMin <= Math.max(bestStut * (1 + TOL), bestStut + 0.1));
  if (pool.length === 1) return { letter: pool[0].letter, by: "byStut" };
  const top = pool.reduce((a, b) => (b.s.fps_avg > a.s.fps_avg ? b : a));
  return { letter: top.letter, by: "byAvg" };
}

export function Tests() {
  const { t, f } = useI18n();
  const tt = t.tests;
  const { sessions, game, info, play, rebuilding, kitBusy, splash } = useStore();

  // sessao mais nova de cada opcao (a lista vem da mais nova para a mais velha)
  const latest = useMemo(() => {
    const out: Partial<Record<TestId, SessionSummary>> = {};
    for (const r of RUNS) {
      // pela pasta da sessao (o id, "<data-hora>-teste-ryzen-N"), que nao muda ao renomear; o rotulo so
      // para sessoes antigas sem o sufixo na pasta
      const inId = new RegExp(`-${r.prefix}(?:-|$)`);
      const s = sessions?.find((x) => inId.test(x.id)) ?? sessions?.find((x) => x.label.startsWith(r.prefix));
      if (s) out[r.id] = s;
    }
    return out;
  }, [sessions]);

  const rows: Row[] = RUNS.flatMap((r) => {
    const s = latest[r.id];
    if (!s) return [];
    const min = s.duration_s > 0 ? s.duration_s / 60 : 0;
    return [{ letter: r.letter, s, stutMin: min > 0 ? s.stutters / min : s.stutters, frameMs: s.fps_avg > 0 ? 1000 / s.fps_avg : 0 }];
  });
  const win = pickWinner(rows);
  // o mesmo portao da Home: o teste precisa do kit (medir.ps1); o backend recusaria com toast vermelho
  const reason = !info ? null
    : game.running ? t.common.gameOpenBlocked
    : !info.larp_found ? t.home.larpMissing
    : !info.kit_found ? t.home.kitMissing
    : rebuilding ? t.home.rebuildingBlocked
    : kitBusy ? t.home.kitBusyBlocked
    : null;
  const blocked = !info || !!reason || !!splash;

  const cores = info?.cores ?? 0;
  const threads = info?.threads ?? 0;
  const hint = suggestFor(cores);
  const hintText = hint === "A" ? tt.hintA : hint === "B" ? tt.hintB : hint === "C" ? tt.hintC : tt.hintNone;
  const specs = cores > 0 ? tpl(tt.cpuCores, { c: cores, t: threads }) : threads > 0 ? tpl(tt.cpuThreads, { t: threads }) : null;

  // melhor valor de cada coluna (destaque na tabela)
  const best = rows.length >= 2 ? {
    avg: Math.max(...rows.map((r) => r.s.fps_avg)),
    low: Math.max(...rows.map((r) => r.s.low1_fps)),
    stut: Math.min(...rows.map((r) => r.stutMin)),
    frame: Math.min(...rows.map((r) => r.frameMs)),
  } : null;

  return (
    <div className="stack">
      <PageHead title={tt.title} sub={tt.sub} />

      <div className="panes">
        <Pane label={tt.introTitle} className="tst-intro">
          <p className="tst-p">{tt.intro1}</p>
          <p className="tst-p">{tt.intro2}</p>
          <div className="tst-safe pane-end"><ShieldCheck size={16} aria-hidden /><span>{tt.safe}</span></div>
        </Pane>
        <Pane label={tt.cpuTitle} className="tst-cpu">
          <div className="tst-cpu-id">
            <Cpu size={18} aria-hidden />
            <div>
              <b>{info?.cpu || tt.cpuUnknown}</b>
              {specs && <span>{specs}</span>}
            </div>
          </div>
          <p className="tst-hint">
            {hint && <span className="tst-hint-l" style={{ color: SERIES["ABC".indexOf(hint)], borderColor: SERIES["ABC".indexOf(hint)] }} aria-hidden>{hint}</span>}
            <span>{hintText}</span>
          </p>
          <p className="help-p pane-end">{win ? tpl(tt.measured, { l: win.letter }) : tt.hintNote}</p>
        </Pane>
      </div>

      {reason && <p className="warn small" role="status"><TriangleAlert size={12} aria-hidden /> {reason}</p>}

      <div className="test-grid">
        {RUNS.map((r, i) => {
          const s = latest[r.id];
          return (
            <Pane key={r.id} className={`test-card${win?.letter === r.letter ? " won" : ""}`}
              label={<><span className="test-letter" style={{ color: SERIES[i], borderColor: SERIES[i] }} aria-hidden>{r.letter}</span>{tpl(tt.option, { l: r.letter })}</>}
              hint={win?.letter === r.letter
                ? <span className="badge ok">{tt.winnerTag}</span>
                : hint === r.letter ? <span className="badge cyan">{tt.suggested}</span> : undefined}>
              <h3>{tt[r.name]}</h3>
              <p className="tst-line">{tt[r.what]}</p>
              <p className="tst-line faint">{tt[r.when]}</p>
              <div className={`tst-state${s ? " done" : ""}`}>
                {s ? (
                  <>
                    <span className="tst-state-d">{tpl(tt.testedOn, { d: f.datetime(s.started_at) })}</span>
                    <dl className="test-nums">
                      <div><dt>{tt.colAvg}</dt><dd><b>{f.num(s.fps_avg, 1)}</b></dd></div>
                      <div><dt>{tt.colLow1}</dt><dd><b>{f.num(s.low1_fps, 1)}</b></dd></div>
                    </dl>
                  </>
                ) : <span className="tst-state-d">{tt.notTested}</span>}
              </div>
              <button type="button" className="btn-wide sm" disabled={blocked} onClick={() => void play({ kind: "test", test: r.id })}>
                <span className="btn-wide-t"><Play size={14} aria-hidden />{tt.play}</span>
              </button>
            </Pane>
          );
        })}
      </div>

      <div className="panes">
        <Pane label={tt.how}>
          <ol className="tst-steps">
            {[tt.step1, tt.step2, tt.step3, tt.step4].map((x, i) => (
              <li key={i}><span className="tst-step-n" aria-hidden>{i + 1}</span><span>{x}</span></li>
            ))}
          </ol>
          <p className="help-p pane-end tst-why">{tt.asyncWhy}</p>
        </Pane>
        <Pane label={tt.compareTitle} hint={rows.length >= 2 ? `${rows.length}/3` : undefined}>
          {best ? (
            <>
              <table className="tst-cmp">
                <thead>
                  <tr><th scope="col">{tt.colOpt}</th><th scope="col">{tt.colAvg}</th><th scope="col">{tt.colLow1}</th><th scope="col">{tt.colStut}</th><th scope="col">{tt.colFrame}</th></tr>
                </thead>
                <tbody>
                  {rows.map((r) => (
                    <tr key={r.letter} className={win?.letter === r.letter ? "won" : undefined}>
                      <th scope="row">
                        <span className="test-letter" style={{ color: SERIES["ABC".indexOf(r.letter)], borderColor: SERIES["ABC".indexOf(r.letter)] }} aria-hidden>{r.letter}</span>
                        <span className="sr-only">{r.letter}</span>
                      </th>
                      <td className={r.s.fps_avg === best.avg ? "best" : undefined}>{f.num(r.s.fps_avg, 1)}</td>
                      <td className={r.s.low1_fps === best.low ? "best" : undefined}>{f.num(r.s.low1_fps, 1)}</td>
                      <td className={r.stutMin === best.stut ? "best" : undefined}>{f.num(r.stutMin, 1)}</td>
                      <td className={r.frameMs === best.frame ? "best" : undefined}>{f.num(r.frameMs, 1)} ms</td>
                    </tr>
                  ))}
                </tbody>
              </table>
              {win && (
                <div className="tst-win">
                  <Trophy size={16} aria-hidden />
                  <span><b>{tpl(tt.winner, { l: `${win.letter} · ${tt[RUNS.find((r) => r.letter === win.letter)!.name]}` })}</b> ({tt[win.by]})</span>
                </div>
              )}
              <p className="help-p">{tt.rule}</p>
              <p className="help-p pane-end">{tt.forever}</p>
            </>
          ) : (
            <p className="help-p top">{tt.compareNeed}</p>
          )}
        </Pane>
      </div>

      <BenchTest sessions={sessions} blocked={blocked} onPlay={() => void play({ kind: "normal" }, false, true)} />
    </div>
  );
}
