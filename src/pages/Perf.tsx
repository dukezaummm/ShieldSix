import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, FileDown, GitCompareArrows, Import, Pencil } from "lucide-react";
import { api, IS_TAURI, type ExportExt, type Session, type SessionSummary } from "../api";
import appIcon from "../assets/app-icon.png";
import { AbCompare, type AbPicks } from "../components/AbCompare";
import { buildsDiffer, buildTip, sessionBuildText } from "../components/BuildBadge";
import { DrawsChart, FpsHistogram } from "../components/charts/BarChart";
import { GroupedBars, OverlayLines } from "../components/charts/CompareChart";
import { C, ChartCard, Pill, SERIES } from "../components/charts/common";
import { TimelineChart, type TimelineMetric } from "../components/charts/TimelineChart";
import { BigNumber, HalfGauge, Meter, MiniBars, StatTile, useStutterBins } from "../components/charts/Tiles";
import { Dropdown, type DropItem } from "../components/Dropdown";
import { MenuButton } from "../components/MenuButton";
import { Modal } from "../components/Modal";
import { Label, PageHead, Pane } from "../components/Panel";
import { Seg } from "../components/Seg";
import { SessionVerdict } from "../components/SessionVerdict";
import { Skeleton } from "../components/Skeleton";
import { tpl, useI18n } from "../i18n";
import { defaultExportPath, EXPORT_CLASS, fileStamp, rememberPdfDir, selftestPath, settle, takeSelftest, withExt } from "../lib/pdfExport";
import { compareSessions, modeChip } from "../lib/sessionCompare";
import { liveSession } from "../lib/stats";
import { forgetSession, useSession, useSessions } from "../lib/useSession";
import { sessionDisplayName } from "../lib/sessionName";
import { hasPlayed, playedSeconds } from "../lib/sessionTime";
import { useLocal } from "../lib/useLocal";
import { useLive, useStore } from "../state/store";

const LIVE = "__live__";
type View = "session" | "ab";
const isView = (v: unknown): v is View => v === "session" || v === "ab";
const isPicks = (v: unknown): v is AbPicks => !!v && typeof v === "object" && "a" in v && "b" in v;
const TARGET_FPS = 30;
// Nome padrao de sessao e a propria data: nesse caso a linha mostra "Sessao" e a data fica so no meta.

export function Perf() {
  const { t, f } = useI18n();
  const { sessions, game, info, run, refreshSessions, toast, lastExitSession } = useStore();
  const { live } = useLive();
  const liveOn = game.running && live.length > 0;
  const [sel, setSel] = useState<string | null>(null);
  const [metric, setMetric] = useState<TimelineMetric>("fps");
  const [renaming, setRenaming] = useState<SessionSummary | null>(null);
  const [importing, setImporting] = useState(false);
  const [view, setView] = useLocal<View>("shieldsix_perf_view", "session", isView);
  const [picks, setPicks] = useLocal<AbPicks>("shieldsix_ab_picks", { a: null, b: null }, isPicks);

  // jogo fechou vendo o ao vivo: espera a lista nova trazer a sessao gravada (nao a anterior)
  // O backend avisa "jogo fechou" (game-state) antes de "sessao gravada" (game-exit, com o id novo); o
  // store limpa lastExitSession a cada Jogar, entao aqui o id ainda e null: espera o id ou a lista nova
  const waitExit = useRef<{ id: string | null; list: SessionSummary[] | null } | null>(null);
  // escolha padrao: ao vivo se o jogo esta rodando, senao a mais nova
  useEffect(() => {
    const w0 = waitExit.current;
    if (w0 && !w0.id && lastExitSession) w0.id = lastExitSession;
    if (liveOn && sel === null) setSel(LIVE);
    else if (!liveOn && sel === LIVE) {
      waitExit.current = { id: lastExitSession, list: sessions };
      setSel(null);
    } else if (sel === null && sessions?.length) {
      const w = waitExit.current;
      if (w) {
        if (w.id && sessions.some((x) => x.id === w.id)) { waitExit.current = null; setSel(w.id); }
        // a lista ja foi relida e nao tem a sessao: cai na mais nova
        else if (sessions !== w.list) { waitExit.current = null; setSel(sessions[0].id); }
        return;
      }
      setSel(sessions[0].id);
    }
  }, [liveOn, sel, sessions, lastExitSession]);

  const { session: loaded, loading, failed } = useSession(sel && sel !== LIVE ? sel : null);
  const liveSess = useMemo(() => (liveOn ? liveSession(live, game.started_at) : null), [liveOn, live, game.started_at]);
  const s: Session | null = sel === LIVE ? liveSess : loaded;
  const animKey = sel === LIVE ? `live-${game.started_at ?? ""}` : sel ?? "none";

  const doImport = async () => {
    setImporting(true);
    const r = await run(api.importSessions);
    setImporting(false);
    if (r) { toast(tpl(t.perf.imported, { n: r.imported }), "ok"); await refreshSessions(); }
  };

  // ---------- Exportar PDF: dialogo salvar, modo de exportacao (body.pdf-export), PrintToPdf, toast com Abrir ----------
  const [exportAt, setExportAt] = useState<Date | null>(null);
  const isLive = sel === LIVE;
  const sessName = s ? (isLive ? t.perf.liveSession : sessionDisplayName(s.summary.label, t.perf)) : "";
  const busyRef = useRef(false);
  /** Dialogo salvar com o nome padrao (<sessao> [(parcial)] AAAA-MM-DD HHhMM.<ext>) na ultima pasta usada. */
  const askPath = useCallback(async (ext: ExportExt): Promise<string | null> => {
    if (!s) return null;
    const stamp = fileStamp(s.summary.started_at);
    const suggested = await defaultExportPath(`${sessName}${isLive ? ` (${t.perf.partial})` : ""}${stamp ? ` ${stamp}` : ""}`, ext);
    const picked = (await run(() => api.pickSave(ext === "md" ? t.perf.exportTitleMd : t.perf.exportTitle, suggested, ext))) ?? null;
    if (!picked) return null;
    const path = withExt(picked, ext);
    rememberPdfDir(path);
    return path;
  }, [s, sessName, isLive, run, t]);
  /** Toast de sucesso com "Abrir", sem caminho do PC (so no app: no mock o PDF e window.print e o .md e um download). */
  const done = useCallback((r: { path: string; bytes: number } | undefined, msg: string) => {
    if (!r) return;
    toast(msg, "ok", r.bytes > 0 && IS_TAURI ? { label: t.perf.exportOpen, run: () => void run(() => api.openFile(r.path)) } : undefined);
  }, [run, toast, t]);
  const doExport = useCallback(async (forced?: string) => {
    if (!s || busyRef.current) return;
    busyRef.current = true;
    try {
      let path = forced ?? null;
      if (!path) {
        path = await askPath("pdf");
        if (!path) return;
      }
      setExportAt(new Date());
      document.body.classList.add(EXPORT_CLASS);
      let r;
      try {
        await settle();
        r = await run(() => api.exportPdf(path));
      } finally {
        document.body.classList.remove(EXPORT_CLASS);
        setExportAt(null);
      }
      done(r, t.perf.exported);
    } finally {
      busyRef.current = false;
    }
  }, [s, askPath, done, run, t]);

  // ---------- Exportar Markdown: dados brutos da sessao (export_md no backend), mesmo dialogo, pasta e toast do PDF ----------
  const doExportMd = useCallback(async () => {
    if (!s || busyRef.current) return;
    busyRef.current = true;
    try {
      const path = await askPath("md");
      if (!path) return;
      // ao vivo: o backend nao guarda a sessao em andamento, vai a da tela (sai como parcial)
      const live = isLive ? { ...s, summary: { ...s.summary, label: sessName } } : null;
      done(await run(() => api.exportMd(s.summary.id, path, live)), t.perf.exportedMd);
    } finally {
      busyRef.current = false;
    }
  }, [s, isLive, sessName, askPath, done, run, t]);

  // gancho de teste (SHIELDSIX_PDF_SELFTEST): exporta uma vez quando a sessao carregou e as animacoes de entrada acabaram
  const ready = !!s && !(loading && !isLive);
  const exportRef = useRef(doExport);
  exportRef.current = doExport;
  useEffect(() => {
    if (!ready) return;
    let dead = false;
    void selftestPath().then(async (p) => {
      if (!p || dead || !takeSelftest()) return;
      await new Promise((r) => window.setTimeout(r, 2500));
      if (!dead) await exportRef.current(p);
    });
    return () => { dead = true; };
  }, [ready]);

  if (sessions && sessions.length === 0 && !liveOn) {
    return (
      <div className="stack">
      <PageHead title={t.perf.title} sub={t.perf.sub} />
      <Pane>
        <div className="empty">
          <div className="empty-h">{t.perf.empty}</div>
          <p className="sub">{t.perf.emptySub}</p>
          <button type="button" className="btn primary" disabled={importing} onClick={() => void doImport()}>
            <Import size={16} aria-hidden />{t.perf.import}
          </button>
        </div>
      </Pane>
      </div>
    );
  }

  const options: DropItem[] = [
    ...(liveOn ? [{ id: LIVE, label: t.perf.liveSession, meta: t.perf.live }] : []),
    ...(sessions ?? []).map((x) => ({
      id: x.id,
      label: sessionDisplayName(x.label, t.perf),
      meta: `${f.datetime(x.started_at)} · ${f.hm(playedSeconds(x))} · ${f.num(x.fps_median, 1)} fps${modeChip(x) ? ` · ${modeChip(x)}` : ""}`,
    })),
  ];
  const selSummary = sessions?.find((x) => x.id === sel) ?? null;

  return (
    <div className="stack">
      {exportAt && s && <ReportHead s={s.summary} name={sessName} live={isLive} at={exportAt} />}
      {exportAt && <div className="pdf-veil" aria-live="polite">{t.perf.exporting}</div>}
      <PageHead
        title={t.perf.title} sub={t.perf.sub}
        actions={(
          <>
            {view === "session" && sel === LIVE && <Pill tone="live">{t.perf.live}</Pill>}
            {view === "session" && <Dropdown items={options} value={sel} onChange={setSel} label={t.perf.session} />}
            {view === "session" && selSummary && (sessions?.length ?? 0) > 1 && (
              <MenuButton
                icon={<GitCompareArrows size={14} aria-hidden />} label={t.ab.mark}
                items={[
                  { id: "a", label: t.ab.markA, meta: t.ab.markMetaA },
                  { id: "b", label: t.ab.markB, meta: t.ab.markMetaB },
                ]}
                onPick={(id) => {
                  const other = (k: "a" | "b") => (picks[k] && picks[k] !== selSummary.id ? picks[k] : sessions?.find((x) => x.id !== selSummary.id)?.id ?? null);
                  setPicks(id === "a" ? { a: selSummary.id, b: other("b") } : { a: other("a"), b: selSummary.id });
                  setView("ab");
                }}
              />
            )}
            {view === "session" && selSummary && (
              <button type="button" className="btn sub icon" aria-label={t.perf.rename} title={t.perf.rename} onClick={() => setRenaming(selSummary)}>
                <Pencil size={14} aria-hidden />
              </button>
            )}
            <button type="button" className="btn sub" disabled={importing} onClick={() => void doImport()}>
              <Import size={14} aria-hidden />{t.perf.import}
            </button>
            {view === "session" && <MenuButton
              icon={<FileDown size={14} aria-hidden />} label={exportAt ? t.perf.exporting : t.perf.export} disabled={!ready || !!exportAt}
              items={[
                { id: "md", label: t.perf.exportMdItem, meta: t.perf.exportMdMeta },
                { id: "pdf", label: t.perf.exportPdfItem, meta: t.perf.exportPdfMeta },
              ]}
              onPick={(id) => void (id === "md" ? doExportMd() : doExport())}
            />}
          </>
        )}
      />
      <div className="perf-views">
        <Seg<View> variant="pills" label={t.ab.views} value={view} onChange={setView}
          options={[{ value: "session", label: t.ab.tabSession }, { value: "ab", label: <><GitCompareArrows size={14} aria-hidden />{t.ab.tabCompare}</> }]} />
      </div>
      {view === "ab" ? (
        sessions ? <AbCompare sessions={sessions} picks={picks} setPicks={setPicks} /> : <BentoSkeleton />
      ) : (
        <>
          <div className="perf-main">
            {failed && !loading && sel !== LIVE ? <Pane><div className="empty"><span className="empty-h">{t.perf.loadFail}</span></div></Pane>
              : !s || (loading && sel !== LIVE) ? <BentoSkeleton /> : <Bento s={s} animKey={animKey} metric={metric} setMetric={setMetric} live={sel === LIVE} vramGb={info?.vram_gb ?? null} />}
          </div>

          {sessions && sessions.length > 0 && <ComparePanel sessions={sessions} initial={sel && sel !== LIVE ? sel : sessions[0].id} />}
        </>
      )}

      {renaming && <RenameModal s={renaming} onClose={() => setRenaming(null)} onDone={async () => { forgetSession(renaming.id); setRenaming(null); await refreshSessions(); }} />}
    </div>
  );
}

function Bento({ s, animKey, metric, setMetric, live, vramGb }: {
  s: Session; animKey: string; metric: TimelineMetric; setMetric: (m: TimelineMetric) => void; live: boolean; vramGb: number | null;
}) {
  const { t, f } = useI18n();
  const sm = s.summary;
  const perMin = useStutterBins(s.stutter_times, sm.duration_s);
  const msAvg = sm.fps_avg > 0 ? 1000 / sm.fps_avg : null;
  const gen = sm.out_fps_avg && sm.fps_avg ? Math.round(sm.out_fps_avg / sm.fps_avg) : null;
  const vramTotal = vramGb ? vramGb * 1024 : null;
  const played = playedSeconds(sm);
  return (
    <div className="bento-wrap">
      <div className="bento">
        {/* tempo jogado de verdade em destaque; sessoes antigas caem no tempo medido */}
        <ChartCard title={t.perf.played} className="span4 played-card" pills={<Pill>{hasPlayed(sm) ? t.perf.playedHint : t.perf.playedOld}</Pill>}>
          <div className="bignum played-num">{f.hm(played)}</div>
        </ChartCard>

        <ChartCard title={t.perf.fpsAvg} className="span2" pills={(
          <>
            <Pill>{t.perf.median} {f.num(sm.fps_median, 1)}</Pill>
            {sm.out_fps_avg !== null && <Pill tone="cyan">{t.perf.onScreen} {f.num(sm.out_fps_avg, 1)}{gen ? ` · ${tpl(t.perf.gen, { x: gen })}` : ""}</Pill>}
          </>
        )}>
          <BigNumber value={sm.fps_avg} animKey={animKey} unit={t.units.fps} size={40} />
          <MiniBars values={s.samples.map((x) => x.fps)} animKey={animKey} label={t.perf.fpsAvg} height={64} />
        </ChartCard>

        <StatTile title={t.perf.low1} value={sm.low1_fps} approx hint={t.perf.low1Hint} animKey={animKey} unit={t.units.fps} />
        <StatTile title={t.perf.low01} value={sm.low01_fps} digits={2} approx hint={t.perf.low01Hint} animKey={animKey} unit={t.units.fps} />

        <ChartCard title={metric === "fps" ? t.perf.timeline : t.perf.timelineFt} className="span2 rows2" pills={(
          <>
            {live && <Pill tone="live">{t.perf.live}</Pill>}
            <Seg<TimelineMetric> label={t.perf.timeline} value={metric} onChange={setMetric}
              options={[{ value: "fps", label: t.perf.metricFps }, { value: "ms", label: t.perf.metricMs }]} />
          </>
        )}>
          <TimelineChart
            samples={s.samples} metric={metric} stutterTimes={s.stutter_times} animKey={`${animKey}-${metric}`} live={live}
            average={metric === "fps" ? sm.fps_avg : msAvg} target={metric === "fps" ? TARGET_FPS : 1000 / TARGET_FPS}
          />
        </ChartCard>

        <ChartCard title={t.perf.stutters} pills={<Pill tone={sm.stutters ? "bad" : "muted"}>{t.perf.stuttersHint}</Pill>}>
          <BigNumber value={sm.stutters} digits={0} animKey={animKey} size={34} />
          <div className="chint">
            {f.num(sm.stutters / Math.max(1 / 60, sm.duration_s / 60), 2)} {t.perf.perMin} · {t.perf.longest} {f.num(sm.longest_ms, 0)} {t.units.ms}
          </div>
          <MiniBars values={perMin} color={C.bad} animKey={animKey} label={t.perf.stutters} height={40} />
        </ChartCard>

        <ChartCard title={t.perf.latency}>
          {sm.sleep_ms_median !== null ? (
            <>
              <HalfGauge value={sm.sleep_ms_median} max={33.3} animKey={animKey} label={t.perf.latency} display={`${f.num(sm.sleep_ms_median, 1)} ${t.units.ms}`} />
              <div className="chint center">{t.perf.latencyHint}</div>
            </>
          ) : <div className="chint">{t.perf.noLatency}</div>}
        </ChartCard>

        <ChartCard title={t.perf.vram}>
          {sm.vram_max_mb !== null ? (
            <>
              <BigNumber value={sm.vram_max_mb / 1024} digits={2} unit={t.units.gb} animKey={animKey} size={34} />
              {vramTotal && <Meter frac={sm.vram_max_mb / vramTotal} label={t.perf.vram} color={sm.vram_max_mb / vramTotal > 0.92 ? C.warn : C.cyan} />}
              {vramTotal && <div className="chint">{tpl(t.perf.vramOf, { total: f.mb(vramTotal) })}</div>}
            </>
          ) : <div className="bignum dim">-</div>}
        </ChartCard>

        <ChartCard title={t.perf.session}>
          <dl className="facts">
            <div><dt>{t.perf.measured}</dt><dd>{f.dur(sm.duration_s)}</dd></div>
            {sm.tech.upscaler && <div><dt>{t.perf.tech}</dt><dd>{sm.tech.upscaler}{sm.tech.frame_generator ? ` + ${sm.tech.frame_generator}` : ""}{modeChip(sm) && <> <span title={t.cmp.q.modeChanged}><Pill>{modeChip(sm)}</Pill></span></>}</dd></div>}
            {sm.tech.recording_threads !== null && <div><dt>{t.perf.threads}</dt><dd>{sm.tech.recording_threads}</dd></div>}
            {sm.xess_sr && <div><dt>{t.perf.xess}</dt><dd>{f.num(sm.xess_sr.executed)} · {sm.xess_sr.failed} {t.perf.xessFailed}</dd></div>}
            {sm.dstorage && <div><dt>{t.perf.dstorage}</dt><dd>{sm.dstorage === "read" ? t.perf.ds_read : t.perf.ds_emptied}</dd></div>}
            {sm.build && <div><dt>{t.perf.build}</dt><dd className="mono">{sm.build}</dd></div>}
            <div><dt>Build</dt><dd className={sm.exe_build ? (sm.exe_build.kind === "unknown" ? "warn" : undefined) : "dim"} title={sm.exe_build ? buildTip(sm.exe_build, t.build) : undefined}>{sessionBuildText(sm.exe_build, t.build)}</dd></div>
          </dl>
          {sm.notes.length > 0 && <ul className="list small">{sm.notes.map((n) => <li key={n}>{n}</li>)}</ul>}
        </ChartCard>

        <ChartCard title={t.perf.draws} className="span2 tall" pills={<Pill>{t.perf.drawsSub}</Pill>}>
          <DrawsChart samples={s.samples} animKey={animKey} />
        </ChartCard>
        <ChartCard title={t.perf.hist} className="span2 tall">
          <FpsHistogram samples={s.samples} animKey={animKey} />
        </ChartCard>
      </div>
    </div>
  );
}

function BentoSkeleton() {
  return (
    <div className="bento-wrap" aria-busy="true">
      <div className="bento">
        <div className="ccard span4"><Skeleton h={13} w={90} /><Skeleton h={40} w={160} /></div>
        <div className="ccard span2"><Skeleton h={13} w={90} /><Skeleton h={40} w={140} /><Skeleton h={60} /></div>
        <div className="ccard"><Skeleton h={13} w={70} /><Skeleton h={34} w={90} /></div>
        <div className="ccard"><Skeleton h={13} w={70} /><Skeleton h={34} w={90} /></div>
        <div className="ccard span2 rows2"><Skeleton h={13} w={140} /><Skeleton h={260} /></div>
        <div className="ccard"><Skeleton h={13} w={70} /><Skeleton h={50} /></div>
        <div className="ccard"><Skeleton h={13} w={70} /><Skeleton h={50} /></div>
        <div className="ccard"><Skeleton h={13} w={70} /><Skeleton h={50} /></div>
        <div className="ccard"><Skeleton h={13} w={70} /><Skeleton h={50} /></div>
      </div>
    </div>
  );
}

/** Cabecalho do relatorio: so existe no modo de exportacao (PDF). */
function ReportHead({ s, name, live, at }: { s: SessionSummary; name: string; live: boolean; at: Date }) {
  const { t, f } = useI18n();
  const tech = s.tech.upscaler ? `${s.tech.upscaler}${s.tech.frame_generator ? ` + ${s.tech.frame_generator}` : ""}` : null;
  return (
    <header className="pdf-head">
      <div className="pdf-brand">
        <img className="pdf-logo" src={appIcon} alt="" />
        <div>
          <b>{t.app.name}</b>
          <span>{t.perf.report}</span>
        </div>
      </div>
      <div className="pdf-title">
        <h2>{name}{live && <Pill tone="live">{t.perf.partial}</Pill>}</h2>
        <div className="sub">{f.datetime(s.started_at)}{live ? ` · ${t.perf.partialNote}` : ""}</div>
      </div>
      <dl className="pdf-facts">
        <div><dt>{t.perf.played}</dt><dd>{f.hm(playedSeconds(s))}</dd></div>
        <div><dt>{t.perf.measured}</dt><dd>{f.dur(s.duration_s)}</dd></div>
        {tech && <div><dt>{t.perf.tech}</dt><dd>{tech}</dd></div>}
        {s.build && <div><dt>{t.perf.build}</dt><dd className="mono">{s.build}</dd></div>}
        <div><dt>Build</dt><dd>{sessionBuildText(s.exe_build, t.build)}</dd></div>
        <div><dt>{t.perf.generatedAt}</dt><dd>{f.datetime(at.toISOString())}</dd></div>
      </dl>
    </header>
  );
}

export function ComparePanel({ sessions, initial, title, presetIds }: {
  sessions: SessionSummary[]; initial: string; title?: string; presetIds?: string[];
}) {
  const { t, f } = useI18n();
  const { toast } = useStore();
  const [picked, setPicked] = useState<string[]>(() => presetIds ?? [initial, ...sessions.filter((x) => x.id !== initial).slice(0, 1).map((x) => x.id)]);
  const presetKey = presetIds?.join("|") ?? "";
  useEffect(() => { if (presetKey) setPicked(presetKey.split("|")); }, [presetKey]);
  const loaded = useSessions(picked);
  const ordered = picked.map((id) => loaded.find((x) => x.summary.id === id)).filter((x): x is Session => !!x);
  const toggle = (id: string) => {
    setPicked((p) => {
      if (p.includes(id)) return p.filter((x) => x !== id);
      if (p.length >= 3) { toast(t.perf.pickMax); return p; }
      return [...p, id];
    });
  };
  const animKey = picked.join("|");
  // A, B e C com larp.exe diferentes: o numero mede a build tambem, nao so o perfil
  const differ = buildsDiffer(picked.map((id) => sessions.find((x) => x.id === id)?.exe_build));
  const ready = ordered.length > 0 && ordered.length === picked.length;
  const verdict = useMemo(() => (ready ? compareSessions(ordered, { buildsDiffer: differ }) : null), [ready, animKey, loaded, differ]);
  const [charts, setCharts] = useState(false);
  return (
    <section className={`cmp-panel${ordered.length === 0 ? " cmp-empty" : ""}`}>
      <Label hint={t.perf.compareSub}>{title ?? t.perf.compare}</Label>
      <div className="cmp-layout">
        <div className="ccard pick-list">
          <ul>
            {sessions.map((x) => {
              const i = picked.indexOf(x.id);
              return (
                <li key={x.id}>
                  <label className={`pick${i >= 0 ? " on" : ""}`}>
                    <input type="checkbox" checked={i >= 0} onChange={() => toggle(x.id)} />
                    <span className="sw-dot" style={{ background: i >= 0 ? SERIES[i] : "transparent", borderColor: i >= 0 ? SERIES[i] : undefined }} aria-hidden />
                    <span className="pick-t">
                      <b>{i >= 0 ? `${String.fromCharCode(65 + i)} · ` : ""}{sessionDisplayName(x.label, t.perf)}</b>
                      <small>{f.datetime(x.started_at)} · {f.hm(playedSeconds(x))} · {f.num(x.fps_avg, 1)} {t.units.fps}{modeChip(x) && <> · <span title={t.cmp.q.modeChanged}>{modeChip(x)}</span></>}</small>
                      <small className={`pick-build${x.exe_build ? "" : " dim"}`}>{sessionBuildText(x.exe_build, t.build)}</small>
                    </span>
                  </label>
                </li>
              );
            })}
          </ul>
        </div>
        {verdict && ordered.length > 1 ? <SessionVerdict sessions={ordered} verdict={verdict} />
          : picked.length < 2 ? <div className="ccard"><p className="sub">{t.cmp.needTwo}</p></div>
          : <div className="ccard" aria-busy="true"><Skeleton h={90} /><Skeleton h={200} /></div>}
      </div>
      {ordered.length > 0 && (
        <button type="button" className="btn sub cmp-charts-tog" aria-expanded={charts} onClick={() => setCharts((v) => !v)}>
          <ChevronDown size={14} aria-hidden style={{ transform: charts ? "rotate(180deg)" : undefined, transition: "transform .15s" }} />
          {charts ? t.cmp.hideCharts : t.cmp.showCharts}
        </button>
      )}
      {charts && ordered.length > 0 && (
        <div className="bento-wrap cmp-charts">
          <div className="bento">
            <ChartCard title={t.perf.compare} className="span4 tall">
              <GroupedBars sessions={ordered} animKey={animKey} />
            </ChartCard>
            <ChartCard title={t.perf.lines} className="span4 tall">
              <OverlayLines sessions={ordered} animKey={animKey} />
            </ChartCard>
          </div>
        </div>
      )}
    </section>
  );
}

function RenameModal({ s, onClose, onDone }: { s: SessionSummary; onClose: () => void; onDone: () => Promise<void> }) {
  const { t } = useI18n();
  const { run } = useStore();
  const [label, setLabel] = useState(s.label);
  const [busy, setBusy] = useState(false);
  const save = async () => {
    const v = label.trim();
    if (!v) return;
    setBusy(true);
    const r = await run(() => api.renameSession(s.id, v));
    setBusy(false);
    if (r) await onDone();
  };
  return (
    <Modal title={t.perf.renameTitle} onClose={onClose} onConfirm={() => void save()} confirmLabel={t.perf.rename} busy={busy}>
      <label className="field">
        <span>{t.perf.renameLabel}</span>
        <input value={label} onChange={(e) => setLabel(e.target.value)} maxLength={80} />
      </label>
    </Modal>
  );
}
