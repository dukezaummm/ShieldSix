// Assistente de primeira execucao: idioma, Placa (placa, VRAM e DXR, console Series X ou S, processador,
// RAM e tecnologias), Tela (monitor, saida, taxa e upscaler, gravados ao Comecar), pasta do jogo
// (obrigatoria pelo Procurar, sem busca no disco), arquivos de terceiros, heap (NVIDIA), seus saves, perfil,
// controle e resumo. A build do ShieldSix ja vem na pasta onde ele foi instalado: o launcher so a poe no
// lugar sozinho (uma linha de progresso).
// Regra do dono: nenhum caminho do computador aparece na tela; so estado amigavel, cards e selos do app.
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Check, CircleCheck, Download, FolderOpen, Gamepad2, Gauge, Monitor, RotateCcw, Undo2, X } from "lucide-react";
import { api, quietApi, type ActionResult, type ConsoleChoice, type DisplayInfo, type DistStatus, type GameCheck, type HeapRead, type ImportDone, type MySetup, type OptionsStatus, type PadDetect, type PkgItem, type Profile, type SavesCandidate, type ScreenUpscaler, type SetupTech } from "../api";
import { gameProblemText } from "../lib/gameProblem";
import { humanizeKit } from "../lib/kitText";
import { failWhy } from "../lib/result";
import { tpl, useI18n } from "../i18n";
import { consoleRec, profileRec } from "../lib/recommend";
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

type StepId = "lang" | "setup" | "screen" | "game" | "runtimes" | "heap" | "saves" | "pad" | "profile" | "done";
// o controle vem depois do perfil: com o kit ja instalado, o suporte PlayStation entra com registro
const ALL_STEPS: StepId[] = ["lang", "setup", "screen", "game", "runtimes", "heap", "saves", "profile", "pad", "done"];
type Ring = "ok" | "seek" | "warn" | "fail" | "screen";

/** Os tamanhos de saida da tela Tela (os 16:9 que o jogo le em settings.ini resolution). */
const SIZES = [
  { p: "1440p", res: "2560x1440", w: 2560, h: 1440 },
  { p: "1080p", res: "1920x1080", w: 1920, h: 1080 },
  { p: "936p", res: "1664x936", w: 1664, h: 936 },
  { p: "720p", res: "1280x720", w: 1280, h: 720 },
] as const;
const FPS = ["30", "40", "60"] as const;
const UPSCALERS: ScreenUpscaler[] = ["dlss", "fsr", "off", "default"];
/** Nomes de produto dos upscalers que vem de um perfil e nao tem pilula aqui. */
const UP_NAME: Record<string, string> = { xess: "XeSS", dittosr: "DittoSR", dlss: "DLSS", fsr: "FSR" };
/** Problemas da pasta que sao do executavel (a marca "Executavel do jogo" fica apagada). */
const EXE_PROBLEMS = ["bracket", "exe_missing", "exe_cloud", "exe_small", "exe_unreadable"];

/** O maior tamanho de saida que cabe na tela (o menor quando nenhum cabe). */
function fitSize(d: DisplayInfo | null | undefined) {
  if (!d) return null;
  return SIZES.find((x) => x.w <= d.width && x.h <= d.height) ?? SIZES[SIZES.length - 1];
}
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
      ) : kind === "screen" ? <Monitor size={34} strokeWidth={2.2} /> : kind === "ok" ? <Check size={34} strokeWidth={2.4} /> : kind === "fail" ? <X size={32} strokeWidth={2.4} /> : <span className="onb-bang">!</span>}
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

/** Escolha unica em pilulas com opcao desligada, selo e a explicacao da escolhida embaixo. */
function OptGroup<T extends string>({ label, value, options, onChange, disabled, help }: {
  label: string; value: T | null; onChange: (v: T) => void; disabled?: boolean; help?: ReactNode;
  options: { value: T; label: string; tag?: ReactNode; off?: boolean; title?: string }[];
}) {
  return (
    <div className="onb-opt">
      <p className="onb-label">{label}</p>
      <div className="onb-opt-row" role="radiogroup" aria-label={label}>
        {options.map((x) => (
          <button
            key={x.value} type="button" role="radio" aria-checked={value === x.value} title={x.title}
            className={`onb-opt-b${value === x.value ? " on" : ""}`} disabled={disabled || x.off} onClick={() => onChange(x.value)}
          >
            <span>{x.label}</span>{x.tag}
          </button>
        ))}
      </div>
      {help && <p className="onb-opt-d">{help}</p>}
    </div>
  );
}

export function Onboarding() {
  const { t, lang } = useI18n();
  // texto do backend em texto de gente: sem caminho do usuario, sem nome de script, no idioma da tela
  // (o que ficaria no outro idioma vira o aviso neutro `fb`)
  const say = (s: string | null | undefined, fb: string) => (s ? humanizeKit(s, t.tech.caps as Record<string, string>, t.kitText, fb).trim() : "") || fb;
  const o = t.onboard;
  const store = useStore();
  const { info, kit, profiles, profilesUnread, retryProfiles, setLang, run, track, refreshInfo, refreshKit, refreshProfiles, finishOnboarding, kitBusy } = store;
  const [step, setStep] = useState(0);
  // aviso dos relatorios de crash no resumo final: so quando o webhook veio na build
  const [reportsOn, setReportsOn] = useState(false);
  useEffect(() => { quietApi.reportInfo().then((r) => setReportsOn(r.available && r.crash_reports), () => setReportsOn(false)); }, []);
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

  // ---------- tela Placa: o console (Series S ou X), gravado pelo kit ao Comecar ----------
  const consoleNow = kit?.console?.current ?? null;
  const consoleRecd = useMemo(() => {
    const k = consoleRec(kit, info, recText(lang));
    if (k.v) return k;
    if (!setup) return { v: null, why: "" };
    // sem o kit ainda: a mesma regra do kit (Series X so em placa dedicada de 16 GB ou mais)
    const x = !setup.integrated && (setup.vram_mb ?? 0) >= 16 * 1024 - 512;
    return { v: (x ? "series-x" : "series-s") as ConsoleChoice, why: x ? o.consoleWhyX : o.consoleWhyS };
  }, [kit, info, lang, setup, o.consoleWhyX, o.consoleWhyS]);
  const xBlocked = !!setup?.integrated || kit?.console?.series_x_fit === "blocked";
  const [consoleSel, setConsoleSel] = useState<ConsoleChoice | null>(null);
  const consoleShown: ConsoleChoice = consoleSel ?? consoleNow ?? consoleRecd.v ?? "series-s";

  // ---------- tela Tela: monitor, saida, taxa e upscaler (gravados ao Comecar, so o que o jogador marcou) ----------
  const [disp, setDisp] = useState<DisplayInfo | null | undefined>(undefined);
  const [optSt, setOptSt] = useState<OptionsStatus | null>(null);
  const [outSel, setOutSel] = useState<string | null>(null);
  const [fpsSel, setFpsSel] = useState<string | null>(null);
  const [upSel, setUpSel] = useState<ScreenUpscaler | null>(null);
  const fit = fitSize(disp);
  const curRes = optSt?.values["settings:resolution"]?.current ?? null;
  const curFps = optSt?.values["options:frame_rate"]?.current ?? null;
  const curUp = optSt?.values["settings:upscaler"]?.current ?? null;
  // sem linha (ou "default") a Saida fica em Auto e grava o tamanho que cabe; um valor que as Opcoes
  // aceitam mas que nao e pilula daqui (ultrawide, 4K) fica sem pilula marcada e so muda se o jogador marcar
  const resUnset = !curRes || curRes.trim().toLowerCase() === "default";
  const resOther = !resUnset && !SIZES.some((x) => x.res === curRes);
  const outShown: string | null = outSel ?? (resUnset || curRes === fit?.res ? "auto" : resOther ? null : curRes);
  const resLabel = (r: string) => SIZES.find((x) => x.res === r)?.p ?? r.replace(/^(\d+)x(\d+)$/, "$1 × $2");
  const fpsShown = fpsSel ?? (curFps && (FPS as readonly string[]).includes(curFps) ? curFps : null);
  const upKnown = !curUp || curUp === "default" || (UPSCALERS as string[]).includes(curUp);
  const upShown: ScreenUpscaler | null = upSel ?? (!curUp || curUp === "default" ? "default" : upKnown ? (curUp as ScreenUpscaler) : null);
  const upCurName = curUp && !upKnown ? (UP_NAME[curUp.trim().toLowerCase()] ?? curUp) : null;
  const upEff = upSel ?? curUp;
  const curMode = optSt?.values["settings:upscaler_mode"]?.current?.trim().toLowerCase() ?? null;
  // o modo native com o Series S trava (as Opcoes recusam): o assistente nao mexe no modo, so avisa
  const nativeOnS = consoleShown === "series-s" && curMode === "native" && upEff?.trim().toLowerCase() !== "off";
  const dlssOk = setup?.techs.some((x) => x.id === "dlss_sr" && x.status === "ok") ?? false;
  /** Comecar: grava saida, taxa e upscaler (so o que o jogador marcou ou a Auto sem linha) e o console escolhido. */
  const saveScreen = async () => {
    if (!info?.larp_found) return;
    const res = outSel ? (outSel === "auto" ? fit?.res ?? null : outSel) : resUnset ? fit?.res ?? null : null;
    const wRes = res && res !== curRes ? res : null;
    const wFps = fpsSel && fpsSel !== curFps ? fpsSel : null;
    const wUp = upSel && upSel !== (curUp ?? "default") ? upSel : null;
    let screenOk = true;
    if (wRes || wFps || wUp) screenOk = !!(await run(() => api.onboardScreenApply(wRes, wFps, wUp)));
    const wantConsole = !!consoleSel && consoleSel !== consoleNow;
    let consoleOk = false;
    if (wantConsole && kit?.console) {
      const r = await track(() => api.kitConsole(consoleSel!));
      consoleOk = !!r && r.outcome !== "fail";
      await refreshKit();
    } else if (wantConsole) {
      // sem o kit (perfil nao aplicado) o console nao tem onde ser gravado: avisa em vez de sumir calado
      store.toast(o.consoleLater, "warn");
    }
    const screenDone = !!(wRes || wFps || wUp) && screenOk;
    if (screenDone && consoleOk) store.toast(o.screenSaved, "ok");
    else if (screenDone) store.toast(o.screenOnlySaved, "ok");
    else if (consoleOk) store.toast(o.consoleSaved, "ok");
  };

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
  // escolha OBRIGATORIA pelo Procurar (sem busca no disco): a checagem funda acende as duas marcas
  const [picked, setPicked] = useState<GameCheck | null>(null);
  const [checking, setChecking] = useState(false);
  const [gameBad, setGameBad] = useState(false);
  const [gameSaved, setGameSaved] = useState(false);
  const pickGame = async () => {
    const dir = await run(() => api.pickFolder(o.gamePickTitle));
    if (!dir) return;
    setChecking(true);
    setGameSaved(false);
    const c = await run(() => api.checkGameDir(dir));
    setChecking(false);
    setGameBad(!c);
    setPicked(c ?? null);
  };
  const gameChoice: GameCheck | null = picked;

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
    if (id === "screen" && disp === undefined) {
      void api.displayInfo().then((d) => setDisp(d ?? null), () => setDisp(null));
      if (info?.larp_found) void quietApi.optionsStatus().then(setOptSt, () => setOptSt(null));
    }
    if (id === "saves" && !cands) void loadCands();
    if (id === "heap" && !heap && !heapLoading) void readHeap();
    if (id === "pad" && !pads && !padLoading) void detectPads();
  }, [id, disp, info?.larp_found, cands, loadCands, heap, heapLoading, readHeap, pads, padLoading, detectPads]);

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
      case "game": return !!gameChoice?.valid && !checking;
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
    if (id === "game" && gameChoice?.valid && !gameSaved) {
      setBusy(true);
      const r = await run(() => api.setGameDir(gameChoice.dir));
      setBusy(false);
      if (!r) return;
      setGameSaved(true);
      store.dismissNotice();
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
    if (id === "done") {
      setBusy(true);
      await saveScreen();
      setBusy(false);
      void finishOnboarding();
      return;
    }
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
    // tela Placa: check grande, a placa, "12 GB VRAM · DXR 1.2" e o console logo abaixo
    ring = !setup ? "seek" : setup.cpu_ok ? "ok" : "fail";
    title = setup ? setup.gpu : o.setupTitle;
    const vram = setup?.vram_mb && setup.vram_mb >= 1024 ? Math.round(setup.vram_mb / 1024) : null;
    sub = !setup ? o.setupLoading : (
      <span className="onb-hl">{[vram == null ? o.gpuNoVram : tpl(o.cardVram, { vram }), setup.dxr ? tpl(o.cardDxr, { v: setup.dxr }) : null].filter(Boolean).join(" · ")}</span>
    );
    if (setup) {
      const techBadge = (x: SetupTech): { text: string; kind: BadgeKind } =>
        x.status === "ok" ? { text: o.techSt.ok, kind: "ok" }
        : x.status === "need" ? { text: x.code === "driver" ? tpl(o.techNeedDriver, { min: x.min_driver ?? "" }) : x.code === "unlocker" ? o.techNeedUnlocker : o.techNeedHags, kind: "warn" }
        : { text: o.techSt.no, kind: "muted" };
      const consoleName = (v: ConsoleChoice) => (v === "series-x" ? o.consoleX : o.consoleS);
      body = (
        <>
          <OptGroup<ConsoleChoice>
            label={o.consoleLabel} value={consoleShown} onChange={setConsoleSel} disabled={!setup.cpu_ok}
            options={(["series-x", "series-s"] as ConsoleChoice[]).map((v) => ({
              value: v, label: consoleName(v), off: v === "series-x" && xBlocked, title: v === "series-x" && xBlocked ? o.consoleXBlocked : undefined,
              tag: consoleRecd.v === v ? <RecBadge why={consoleRecd.why} /> : undefined,
            }))}
            help={<>{o.consoleD}{xBlocked && <> {o.consoleXBlocked}</>}</>}
          />
          <div className="onb-list">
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
  } else if (id === "screen") {
    // tela Tela: o monitor onde o launcher esta (sem nome: so os seletores)
    ring = disp === undefined ? "seek" : "screen";
    title = disp?.name ?? o.screenTitle;
    sub = disp ? <span className="onb-hl">{tpl(o.screenLine, { w: disp.width, h: disp.height, hz: disp.hz })}</span> : disp === undefined ? "" : o.screenUnknown;
    const big = (x: (typeof SIZES)[number]) => !!disp && (x.w > disp.width || x.h > disp.height);
    body = disp === undefined ? null : (
      <>
        {fit && <p className="onb-fit" role="status"><CircleCheck size={15} aria-hidden />{tpl(o.screenMax, { p: fit.p })}</p>}
        <OptGroup<string>
          label={o.outLabel} value={outShown} onChange={setOutSel}
          options={[{ value: "auto", label: o.outAuto, off: !fit }, ...SIZES.map((x) => ({ value: x.res as string, label: x.p, off: big(x) }))]}
          help={outShown === null && curRes ? tpl(o.outCur, { res: resLabel(curRes) }) : o.outD}
        />
        <OptGroup<string> label={o.fpsLabel} value={fpsShown} onChange={setFpsSel} options={FPS.map((v) => ({ value: v as string, label: v }))} help={o.fpsD} />
        <OptGroup<ScreenUpscaler>
          label={o.upLabel} value={upShown} onChange={setUpSel}
          options={UPSCALERS.map((v) => ({
            value: v, label: v === "dlss" ? o.upDlss : v === "fsr" ? o.upFsr : v === "off" ? o.upGame : o.upDefault,
            off: v === "dlss" && !dlssOk, title: v === "dlss" && !dlssOk ? o.upNoDlss : o.upD[v],
          }))}
          help={upShown ? <>{o.upD[upShown]}{upSel && <> {o.upOverProfile}</>}</> : upCurName ? tpl(o.upCur, { name: upCurName }) : o.upD.default}
        />
        {nativeOnS && <p className="onb-help is-bad" role="alert">{o.upNativeS}</p>}
        <p className="onb-help">{o.screenHelp}</p>
      </>
    );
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
    // tela Jogo: escolha obrigatoria pelo Procurar; as marcas acendem com a checagem funda
    const noLarp = !buildReady;
    const c = gameChoice;
    const bad = !!c && !c.valid;
    ring = noLarp ? "warn" : checking ? "seek" : c?.valid ? "ok" : bad ? "fail" : "warn";
    title = checking ? o.gameChecking : c?.valid ? o.gameFound : o.gameChoose;
    sub = noLarp ? o.gameNeedLarp : checking ? "" : c?.valid ? o.gameOkD
      : bad ? <span className="onb-bad">{gameProblemText(c.problem ?? "other", c.missing, t)}</span> : o.gameChooseD;
    const exeOk = !!c && c.exe && !EXE_PROBLEMS.includes(c.problem ?? "");
    // so o nome da pasta na tela (nunca o caminho do computador)
    const folder = c ? c.dir.split(/[\\/]/).filter(Boolean).pop() ?? c.dir : null;
    body = (
      <>
        <div className={`onb-pick${c?.valid ? " is-ok" : bad ? " is-bad" : ""}`}>
          <FolderOpen size={16} aria-hidden />
          <span className="onb-pick-v" title={folder ?? undefined}>{folder ?? o.gameNone}</span>
          <button type="button" className="onb-card-btn is-primary" onClick={() => void pickGame()} disabled={busy || checking || noLarp}>{o.gameBrowse}</button>
        </div>
        <div className="onb-chips">
          <Chip state={checking ? "pending" : c?.valid ? "ok" : "off"} label={o.chipFiles} help={o.hFiles} />
          <Chip state={checking ? "pending" : exeOk ? "ok" : "off"} label={o.chipExe} help={o.hExe} />
        </div>
        <p className={`onb-help${gameBad ? " is-bad" : ""}`}>{gameBad ? o.gameBad : o.gameHelp}</p>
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
      { label: o.sScreen, value: [outShown === "auto" ? (fit ? `${o.outAuto} (${fit.p})` : o.outAuto) : outShown ? resLabel(outShown) : curRes ? resLabel(curRes) : null, fpsShown ? `${fpsShown} FPS` : null].filter(Boolean).join(" · "), ok: true },
      { label: o.sGame, value: gameSaved ? o.sReady : o.sPending, ok: gameSaved },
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
        {reportsOn && <p className="onb-help onb-left">{o.crashNotice}</p>}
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
