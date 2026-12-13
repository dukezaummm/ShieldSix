// Assistente de primeira execucao: idioma, Meu Setup (placa, processador, RAM e tecnologias), pasta do
// pasta do jogo, arquivos de terceiros, heap (NVIDIA), seus saves, perfil, controle e resumo. A build do
// ShieldSix ja vem na pasta onde ele foi instalado: o launcher so a poe no lugar sozinho (uma linha de progresso).
// Regra do dono: nenhum caminho do computador aparece na tela; so estado amigavel, cards e selos do app.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Check, Download, FolderOpen, Gamepad2, Gauge, RotateCcw, Undo2, X } from "lucide-react";
import { api, quietApi, type ActionResult, type DistStatus, type GameCheck, type GameDetect, type HeapRead, type ImportDone, type MySetup, type PadDetect, type PkgItem, type Profile, type SavesCandidate, type SetupTech } from "../api";
import { humanizeKit } from "../lib/kitText";
import { failWhy } from "../lib/result";
import { tpl, useI18n } from "../i18n";
import { profileRec } from "../lib/recommend";
import { recText } from "../lib/recText";
import { RecBadge } from "./RecBadge";
import { nativeGate, profileNum, profileShortName, byProfileNumber } from "../lib/tech";
import { NativeConfirm, nativeGateText, useNativeOffer } from "./NativeOffer";
import { blockText } from "../lib/block";
import { useStore } from "../state/store";
import type { BadgeKind } from "./Badge";
import { pkgMissing, usePkgBadge, usePkgDownload, usePkgs } from "./PkgPane";
import { Help, ListRow } from "./ListRow";
import "../styles/onboarding.css";

type StepId = "lang" | "setup" | "game" | "runtimes" | "heap" | "saves" | "pad" | "profile" | "done";
// o controle vem depois do perfil: com o kit ja instalado, o suporte PlayStation entra com registro
const ALL_STEPS: StepId[] = ["lang", "setup", "game", "runtimes", "heap", "saves", "profile", "pad", "done"];
type Ring = "ok" | "seek" | "warn" | "fail";
type ChipState = "ok" | "off" | "pending";

/** Idioma do Windows (o WebView2 segue o idioma de exibicao do sistema). */
export function windowsLang(): "pt" | "en" {
  const l = typeof navigator !== "undefined" ? (navigator.languages?.[0] ?? navigator.language ?? "") : "";
  return /^pt/i.test(l) ? "pt" : "en";
}

/** Nomes de produto das tecnologias (nao traduzem). */
const TECH_NAME: Record<SetupTech["id"], string> = { xess_sr: "XeSS-SR", xess_fg: "XeSS-FG", xell: "XeLL", dlss_sr: "DLSS SR", dlss_fg: "DLSS FG" };

function StatusRing({ kind }: { kind: Ring }) {
  return (
    <div className={`onb-ring is-${kind}`} aria-hidden>
      {kind === "seek" ? (
        <svg viewBox="0 0 80 80" className="onb-target">
          <circle cx="40" cy="40" r="37" className="t-outer" />
          <circle cx="40" cy="40" r="21" className="t-mid" />
          <circle cx="40" cy="40" r="6" className="t-dot" />
          <circle cx="40" cy="40" r="37" className="t-arc" />
        </svg>
      ) : kind === "ok" ? <Check size={34} strokeWidth={2.4} /> : kind === "fail" ? <X size={32} strokeWidth={2.4} /> : <span className="onb-bang">!</span>}
    </div>
  );
}

function RowCard({ title, desc, action, onAction, busy, help, primary }: {
  title: string; desc?: string; action: string; onAction: () => void; busy?: boolean; help?: string; primary?: boolean;
}) {
  return (
    <div className="onb-card">
      <div className="onb-card-t">
        <b>{title}{help && <Help text={help} />}</b>
        {desc && <span className="onb-card-d">{desc}</span>}
      </div>
      <button type="button" className={`onb-card-btn${primary ? " is-primary" : ""}`} onClick={onAction} disabled={busy}>{action}</button>
    </div>
  );
}

function Chip({ state, label, tag, help }: { state: ChipState; label: string; tag?: string; help?: string }) {
  return (
    <div className={`onb-chip is-${state}`}>
      <i aria-hidden />
      <span className="onb-chip-l">{label}</span>
      {tag && <em>{tag}</em>}
      {help && <Help text={help} />}
    </div>
  );
}

/** Estado de um arquivo de terceiros na tela: o do disco, ou o do download em andamento nesta tela. */

export function Onboarding() {
  const { t, lang } = useI18n();
  // texto do backend em texto de gente: sem caminho do usuario, sem nome de script, no idioma da tela
  // (o que ficaria no outro idioma vira o aviso neutro `fb`)
  const say = (s: string | null | undefined, fb: string) => (s ? humanizeKit(s, t.tech.caps as Record<string, string>, t.kitText, fb).trim() : "") || fb;
  const o = t.onboard;
  const store = useStore();
  const { info, kit, profiles, profilesUnread, retryProfiles, setLang, run, track, refreshInfo, refreshKit, refreshProfiles, finishOnboarding, kitBusy } = store;
  const [step, setStep] = useState(0);
  const [busy, setBusy] = useState(false);
  // heap so na NVIDIA
  const nvidiaCard = info?.gpu_vendor === "nvidia";
  const STEPS = useMemo(() => ALL_STEPS.filter((s) => s !== "heap" || nvidiaCard), [nvidiaCard]);
  const id = STEPS[Math.min(step, STEPS.length - 1)];
  const advance = useCallback(() => setStep((s) => Math.min(s + 1, STEPS.length - 1)), [STEPS.length]);

  // ---------- 1. idioma: o do Windows na primeira vez (se o usuario ainda nao escolheu) ----------
  const detected = useMemo(windowsLang, []);
  const langTouched = useRef(false);
  useEffect(() => {
    if (!store.prefs?.onboarded && !localStorage.getItem("shieldsix.onboarded") && detected !== lang && !langTouched.current) {
      langTouched.current = true;
      setLang(detected);
    }
    // so na abertura
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const switchLang = () => { langTouched.current = true; setLang(lang === "pt" ? "en" : "pt"); };

  // ---------- 2. Meu Setup: placa, processador, RAM e o veredito de cada tecnologia (definitivo, do hardware) ----------
  const [setup, setSetup] = useState<MySetup | null>(null);
  useEffect(() => { void run(api.mySetup).then((s) => setSetup(s ?? null)); }, [run]);

  // ---------- 3. a build do ShieldSix: ja na pasta da instalacao, posta no lugar sozinha ----------
  const [dist, setDist] = useState<DistStatus | null>(null);
  const [retrying, setRetrying] = useState(false);
  const loadDist = useCallback(async () => {
    const d = await run(api.distStatus);
    setDist(d ?? null);
    return d ?? null;
  }, [run]);
  // enquanto a build entra no lugar, rele o progresso; pronta, rele o resto (pasta, kit, perfis)
  const wasReady = useRef<boolean | null>(null);
  useEffect(() => {
    void loadDist();
  }, [loadDist]);
  useEffect(() => {
    if (!dist) return;
    if (dist.ready && wasReady.current === false) {
      void Promise.all([refreshInfo(), refreshKit(true), refreshProfiles(true)]);
      setGame(null);
      void pkgs.load();
    }
    wasReady.current = dist.ready;
    if (dist.ready && info?.larp_found) return;
    if (dist.sync_error && !dist.syncing) return;
    const iv = window.setTimeout(() => {
      void loadDist();
      if (dist.ready && !info?.larp_found) void refreshInfo();
    }, 700);
    return () => window.clearTimeout(iv);
    // pkgs e estavel o bastante: so o estado da build manda aqui
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dist, info?.larp_found, loadDist, refreshInfo, refreshKit, refreshProfiles]);
  const retryDist = async () => {
    setRetrying(true);
    const d = await track(api.distRetry);
    setRetrying(false);
    if (d) setDist(d); else void loadDist();
  };
  const buildReady = !!dist?.ready && !!info?.larp_found;

  // ---------- 4. arquivos de terceiros: um de cada vez, com a barra de cada um ----------
  const pkgs = usePkgs();
  const pkgDl = usePkgDownload(pkgs);
  const { rt, busy: rtBusy, downloadMissing } = pkgDl;
  const pkgBadge = usePkgBadge();

  // ---------- 5. heap NVIDIA: lido da build ao entrar (so consulta), aplicar com UAC ----------
  const [heap, setHeap] = useState<HeapRead | null>(null);
  const [heapLoading, setHeapLoading] = useState(false);
  const [heapMsg, setHeapMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const readHeap = useCallback(async () => {
    setHeapLoading(true);
    const h = await run(api.heapRead);
    setHeap(h ?? null);
    setHeapLoading(false);
  }, [run]);
  const applyHeap = async () => {
    if (!heap) return;
    setBusy(true);
    setHeapMsg(null);
    const r = await track(() => api.setHeap(heap.rec));
    setBusy(false);
    if (r && r.outcome !== "fail") {
      setHeapMsg({ ok: true, text: tpl(o.heapApplied, { mb: heap.rec }) });
      await Promise.all([readHeap(), refreshKit()]);
    } else setHeapMsg({ ok: false, text: o.heapApplyFail });
  };

  // ---------- 6. seus saves: deteccao, importar (copia, com backup antes) e desfazer ----------
  const [cands, setCands] = useState<SavesCandidate[] | null>(null);
  const [imported, setImported] = useState<{ path: string; r: ImportDone } | null>(null);
  const [savesNote, setSavesNote] = useState<{ ok: boolean; text: string } | null>(null);
  const [cacheMsg, setCacheMsg] = useState<Record<string, string>>({});
  const [fresh, setFresh] = useState(false);
  const loadCands = useCallback(async () => setCands((await run(api.savesImportCandidates)) ?? []), [run]);
  const importSaves = async (path: string) => {
    setBusy(true);
    setSavesNote(null);
    const r = await track(() => api.savesImportApply(path));
    setBusy(false);
    if (r) { setImported({ path, r }); setFresh(false); setSavesNote({ ok: true, text: tpl(o.savesDone, { n: r.copied }) }); }
  };
  const undoImport = async () => {
    setBusy(true);
    const r = await track(() => api.savesImportUndo());
    setBusy(false);
    if (r) { setImported(null); setSavesNote({ ok: true, text: o.savesUndone }); }
  };
  const copyCache = async (path: string) => {
    setBusy(true);
    const r = await track(() => api.distImportCache(path));
    setBusy(false);
    if (r) setCacheMsg((m) => ({ ...m, [path]: r.skipped ? o.cacheSkipped : tpl(o.cacheDone, { mb: r.copied_mb }) }));
  };
  const pickSaves = async () => {
    const dir = await run(() => api.pickFolder(o.savesPickTitle));
    if (!dir) return;
    // o plano so le: confere se a pasta tem o que importar antes de oferecer
    const plan = await api.savesImportPlan(dir).catch(() => null);
    if (!plan || plan.items.length === 0) { setSavesNote({ ok: false, text: o.savesPickBad }); return; }
    setSavesNote(null);
    setCands((c) => [...(c ?? []).filter((x) => x.path !== dir), { path: dir, short: plan.source_short, kind: "other", titles: plan.titles.length, has_cache: false }]);
  };
  const startFresh = () => { setFresh(true); setSavesNote(null); advance(); };

  // ---------- controle: deteccao (HID, so leitura) e, para PlayStation, o SDL3 do kit ----------
  const [pads, setPads] = useState<PadDetect | null>(null);
  const [padLoading, setPadLoading] = useState(false);
  const [padMsg, setPadMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [padIcons, setPadIcons] = useState(false);
  const detectPads = useCallback(async () => {
    setPadLoading(true);
    setPadMsg(null);
    // a animacao de busca fica pelo menos um instante: o resultado nao pisca
    const [d] = await Promise.all([run(api.padDetect), new Promise((r) => window.setTimeout(r, 700))]);
    setPads((d as PadDetect | undefined) ?? null);
    setPadLoading(false);
  }, [run]);
  const setSdl = async (on: boolean) => {
    setBusy(true);
    setPadMsg(null);
    const r = await track(() => api.padsdlSet(on));
    setBusy(false);
    if (r && r.outcome !== "fail") setPadMsg({ ok: true, text: on ? o.padInstalled : o.padRemoved });
    else setPadMsg({ ok: false, text: tpl(o.padFail, { why: r ? failWhy(r, t) : t.kitText.fallback }) });
    const d = await run(api.padDetect);
    if (d) setPads(d);
  };
  const usePsIcons = async () => {
    setBusy(true);
    const r = await run(() => api.optionsSet("menu:prompts", "playstation"));
    setBusy(false);
    if (r) { setPadIcons(true); setPadMsg({ ok: true, text: o.padIconsOn }); }
  };

  // ---------- pasta do jogo ----------
  const [game, setGame] = useState<GameDetect | null>(null);
  const [gameSearching, setGameSearching] = useState(false);
  const [picked, setPicked] = useState<GameCheck | null>(null);
  const [gameBad, setGameBad] = useState(false);
  const findGame = useCallback(async () => {
    setGameSearching(true);
    setPicked(null);
    setGameBad(false);
    const r = await run(api.detectGame);
    setGame(r ?? null);
    setGameSearching(false);
  }, [run]);
  const pickGame = async () => {
    const dir = await run(() => api.pickFolder(o.gamePickTitle));
    if (!dir) return;
    const c = await run(() => api.checkGameDir(dir));
    setGameBad(!c);
    if (c) setPicked(c);
  };
  const gameChoice: GameCheck | null = picked ?? game?.candidates[0] ?? null;

  // ---------- perfil ----------
  const active = profiles?.find((p) => p.active) ?? profiles?.find((p) => p.id === kit?.profile) ?? null;
  const offer = useNativeOffer();
  // o mesmo selo e o mesmo calculo de Tecnologias e da linha XeSS (lib/recommend), com o porque no title
  const recInfo = useMemo(() => profileRec(profiles, kit, info, offer, recText(lang)), [profiles, kit, info, offer, lang]);
  const recommended: Profile | null = recInfo.p;
  const recWhy = recInfo.why;
  const [choice, setChoice] = useState<string | null>(null);
  const [applied, setApplied] = useState<{ id: string; r: ActionResult } | null>(null);
  const [applyFail, setApplyFail] = useState(false);
  const [nativeAsk, setNativeAsk] = useState<Profile | null>(null);
  const sel = choice ?? recommended?.id ?? active?.id ?? null;
  /** O escolhido e diferente do em uso: Proximo vira "Aplicar e continuar". */
  const willApply = !!sel && sel !== active?.id && applied?.id !== sel;
  const shownProfiles = useMemo(() => {
    const all = byProfileNumber(profiles ?? []);
    const rec = recommended ? all.filter((p) => p.id === recommended.id) : [];
    const rest = all.filter((p) => p.id !== recommended?.id);
    const can = (p: Profile) => p.available || nativeGate(p, kit, offer) === "offer";
    return [...rec, ...rest.filter(can), ...rest.filter((p) => !can(p))];
  }, [profiles, recommended, kit, offer]);
  // os perfis vem do kit que esta na build: lidos de novo ao entrar no passo, antes de dizer que faltam.
  // O status do kit nao respondeu (ainda registrando, demorou, falhou): o store deixa `profiles` nulo, rele
  // sozinho e guarda o motivo em `profilesUnread` (nunca "Indisponivel" em todos). Carregando ate desistir.
  const [profTries, setProfTries] = useState(0);
  const profUnread = !!profilesUnread;
  const profLoading = id === "profile" && (!profiles || profiles.length === 0 || !kit) && !profilesUnread?.stuck && profTries < 6;
  useEffect(() => {
    if (!profLoading) return;
    const tm = window.setTimeout(() => {
      void (async () => {
        // tentativas automaticas: leituras quietas (o passo ja mostra "Lendo os perfis...", sem toast a cada uma)
        const i = await quietApi.appInfo().catch(() => null);
        void refreshInfo();
        if (i?.kit_found) await Promise.all([refreshKit(true), refreshProfiles(true)]);
        setProfTries((n) => n + 1);
      })();
    }, profTries === 0 ? 0 : 2000);
    return () => window.clearTimeout(tm);
  }, [profLoading, profTries, refreshInfo, refreshKit, refreshProfiles]);
  /** Por que o kit nao respondeu (o motivo que o launcher guardou nos perfis lidos dos arquivos). */
  const unreadWhy = profilesUnread?.why ?? "";

  // busca ao entrar no passo
  useEffect(() => {
    if (id === "game" && !game && !gameSearching && info?.larp_found) void findGame();
    if (id === "saves" && !cands) void loadCands();
    if (id === "heap" && !heap && !heapLoading) void readHeap();
    if (id === "pad" && !pads && !padLoading) void detectPads();
  }, [id, game, gameSearching, info?.larp_found, findGame, cands, loadCands, heap, heapLoading, readHeap, pads, padLoading, detectPads]);

  // ---------- primeira abertura: sem data\<id>\settings.ini o perfil nao tem o que ajustar ----------
  const gameRun = store.game;
  const firstRun = id === "profile" && !!kit?.needs_first_run;
  useEffect(() => {
    if (!firstRun || gameRun.running) return;
    const iv = window.setInterval(() => void refreshKit(), 5000);
    return () => window.clearInterval(iv);
  }, [firstRun, gameRun.running, refreshKit]);
  const wasFirstRun = useRef(false);
  useEffect(() => {
    if (firstRun) { wasFirstRun.current = true; return; }
    if (wasFirstRun.current && id === "profile") {
      wasFirstRun.current = false;
      void refreshProfiles().then(() => nextRef.current());
    }
  }, [firstRun, id, refreshProfiles]);

  // ---------- validade e Proximo ----------
  const valid = (() => {
    switch (id) {
      // processador sem x86-64-v3: a build nao abre aqui, nao ha como seguir
      case "setup": return !!setup && setup.cpu_ok;
      case "game": return !!gameChoice?.valid && !gameSearching;
      case "runtimes": return !rtBusy;
      case "heap": return !busy;
      case "profile": return !kitBusy && !firstRun && !profLoading;
      default: return true;
    }
  })();

  // travado (algo baixando ou aplicando): nem Enter, nem Voltar, nem Configurar depois (ver `locked` abaixo)
  const lockedRef = useRef(false);
  const next = async () => {
    if (!valid || busy || lockedRef.current) return;
    if (id === "game" && gameChoice && gameChoice.dir !== game?.status.saved) {
      setBusy(true);
      const r = await run(() => api.setGameDir(gameChoice.dir));
      setBusy(false);
      if (!r) return;
      setGame((g) => (g ? { ...g, status: r.status, candidates: [gameChoice] } : g));
      setPicked(null);
    }
    if (id === "profile" && sel && willApply) {
      const sp = profiles?.find((p) => p.id === sel);
      if (sp && !sp.available) {
        if (nativeGate(sp, kit, offer) === "offer") setNativeAsk(sp);
        return;
      }
      setBusy(true);
      setApplyFail(false);
      const r = await track(() => api.applyProfile(sel));
      await Promise.all([refreshKit(), refreshProfiles()]);
      setBusy(false);
      if (!r || r.outcome === "fail") { setApplyFail(true); if (r) setApplied({ id: sel, r }); return; }
      setApplied({ id: sel, r });
    }
    if (id === "done") { void finishOnboarding(); return; }
    advance();
  };
  const back = () => { if (!lockedRef.current) setStep((s) => Math.max(0, s - 1)); };

  // Enter avanca; Esc nao fecha (o assistente so sai por Comecar ou Configurar depois)
  const nextRef = useRef(next);
  nextRef.current = next;
  useEffect(() => {
    const k = (e: KeyboardEvent) => {
      if (e.key === "Enter" && !(e.target instanceof HTMLButtonElement)) { e.preventDefault(); void nextRef.current(); }
    };
    window.addEventListener("keydown", k);
    return () => window.removeEventListener("keydown", k);
  }, []);

  // ---------- conteudo de cada passo ----------
  let ring: Ring = "ok";
  let title = "";
  let sub: ReactNode = "";
  let body: ReactNode = null;
  const noGame = store.game.running;

  if (id === "lang") {
    title = o.langName;
    sub = lang === detected ? o.langHello : o.langChosen;
    body = <RowCard title={o.langNot} help={o.hLang} action={o.langSwitch} onAction={switchLang} />;
  } else if (id === "setup") {
    ring = !setup ? "seek" : setup.cpu_ok ? "ok" : "fail";
    title = o.setupTitle;
    sub = setup ? <span className="onb-hl">{setup.gpu}</span> : o.setupLoading;
    if (setup) {
      const vram = setup.vram_mb ? Math.round(setup.vram_mb / 1024) : null;
      const gpuSub = vram == null ? o.gpuNoVram : setup.driver ? tpl(o.gpuLineDriver, { vram, driver: setup.driver }) : tpl(o.gpuLine, { vram });
      const techBadge = (x: SetupTech): { text: string; kind: BadgeKind } =>
        x.status === "ok" ? { text: o.techSt.ok, kind: "ok" }
        : x.status === "need" ? { text: x.code === "driver" ? tpl(o.techNeedDriver, { min: x.min_driver ?? "" }) : x.code === "unlocker" ? o.techNeedUnlocker : o.techNeedHags, kind: "warn" }
        : { text: o.techSt.no, kind: "muted" };
      body = (
        <>
          <div className="onb-list">
            <ListRow name={o.cardGpu} sub={<>{setup.gpu}<br />{gpuSub}</>} badge={setup.vendor ? o.okPill : o.techSt.no} kind={setup.vendor ? "ok" : "bad"} />
            <ListRow
              name={o.cardCpu} sub={`${setup.cpu} · ${tpl(o.cpuLine, { threads: setup.threads })}`}
              badge={setup.cpu_ok ? o.cpuOk : o.cpuBadPill} kind={setup.cpu_ok ? "ok" : "bad"}
              help={setup.cpu_ok ? o.cpuOkHelp : tpl(o.cpuBadD, { list: setup.cpu_lacks.join(", ") })}
            />
            <ListRow name={o.cardRam} sub={tpl(o.ramLine, { gb: Math.round(setup.ram_gb) })} badge={setup.ram_low ? o.ramLow : o.ramOk} kind={setup.ram_low ? "warn" : "ok"} help={setup.ram_low ? o.ramLowD : undefined} />
          </div>
          {!setup.cpu_ok && <p className="onb-help is-bad" role="alert">{tpl(o.cpuBadD, { list: setup.cpu_lacks.join(", ") })}</p>}
          <p className="onb-label">{o.techsLabel}</p>
          <div className="onb-list">
            {setup.techs.map((x) => {
              const b = techBadge(x);
              const why = x.status === "ok" ? undefined : tpl(o.techWhy[x.code] ?? "", { min: x.min_driver ?? "" });
              return <ListRow key={x.id} name={TECH_NAME[x.id]} sub={why} badge={b.text} kind={b.kind} help={`${o.techWhat[x.id] ?? ""}${why ? ` ${why}` : ""}`} />;
            })}
          </div>
          <p className="onb-help">{o.setupHelp}</p>
        </>
      );
    }
  } else if (id === "runtimes") {
    const noRoot = !buildReady;
    const items: PkgItem[] = (pkgs.items ?? []).filter((i) => i.required);
    const miss = pkgMissing(pkgs.items);
    const failed = Object.values(rt).some((x) => x.phase === "fail");
    ring = noRoot ? "warn" : !pkgs.items ? "seek" : rtBusy ? "seek" : miss.length === 0 ? "ok" : failed ? "fail" : "warn";
    title = !noRoot && pkgs.items && miss.length === 0 ? o.rtOk : miss.length > 0 ? o.rtMissing : o.rtTitle;
    sub = noRoot ? o.rtNeedRoot : o.rtSub;
    const badgeOf = (i: PkgItem) => pkgBadge(i, rt[i.id]);
    body = noRoot || !pkgs.items ? null : (
      <>
        <div className="onb-list">
          {items.map((i) => {
            const b = badgeOf(i);
            return <ListRow key={i.id} name={i.title} sub={b.why ?? i.publisher} badge={b.text} kind={b.kind} pct={b.pct} />;
          })}
        </div>
        {miss.length > 0 && (
          <button type="button" className="onb-cta" disabled={rtBusy || noGame} onClick={() => void downloadMissing()}>
            {failed && !rtBusy ? <RotateCcw size={17} aria-hidden /> : <Download size={17} aria-hidden />}
            {rtBusy ? o.rtDownloading : failed ? o.rtRetry : o.rtDownload}
          </button>
        )}
        <p className="onb-help onb-left">{o.rtConsent}</p>
      </>
    );
  } else if (id === "heap") {
    const h = heap;
    const loading = heapLoading || !h;
    const okHeap = !!h && h.mb != null && h.mb >= h.rec;
    const failed = !!h && (h.state === "failed" || h.state === "game_running" || h.state === "no_build");
    ring = loading ? "seek" : failed ? "fail" : okHeap ? "ok" : "warn";
    title = loading ? o.heapTitle : failed ? o.heapFail : okHeap ? o.heapOkTitle : tpl(o.heapAskTitle, { mb: h!.rec });
    sub = loading ? o.heapReading : !failed ? o.heapSub
      : h!.state === "game_running" ? o.heapGame : h!.state === "no_build" ? o.heapNoBuild : (o.heapWhy[h!.why ?? "output"] ?? o.heapWhy.output);
    body = loading ? null : failed ? (
      <div className="onb-actions">
        <button type="button" className="onb-cta" onClick={() => void readHeap()} disabled={heapLoading || busy}><RotateCcw size={17} aria-hidden />{o.heapRetry}</button>
        <button type="button" className="onb-card-btn" onClick={advance} disabled={busy}>{o.heapSkip}</button>
      </div>
    ) : (
      <>
        <div className="onb-list">
          <ListRow
            name={o.heapTitle}
            sub={`${tpl(o.heapNowRec, { cur: h!.mb ?? "-", rec: h!.rec })}${h!.state === "default" ? o.heapDefault : ""}`}
            badge={okHeap ? o.heapAlready : tpl(o.heapApply, { mb: h!.rec })} kind={okHeap ? "ok" : "warn"} help={o.heapRecD}
          />
        </div>
        {okHeap ? null : (
          <div className="onb-actions">
            <button type="button" className="onb-cta" onClick={() => void applyHeap()} disabled={busy || kitBusy || noGame}><Gauge size={17} aria-hidden />{tpl(o.heapApply, { mb: h!.rec })}</button>
            <button type="button" className="onb-card-btn" onClick={advance} disabled={busy}>{o.heapSkip}</button>
          </div>
        )}
        {heapMsg && <p className={`onb-help${heapMsg.ok ? "" : " is-bad"}`} role="status">{heapMsg.text}</p>}
        {!okHeap && <p className="onb-help onb-left">{o.heapD}</p>}
      </>
    );
  } else if (id === "saves") {
    const list = cands ?? [];
    ring = !cands ? "seek" : "ok";
    title = !cands ? o.savesSearching
      : list.length ? tpl(o.savesFound, { src: [...new Set(list.map((c) => o.savesKinds[c.kind] ?? c.kind))].join(", ") })
      : o.savesNone;
    sub = cands && list.length === 0 ? o.savesNoneD : o.savesSub;
    body = !cands ? null : (
      <>
        {list.length > 0 && (
          <div className="onb-list">
            {list.map((c) => {
              const done = imported?.path === c.path;
              return (
                <ListRow
                  key={c.path} name={o.savesKinds[c.kind] ?? c.kind}
                  sub={<>{c.short}{c.titles ? ` · ${tpl(o.savesTitles, { n: c.titles })}` : ""}{cacheMsg[c.path] ? <><br />{cacheMsg[c.path]}</> : null}</>}
                  badge={done ? o.savesImportedPill : o.savesFoundPill} kind={done ? "ok" : "cyan"}
                >
                  <div className="onb-row-act">
                    {done ? (
                      <button type="button" className="onb-card-btn" disabled={busy || noGame} onClick={() => void undoImport()}><Undo2 size={14} aria-hidden />{o.savesUndo}</button>
                    ) : (
                      <button type="button" className="onb-card-btn is-primary" disabled={busy || noGame || !!imported} onClick={() => void importSaves(c.path)}>{o.savesImport}</button>
                    )}
                    {c.has_cache && <button type="button" className="onb-card-btn" title={o.cacheNote} disabled={busy || noGame || !!cacheMsg[c.path]} onClick={() => void copyCache(c.path)}>{o.savesCache}</button>}
                  </div>
                </ListRow>
              );
            })}
          </div>
        )}
        <div className="onb-actions">
          <button type="button" className="onb-card-btn" onClick={() => void pickSaves()} disabled={busy}><FolderOpen size={14} aria-hidden />{o.savesPick}</button>
          {!imported && <button type="button" className="onb-card-btn" onClick={startFresh} disabled={busy}>{o.savesFresh}</button>}
        </div>
        {savesNote && <p className={`onb-help${savesNote.ok ? "" : " is-bad"}`} role="status">{savesNote.text}</p>}
        {list.some((c) => c.has_cache) && <p className="onb-help">{o.cacheNote}</p>}
        <p className="onb-help onb-left">{o.savesAuto}</p>
      </>
    );
  } else if (id === "pad") {
    const d = pads;
    const loading = padLoading || !d;
    const list = d?.pads ?? [];
    const ps = list.some((p) => p.kind === "playstation");
    const sdl = d?.sdl;
    ring = loading ? "seek" : ps && sdl && !sdl.installed && (sdl.state === "foreign" || !sdl.available) ? "warn" : "ok";
    title = loading ? o.padSearching : list.length === 0 ? o.padNone : list.length === 1 ? o.padFound : tpl(o.padFoundN, { n: list.length });
    sub = loading ? o.padSearchingD : list.length === 0 ? o.padNoneD : o.padSub;
    const short = (h: string | null) => (h ? `${h.slice(0, 8)}…${h.slice(-4)}` : "-");
    const pill = !sdl ? "missing" : sdl.state === "kit" ? "kit" : sdl.state === "same" ? "same" : sdl.state === "foreign" ? "foreign" : sdl.available ? "absent" : "missing";
    body = loading ? null : (
      <>
        {list.length > 0 && (
          <div className="onb-list">
            {list.map((p) => (
              <ListRow key={`${p.kind}-${p.name}`} name={p.name} sub={o.padKindD[p.kind]} badge={o.padKind[p.kind] ?? p.kind} kind={p.kind === "playstation" ? "cyan" : "ok"} />
            ))}
            {ps && sdl && (
              <ListRow
                name={sdl.version ? tpl(o.padSdl, { v: sdl.version }) : o.padSdlNoVer} help={o.padSdlHelp}
                sub={d!.origin && d!.sha256 ? tpl(o.padSdlD, { origin: d!.origin, sha: short(d!.sha256) }) : undefined}
                badge={o.padPill[pill]} kind={sdl.installed ? "ok" : pill === "absent" ? "cyan" : "warn"}
              >
                {d!.can_remove && (
                  <div className="onb-row-act">
                    <button type="button" className="onb-card-btn" disabled={busy || noGame} onClick={() => void setSdl(false)}><Undo2 size={14} aria-hidden />{o.padUndo}</button>
                  </div>
                )}
              </ListRow>
            )}
          </div>
        )}
        <div className="onb-actions">
          {ps && d!.can_install && (
            <button type="button" className="onb-cta" disabled={busy || kitBusy || noGame} onClick={() => void setSdl(true)}><Gamepad2 size={17} aria-hidden />{o.padInstall}</button>
          )}
          {ps && !padIcons && <button type="button" className="onb-card-btn" disabled={busy || noGame} onClick={() => void usePsIcons()}>{o.padIcons}</button>}
          <button type="button" className="onb-card-btn" disabled={busy || padLoading} onClick={() => void detectPads()}><RotateCcw size={14} aria-hidden />{o.padAgain}</button>
          <button type="button" className="onb-card-btn" disabled={busy} onClick={advance}>{o.padSkip}</button>
        </div>
        {padMsg && <p className={`onb-help${padMsg.ok ? "" : " is-bad"}`} role="status">{padMsg.text}</p>}
        {ps && sdl && !sdl.installed && sdl.state === "foreign" && <p className="onb-help">{o.padForeign}</p>}
        {/* sem Runtimes\SDL3 no kit (manifesto ausente): nao veio nesta versao; com manifesto e sem o arquivo certo: danificado */}
        {ps && sdl && sdl.state === "absent" && !sdl.available && <p className="onb-help is-bad">{d!.origin ? o.padBadRuntime : o.padNoRuntime}</p>}
        {ps && sdl && sdl.state === "absent" && sdl.available && !sdl.kit_installed && <p className="onb-help">{o.padLater}</p>}
        {ps && noGame && <p className="onb-help">{o.padGame}</p>}
      </>
    );
  } else if (id === "game") {
    const noLarp = !buildReady;
    const searching = gameSearching || (!game && !noLarp);
    const c = gameChoice;
    ring = noLarp ? "warn" : searching ? "seek" : c?.valid ? "ok" : "warn";
    title = searching ? o.gameSearching : c?.valid ? o.gameFound : o.gameMissing;
    sub = noLarp ? o.gameNeedLarp : searching ? o.gameSearchingD : c?.valid
      ? (c.dir === game?.status.saved && !picked ? o.gameSaved : o.gameFoundD) : o.gameMissingD;
    body = (
      <>
        <RowCard title={c?.valid ? o.gameRow : o.gameRowMissing} desc={o.gameRowD} action={o.pick} onAction={() => void pickGame()} busy={busy || searching || noLarp} />
        <div className="onb-chips">
          <Chip state={searching ? "pending" : c?.exe ? "ok" : "off"} label={o.chipGameExe} help={o.hGameExe} />
          <Chip state={searching ? "pending" : c?.config ? "ok" : "off"} label={o.chipGameConfig} help={o.hGameConfig} />
        </div>
        <p className={`onb-help${gameBad ? " is-bad" : ""}`}>{gameBad ? o.gameBad : o.gameHelp}</p>
        {!searching && !noLarp && !c?.valid && <button type="button" className="onb-link" onClick={() => void findGame()}>{o.again}</button>}
      </>
    );
  } else if (firstRun) {
    const opening = !gameRun.running && !!store.splash;
    ring = gameRun.running || opening ? "seek" : "warn";
    title = o.firstTitle;
    sub = o.firstSub;
    body = (
      <>
        <RowCard
          title={o.firstTitle} desc={o.firstD} action={o.firstPlay} primary
          onAction={() => void store.play({ kind: "normal" })} busy={busy || gameRun.running || opening || kitBusy || !info?.larp_found}
        />
        <p className="onb-help" role="status">{gameRun.running ? o.firstRunning : o.firstWaiting}</p>
      </>
    );
  } else if (id === "profile") {
    // o kit nao respondeu depois das tentativas: diz isso (com o motivo) e oferece ler de novo
    const stuck = !profLoading && profUnread;
    const none = !profLoading && !stuck && (!profiles || profiles.length === 0);
    const r = applied?.id === sel ? applied.r : null;
    ring = busy || profLoading ? "seek" : none || stuck ? "fail" : applyFail ? "fail" : r?.outcome === "warn" ? "warn" : "ok";
    title = profLoading ? o.profTitle : busy ? o.profApplying : none ? o.profNoneTitle : stuck ? o.profUnreadTitle : applyFail ? o.profFail : r ? (r.outcome === "warn" ? o.profWarn : o.profApplied) : o.profTitle;
    sub = profLoading ? o.profLoading : none ? o.profNone : stuck ? say(unreadWhy, o.profUnread) : (r?.outcome === "warn" && r.note) ? say(r.note, o.profWarn) : tpl(o.profSub, { gpu: info?.gpu ?? "-" });
    body = none || stuck ? (
      <>
        <button type="button" className="onb-card-btn" onClick={() => { setProfTries(0); if (stuck) retryProfiles(); }}><RotateCcw size={14} aria-hidden />{o.again}</button>
        {stuck && <p className="onb-help">{o.profUnreadD}</p>}
      </>
    ) : profLoading ? null : (
      <>
        <div className="onb-radios" role="radiogroup" aria-label={o.profLabel}>
          {shownProfiles.map((p) => {
            const n = profileNum(p.id);
            const base = (n && (t.tech.help as Record<string, string>)[`p${n}`]) || p.notes;
            const gate = nativeGate(p, kit, offer);
            const why = gate === "version" || gate === "removed" ? nativeGateText(gate, offer, t.tech.native) : (p.available ? null : blockText(p, kit, t.tech, t.kitText).text);
            const help = !p.available && gate !== "offer" && why ? `${base ? `${base} ` : ""}${why}` : base;
            const can = p.available || gate === "offer";
            return (
              <div key={p.id} className={`onb-radio${sel === p.id ? " on" : ""}${can ? "" : " off"}`}>
                <button
                  type="button" role="radio" aria-checked={sel === p.id} disabled={busy || !can}
                  className="onb-radio-b" onClick={() => setChoice(p.id)}
                >
                  <i aria-hidden />
                  <span className="onb-radio-t">{profileShortName(p, t.tech.names)}</span>
                  {p.id === recommended?.id && <RecBadge why={recWhy} />}
                  {p.id === active?.id && <em>{o.profCurrent}</em>}
                  {!p.available && <em>{gate === "offer" ? t.tech.native.note : o.profBlocked}</em>}
                </button>
                {help && <Help text={help} />}
              </div>
            );
          })}
        </div>
        <p className="onb-help">{o.profHelp}</p>
      </>
    );
  } else {
    title = o.doneTitle;
    sub = o.doneSub;
    const prof = applied && applied.r.outcome !== "fail" ? profiles?.find((p) => p.id === applied.id) ?? null : null;
    const rows: { label: string; value: string; ok: boolean }[] = [
      { label: o.sLang, value: o.langName, ok: true },
      { label: o.sSetup, value: setup ? (setup.cpu_ok ? setup.gpu : o.sCpuBad) : "-", ok: !!setup?.cpu_ok },
      { label: o.sRoot, value: buildReady ? `${tpl(t.upd.nativeStage, { s: __APP_VERSION__ })} · ${o.sReady}` : o.sMissing, ok: buildReady },
      { label: o.sRuntimes, value: pkgMissing(pkgs.items).length ? o.rtMissing : o.sReady, ok: !!pkgs.items && pkgMissing(pkgs.items).length === 0 },
      { label: o.sGame, value: game?.status.saved_check?.valid ? o.sReady : o.sPending, ok: !!game?.status.saved_check?.valid },
      { label: o.sSaves, value: imported ? o.sImported : fresh || (cands && cands.length === 0) ? o.sFresh : o.sPending, ok: true },
      { label: o.sPad, value: pads?.pads.length ? pads.pads.map((p) => p.name).join(", ") : o.sPadNone, ok: true },
      {
        label: o.sProfile,
        value: prof ? `${profileShortName(prof, t.tech.names)} · ${o.sApplied}` : active ? `${profileShortName(active, t.tech.names)} · ${o.sKept}` : o.sPending,
        ok: !!(prof || active),
      },
    ];
    ring = rows.every((r) => r.ok) ? "ok" : "warn";
    body = (
      <>
        <div className="onb-summary">
          {rows.map((r) => (
            <div key={r.label} className="onb-sum-row">
              <span className="onb-sum-l">{r.label}</span>
              <span className="onb-sum-v">{r.value}</span>
              <span className={`onb-sum-i ${r.ok ? "is-ok" : "is-warn"}`} aria-hidden>{r.ok ? <Check size={14} strokeWidth={2.6} /> : "!"}</span>
            </div>
          ))}
        </div>
        <p className="onb-help onb-left">{o.savesAuto}</p>
      </>
    );
  }

  // algo baixando ou aplicando neste assistente (arquivos de terceiros, heap, perfil, saves, controle,
  // build de novo, build nativa): Voltar e Configurar depois ficam travados ate terminar, para o passo
  // nunca sair no meio e deixar o download ou a aplicacao sem tela
  const locked = busy || rtBusy || retrying || !!nativeAsk;
  lockedRef.current = locked;

  return (
    <div className="onb" role="dialog" aria-modal="true" aria-label={o.dialog}>
      <div className="onb-body" key={id}>
        <StatusRing kind={ring} />
        <h1 className="onb-title">{title}</h1>
        <p className="onb-sub" aria-live="polite">{sub}</p>
        <div className="onb-content">{body}</div>
        {dist && !buildReady && (
          <p className={`onb-help onb-build${dist.sync_error && !dist.syncing ? " is-bad" : ""}`} role="status">
            {dist.sync_error && !dist.syncing ? (
              <>
                {tpl(o.buildFail, { why: say(dist.sync_error, t.kitText.fallback) })}{" "}
                <button type="button" className="onb-link" onClick={() => void retryDist()} disabled={retrying || store.game.running}>{o.buildRetry}</button>
              </>
            ) : dist.progress && dist.progress[1] > 0
              ? tpl(o.buildProgress, { n: dist.progress[0], total: dist.progress[1] })
              : o.buildPreparing}
          </p>
        )}
        {dist?.problem && <p className="onb-help is-bad" role="alert">{say(dist.problem, t.kitText.fallback)}</p>}
      </div>
      <footer className="onb-bar">
        <button type="button" className="onb-back" onClick={back} disabled={locked} title={locked ? o.lockedHint : undefined} style={{ visibility: step === 0 ? "hidden" : undefined }}>{o.back}</button>
        <div className="onb-mid">
          <div className="onb-dots" role="list" aria-label={o.steps}>
            {STEPS.map((s, i) => (
              <span key={s} role="listitem" className={`onb-dot${i === step ? " cur" : i < step ? " done" : ""}`} aria-current={i === step ? "step" : undefined}
                aria-label={tpl(o.stepOf, { n: i + 1, total: STEPS.length })} />
            ))}
          </div>
          <button
            type="button" className="onb-later" onClick={() => void finishOnboarding()} disabled={locked || id === "done"} title={locked ? o.lockedHint : undefined}
            style={{ visibility: id === "done" ? "hidden" : undefined }}
          >{o.later}</button>
        </div>
        <button type="button" className="onb-next" onClick={() => void next()} disabled={!valid || busy || locked}>
          {id === "done" ? o.start : id === "profile" && willApply ? o.applyNext : o.next}
        </button>
      </footer>
      {nativeAsk && offer && (
        <NativeConfirm
          profile={nativeAsk} offer={offer} onClose={() => setNativeAsk(null)}
          onDone={(r) => { setApplyFail(false); setApplied({ id: nativeAsk.id, r }); advance(); }}
        />
      )}
    </div>
  );
}
