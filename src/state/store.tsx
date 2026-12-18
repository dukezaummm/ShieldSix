import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  api, on, quietApi, setErrorSink, type AppInfo, type CrashBrief, type CrashReportState, type GameState, type KitOutputEvent, type KitStatus, type PlayMode,
  type Prefs, type Profile, type RebuildInfo, type RebuildResult, type Sample, type SessionSummary, type UpdateInfo,
} from "../api";
import type { CaptureId, KitAction, Lang } from "../api/types";
import { DICTS } from "../i18n";
import { earlyExitText, gameDirErrorCode, gameProblemText, missingFromMessage } from "../lib/gameProblem";
import { humanizeKit } from "../lib/kitText";
import { kitFilesChanged } from "../lib/kitEvents";
import { invalidateOptions, optLabelsIn } from "../lib/larpOptions";

export type Tab = "home" | "tech" | "perf" | "tests" | "kit" | "mods" | "updates" | "log" | "about" | "pcsetup" | "comp" | "opts";
export type ToastKind = "info" | "ok" | "warn" | "error";
export type ToastAction = { label: string; run: () => void };
export type ToastItem = { id: number; text: string; kind: ToastKind; action?: ToastAction };
/** Aviso fixo do Inicio: a pasta do jogo recusada no Jogar ("game_dir") ou o jogo que fechou ao abrir ("early"). */
export type HomeNotice = { kind: "game_dir" | "early"; text: string; /** oferece "Escolher a pasta do jogo" */ pick: boolean };
/** O aviso como fica guardado: o texto e montado no idioma da tela a cada troca. */
type NoticeSrc = Omit<HomeNotice, "text"> & { text: (d: (typeof DICTS)[Lang]) => string };

type Store = {
  tab: Tab;
  setTab: (t: Tab) => void;
  lang: Lang;
  setLang: (l: Lang) => void;
  info: AppInfo | null;
  prefs: Prefs | null;
  kit: KitStatus | null;
  profiles: Profile[] | null;
  sessions: SessionSummary[] | null;
  update: UpdateInfo | null;
  game: GameState;
  splash: PlayMode | null;
  hideSplash: () => void;
  toasts: ToastItem[];
  toast: (text: string, kind?: ToastKind, action?: ToastAction) => void;
  dismissToast: (id: number) => void;
  /** Roda uma chamada; erro ja vira toast no api, aqui devolve undefined. */
  run: <T>(p: () => Promise<T>) => Promise<T | undefined>;
  refreshInfo: () => Promise<void>;
  /** quiet: releitura automatica (sem toast se falhar). Devolve se a resposta entrou na tela. */
  refreshKit: (quiet?: boolean) => Promise<boolean>;
  refreshProfiles: (quiet?: boolean) => Promise<void>;
  /** O status do kit nao respondeu e nao ha lista de perfis lida (profiles fica nulo): o motivo (cru, a tela
   *  humaniza) e se as releituras automaticas acabaram. Nulo com a lista lida. */
  profilesUnread: { why: string; stuck: boolean } | null;
  /** Le os perfis de novo do zero (botao "Tentar de novo" de Tecnologias). */
  retryProfiles: () => void;
  refreshSessions: () => Promise<void>;
  refreshPrefs: () => Promise<void>;
  /** Rele o LARP da pasta e as builds nativas do kit (local, sem rede). */
  checkUpdate: () => Promise<void>;
  setUpdate: (u: UpdateInfo) => void;
  /** Mods instalados com versao nova no catalogo (ponto no icone Mods do dock). */
  modUpdates: string[];
  setModUpdates: (ids: string[]) => void;
  /** Le o catalogo de mods (force = ignora o intervalo e a preferencia). */
  checkMods: (force?: boolean) => Promise<void>;
  savePrefs: (patch: Partial<Prefs>) => Promise<void>;
  /** noMods: "Abrir uma vez sem mods" (cartao de erro): LARP_NO_MODS=1 so nesta abertura */
  /** bench: "Teste de desempenho" (Testes): LARP_BENCH=1 so nesta abertura */
  play: (mode: PlayMode, noMods?: boolean, bench?: boolean) => Promise<void>;
  lastExitSession: string | null;
  /** O jogo fechou com erro (ou ficou sem janela): o cartao calmo do Inicio. Some no proximo Jogar. */
  crash: CrashBrief | null;
  dismissCrash: () => void;
  /** Programas de captura abertos no ultimo Jogar (so aviso: o jogo abriu igual). */
  capture: CaptureId[];
  dismissCapture: () => void;
  /** "Nao avisar de novo" para um programa (guardado nas preferencias do launcher). */
  quietCapture: (id: CaptureId) => Promise<void>;
  /** O relatorio do ultimo crash foi enviado ao time (ou ficou na fila sem internet). */
  crashReport: CrashReportState | null;
  /** Aviso fixo do Inicio (pasta do jogo recusada, fechou ao abrir). Some no X, no proximo Jogar ou com a pasta trocada. */
  notice: HomeNotice | null;
  dismissNotice: () => void;
  /** Abre o seletor, confere a pasta (checagem funda) e salva; o motivo se ela nao serve. */
  pickGameDir: () => Promise<void>;
  /** Estado da reconstrucao da build nativa (reconstruir.ps1). */
  rebuild: RebuildInfo | null;
  refreshRebuild: () => Promise<void>;
  rebuilding: boolean;
  rebuildResult: RebuildResult | null;
  runRebuild: () => Promise<void>;
  /** Acao do kit, instalacao ou volta de versao rodando (por esta tela ou pelo backend): JOGAR fica bloqueado. */
  kitBusy: boolean;
  /** Roda uma acao que mexe no kit ou na pasta do LARP marcando kitBusy enquanto dura. */
  track: <T>(p: () => Promise<T>) => Promise<T | undefined>;
  /** Heap pedido com sucesso que o play.log ainda nao confirmou (vale na proxima abertura). */
  heapPending: number | null;
  setHeapPending: (mb: number | null) => void;
  /** Assistente de primeira execucao aberto (esconde a barra do topo e o dock). */
  onboardingOpen: boolean;
  setOnboardingOpen: (v: boolean) => void;
  /** Reabre o assistente (Sobre > Configuracao inicial > Rodar de novo). */
  openOnboarding: () => void;
  /** Acao do kit pedida de fora da tela Kit (ex.: "Reaplicar" de um toast): o Kit abre a confirmacao ao montar. */
  kitAsk: KitAction | null;
  setKitAsk: (a: KitAction | null) => void;
  /** Arquivos novos do kit copiados e o perfil ainda nao reaplicado (sobrevive a troca de aba). */
  kitReapply: boolean;
  setKitReapply: (v: boolean) => void;
  /** Fecha o assistente e marca como visto (Comecar ou Configurar depois). */
  finishOnboarding: () => Promise<void>;
  /** Pasta do LARP trocada (assistente, Sobre): rele tudo que depende dela, atualizacao forcada. */
  afterLarpChanged: () => Promise<void>;
};

const Ctx = createContext<Store | null>(null);

/** Amostras ao vivo e a saida do kit: mudam varias vezes por segundo, entao ficam num contexto proprio
 *  (so Desempenho, Kit e quem mostra a saida re-renderizam, nao o app inteiro). */
type LiveStore = { live: Sample[]; kitLog: KitOutputEvent[]; clearKitLog: () => void };
const LiveCtx = createContext<LiveStore | null>(null);
/** Ate 2 h de amostras a cada 2 s; a sessao inteira fica gravada no disco. */
const LIVE_MAX = 3600;
const KITLOG_MAX = 800;

const LANG_KEY = "shieldsix_lang";
const HEAP_KEY = "shieldsix.heapPending";
const idleGame: GameState = { running: false, pid: null, started_at: null, mode: null };
const SIX_HOURS = 6 * 60 * 60 * 1000;
const ONBOARD_KEY = "shieldsix.onboarded";

/** O assistente ja foi visto. A migracao de um ShieldSix antigo (pasta do LarpCity guardada em
 *  legacy_larp_dir, onboarded falso) reabre os passos mesmo com a marca antiga do localStorage,
 *  para trazer os saves e apontar o jogo na pasta nova. */
export function onboardingSeen(p: Pick<Prefs, "onboarded" | "legacy_larp_dir">, localFlag: string | null): boolean {
  if (p.onboarded) return true;
  if (p.legacy_larp_dir) return false;
  return localFlag === "1";
}

/** O backend manda: com a migracao pedindo o assistente de novo (onboarded falso e a pasta antiga
 *  guardada), a marca antiga do localStorage sai, para nada abaixo (idioma, reaberturas) a tomar por vista. */
function syncOnboardFlag(p: Pick<Prefs, "onboarded" | "legacy_larp_dir">) {
  if (!p.onboarded && p.legacy_larp_dir) localStorage.removeItem(ONBOARD_KEY);
  else if (p.onboarded) localStorage.setItem(ONBOARD_KEY, "1");
}

export function StoreProvider({ children }: { children: ReactNode }) {
  const [tab, setTab] = useState<Tab>("home");
  const [lang, setLangState] = useState<Lang>(() => (localStorage.getItem(LANG_KEY) === "en" ? "en" : "pt"));
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [prefs, setPrefs] = useState<Prefs | null>(null);
  const [kit, setKit] = useState<KitStatus | null>(null);
  const [profiles, setProfiles] = useState<Profile[] | null>(null);
  const [sessions, setSessions] = useState<SessionSummary[] | null>(null);
  const [update, setUpdate] = useState<UpdateInfo | null>(null);
  const [modUpdates, setModUpdates] = useState<string[]>([]);
  const [game, setGame] = useState<GameState>(idleGame);
  const [live, setLive] = useState<Sample[]>([]);
  const [kitLog, setKitLog] = useState<KitOutputEvent[]>([]);
  const [splash, setSplash] = useState<PlayMode | null>(null);
  const [toasts, setToasts] = useState<ToastItem[]>([]);
  const [lastExitSession, setLastExit] = useState<string | null>(null);
  const [crash, setCrash] = useState<CrashBrief | null>(null);
  const dismissCrash = useCallback(() => setCrash(null), []);
  const [capture, setCapture] = useState<CaptureId[]>([]);
  const dismissCapture = useCallback(() => setCapture([]), []);
  const [crashReport, setCrashReport] = useState<CrashReportState | null>(null);
  // o aviso guarda como montar o texto, nao o texto pronto: trocar PT/EN com ele aberto troca o cartao junto
  const [noticeRaw, setNotice] = useState<NoticeSrc | null>(null);
  const notice = useMemo<HomeNotice | null>(() => (noticeRaw ? { kind: noticeRaw.kind, pick: noticeRaw.pick, text: noticeRaw.text(DICTS[lang]) } : null), [noticeRaw, lang]);
  const dismissNotice = useCallback(() => setNotice(null), []);
  const pickGameDirRef = useRef<() => Promise<void>>(async () => {});
  const pickGameDir = useCallback(() => pickGameDirRef.current(), []);
  const [rebuild, setRebuild] = useState<RebuildInfo | null>(null);
  const [rebuildingLocal, setRebuilding] = useState(false);
  const [rebuildResult, setRebuildResult] = useState<RebuildResult | null>(null);
  const [ops, setOps] = useState(0);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [kitAsk, setKitAsk] = useState<KitAction | null>(null);
  const [kitReapply, setKitReapply] = useState(false);
  const [heapPending, setHeapPendingState] = useState<number | null>(() => {
    const v = Number(localStorage.getItem(HEAP_KEY));
    return v === 1024 || v === 2048 ? v : null;
  });
  const toastId = useRef(0);
  const langRef = useRef(lang);
  langRef.current = lang;
  const prefsRef = useRef<Prefs | null>(null);
  prefsRef.current = prefs;
  // gravacoes de preferencia em fila: cada uma parte do resultado da anterior (sem foto velha)
  const prefsChain = useRef<Promise<unknown>>(Promise.resolve());

  const dismissToast = useCallback((id: number) => setToasts((p) => p.filter((x) => x.id !== id)), []);
  const toast = useCallback((text: string, kind: ToastKind = "info", action?: ToastAction) => {
    const id = ++toastId.current;
    setToasts((p) => [...p.slice(-3), { id, text, kind, action }]);
    // com acao (ex.: Abrir o PDF) o toast fica mais tempo para dar tempo de clicar
    window.setTimeout(() => setToasts((p) => p.filter((x) => x.id !== id)), kind === "error" && !action ? 7000 : kind === "warn" || action ? 12000 : 4500);
  }, []);

  useEffect(() => {
    // Jogar com a pasta salva invalida: "[game_dir:<codigo>] ..." (onboard::ready_to_play). O codigo vira o
    // motivo no idioma da tela e o toast oferece escolher a pasta ali mesmo (nunca o codigo cru na tela)
    const pickGameDir = async () => {
      const d = DICTS[langRef.current];
      const dir = await api.pickFolder(d.onboard.gamePickTitle).catch(() => null);
      if (!dir) return;
      const c = await api.checkGameDir(dir).catch(() => null);
      if (!c) return;
      if (!c.valid) { setNotice({ kind: "game_dir", text: (dd) => gameProblemText(c.problem ?? "other", c.missing, dd), pick: true }); setTab("home"); return; }
      const r = await api.setGameDir(c.dir).catch(() => null);
      if (r) { setNotice(null); toast(d.toast.gameDirSaved, "ok"); }
    };
    pickGameDirRef.current = pickGameDir;
    setErrorSink((e) => {
      const d = DICTS[langRef.current];
      const code = gameDirErrorCode(e.message);
      if (code) {
        // aviso fixo no Inicio (nao um toast que some), com o botao de escolher a pasta
        const missing = missingFromMessage(e.message);
        setNotice({ kind: "game_dir", text: (dd) => gameProblemText(code, missing, dd), pick: true });
        setTab("home");
        return;
      }
      // nunca a pasta do usuario nem o nome interno do comando no toast; frases do kit e do backend viram
      // texto da tela, e o que ficaria no outro idioma vira um aviso neutro
      // e o id interno de uma opcao ("settings:upscaler_mode") vira o rotulo que a tela mostra
      toast(humanizeKit(optLabelsIn(e.message, langRef.current), d.tech.caps as Record<string, string>, d.kitText, d.toast.errorAny) || d.toast.errorAny, "error");
    });
  }, [toast]);

  const run = useCallback(async <T,>(p: () => Promise<T>): Promise<T | undefined> => {
    try {
      return await p();
    } catch {
      // o erro ja foi para o toast pelo setErrorSink (api/index.ts)
      return undefined;
    }
  }, []);

  const track = useCallback(async <T,>(p: () => Promise<T>): Promise<T | undefined> => {
    setOps((n) => n + 1);
    // a acao pode ter mexido nas opcoes do jogo: a proxima leitura das opcoes nao reaproveita uma de antes
    try { return await run(p); } finally { invalidateOptions(); setOps((n) => n - 1); }
  }, [run]);

  const setHeapPending = useCallback((mb: number | null) => {
    setHeapPendingState(mb);
    if (mb === null) localStorage.removeItem(HEAP_KEY); else localStorage.setItem(HEAP_KEY, String(mb));
  }, []);

  // so a resposta do ultimo pedido entra: uma leitura que comecou antes de uma troca (console, perfil) e
  // chegou depois da releitura nao devolve o valor velho para a tela
  const infoSeq = useRef(0);
  const kitSeq = useRef(0);
  const profSeq = useRef(0);
  const refreshInfo = useCallback(async () => { const n = ++infoSeq.current; const v = await run(api.appInfo); if (v && n === infoSeq.current) setInfo(v); }, [run]);
  /** app_info lido por fora do refreshInfo (consultas por intervalo, troca de pasta): entra na mesma sequencia. */
  const takeInfo = useCallback(async (quiet = true): Promise<AppInfo | undefined> => {
    const n = ++infoSeq.current;
    const v = await run(quiet ? quietApi.appInfo : api.appInfo);
    if (v && n === infoSeq.current) setInfo(v);
    return v;
  }, [run]);
  const refreshKit = useCallback(async (quiet = false) => {
    const n = ++kitSeq.current;
    const v = await run(quiet ? quietApi.kitStatus : api.kitStatus);
    if (v && n === kitSeq.current) { setKit(v); return true; }
    return false;
  }, [run]);
  // lista "unread" (Profiles\*.json sem o status do kit, available falso em todos): nunca entra no store.
  // Uma lista boa ja lida fica no lugar; sem ela `profiles` fica nulo (as telas mostram carregando) e o
  // motivo vai para `profilesUnread`. Rele kit e perfis (quieto) a cada 2 s, ate 6 vezes.
  const [profilesUnread, setProfilesUnread] = useState<{ why: string; stuck: boolean } | null>(null);
  const profTries = useRef(0);
  const profTimer = useRef<number | undefined>(undefined);
  const refreshProfilesRef = useRef<(quiet?: boolean) => Promise<void>>(async () => undefined);
  const refreshKitRef = useRef(refreshKit);
  refreshKitRef.current = refreshKit;
  const profilesRef = useRef(profiles);
  profilesRef.current = profiles;
  const refreshProfiles = useCallback(async (quiet = false) => {
    const n = ++profSeq.current;
    const v = await run(quiet ? quietApi.listProfiles : api.listProfiles);
    if (!v || n !== profSeq.current) return;
    window.clearTimeout(profTimer.current);
    const bad = v.find((p) => p.unread);
    if (!bad) { profTries.current = 0; setProfilesUnread(null); setProfiles(v); return; }
    const why = (bad.blocked_reason ?? "").replace(/^estado do kit indisponivel:\s*/i, "").replace(/^o kit nao listou os perfis$/i, "");
    // lista boa no store (sempre lida: unread nunca entra): fica, e nada de "carregando" depois de uma acao
    if (profilesRef.current?.length) { profTries.current = 0; setProfilesUnread(null); return; }
    setProfiles(null);
    const more = profTries.current < 6;
    setProfilesUnread({ why, stuck: !more });
    if (more) {
      profTries.current++;
      profTimer.current = window.setTimeout(() => {
        void (async () => { await refreshKitRef.current(true); await refreshProfilesRef.current(true); })();
      }, 2000);
    }
  }, [run]);
  refreshProfilesRef.current = refreshProfiles;
  const retryProfiles = useCallback(() => {
    profTries.current = 0;
    setProfilesUnread((u) => (u ? { ...u, stuck: false } : u));
    void (async () => { await refreshKit(); await refreshProfiles(); })();
  }, [refreshKit, refreshProfiles]);
  // a lista de sessoes nao depende da pasta do jogo; sem conseguir ler, a tela mostra o vazio (nunca esqueleto eterno)
  const refreshSessions = useCallback(async () => { const v = await run(api.listSessions); setSessions((cur) => v ?? cur ?? []); }, [run]);
  const refreshPrefs = useCallback(async () => { const v = await run(api.getPrefs); if (v) { setPrefs(v); prefsRef.current = v; } }, [run]);
  const refreshRebuild = useCallback(async () => { const v = await run(quietApi.rebuildInfo); if (v) setRebuild(v); }, [run]);

  const runRebuild = useCallback(async () => {
    setRebuilding(true);
    setRebuildResult(null);
    setInfo((i) => (i ? { ...i, rebuilding: true } : i));
    const r = await run(api.rebuildNative);
    setRebuilding(false);
    if (r) setRebuildResult(r);
    const [, rb] = await Promise.all([takeInfo(false), run(api.rebuildInfo)]);
    if (rb) setRebuild(rb);
  }, [run, takeInfo]);

  const checkUpdate = useCallback(async () => {
    const u = await run(quietApi.checkUpdate);
    if (u) setUpdate(u);
  }, [run]);

  const checkMods = useCallback(async (force = false) => {
    const c = await run(() => quietApi.modsCatalog(force));
    if (c) setModUpdates(c.updates);
  }, [run]);

  /** Grava um pedaco das preferencias: em fila, sempre sobre o ultimo estado conhecido. */
  const writePrefs = useCallback((patch: Partial<Prefs>): Promise<void> => {
    const next = prefsChain.current.then(async () => {
      const p = prefsRef.current;
      if (!p) return;
      const merged = { ...p, ...patch };
      // otimista: a proxima chamada ja parte deste valor
      prefsRef.current = merged;
      const np = await run(() => api.setPrefs(merged));
      if (np) { prefsRef.current = np; setPrefs(np); }
      else { prefsRef.current = p; setPrefs(p); }
    });
    prefsChain.current = next.catch(() => undefined);
    return next;
  }, [run]);

  const setLang = useCallback((l: Lang) => {
    setLangState(l);
    localStorage.setItem(LANG_KEY, l);
    if (prefsRef.current && prefsRef.current.lang !== l) void writePrefs({ lang: l });
  }, [writePrefs]);

  const afterLarpChanged = useCallback(async () => {
    // pasta nova sem o kit: kit_status daria toast de erro e o estado do kit da pasta antiga ficaria na tela
    const kitPart = (async () => {
      const i = await takeInfo(false);
      if (i?.kit_found) { profSeq.current++; window.clearTimeout(profTimer.current); setProfilesUnread(null); setProfiles(null); await Promise.all([refreshKit(), refreshProfiles()]); }
      else if (i) { kitSeq.current++; profSeq.current++; window.clearTimeout(profTimer.current); setProfilesUnread(null); setKit(null); setProfiles(null); }
    })();
    await Promise.all([kitPart, refreshSessions(), refreshRebuild(), refreshPrefs(), checkUpdate()]);
  }, [takeInfo, refreshKit, refreshProfiles, refreshSessions, refreshRebuild, refreshPrefs, checkUpdate]);

  const openOnboarding = useCallback(() => setOnboardingOpen(true), []);
  const finishOnboarding = useCallback(async () => {
    localStorage.setItem(ONBOARD_KEY, "1");
    setOnboardingOpen(false);
    // o unico caminho que marca o assistente como feito (set_prefs guarda o valor do disco);
    // le de novo junto: o assistente pode ter trocado o idioma
    const p = (await run(api.finishOnboarding)) ?? (await run(api.getPrefs)) ?? prefsRef.current;
    if (p) { setPrefs(p); prefsRef.current = p; }
    // o assistente pode ter apontado a pasta do LARP: versao instalada, sessoes e build mudam
    await afterLarpChanged();
  }, [run, afterLarpChanged]);

  const savePrefs = useCallback((patch: Partial<Prefs>) => writePrefs(patch), [writePrefs]);

  const play = useCallback(async (mode: PlayMode, noMods?: boolean, bench?: boolean) => {
    setSplash(mode);
    setCapture([]);
    const r = await run(() => api.play(mode, noMods, bench));
    // programas de captura abertos: so um aviso, o jogo ja esta abrindo
    if (r?.capture?.length) setCapture(r.capture);
    if (!r) setSplash(null);
  }, [run]);

  const quietCapture = useCallback(async (id: CaptureId) => {
    const p = await run(() => api.captureQuiet(id));
    if (p) { setPrefs(p); prefsRef.current = p; }
    setCapture((c) => c.filter((x) => x !== id));
  }, [run]);

  // carga inicial + eventos
  useEffect(() => {
    void (async () => {
      const [i, p] = await Promise.all([run(api.appInfo), run(api.getPrefs)]);
      if (i) { setInfo(i); if (i.game_running) setGame({ ...idleGame, running: true }); }
      // as sessoes ficam na pasta de dados do launcher: le sempre (sem pasta do jogo a lista so vem vazia)
      void refreshSessions();
      // a ultima sessao nao terminou bem (o PC desligou ou travou com o jogo aberto): o cartao do erro
      if (i && !i.game_running) {
        void api.crashUnfinished().then((c) => { if (c) setCrash((old) => old ?? c); }).catch(() => { /* segundo plano */ });
      }
      if (i?.kit_found) {
        void refreshKit();
        void refreshProfiles();
        void refreshRebuild();
        // o LARP (atualizador, reparo) trocou o larp.exe onde estava a build do ShieldSix: volta se a
        // pasta segue na mesma versao. Aviso calmo, so quando algo foi feito.
        if (!i.game_running) {
          void api.nativeHeal().then((h) => {
            if (!h) return;
            const d = DICTS[langRef.current];
            if (h.outcome === "fail") toast(humanizeKit(optLabelsIn((h.note ?? h.output.split(/\r?\n/).filter((l) => l.trim()).pop() ?? "").trim(), langRef.current), d.tech.caps as Record<string, string>, d.kitText), "warn");
            else toast(d.toast.nativeHealed, "ok");
            void refreshKit(true);
            void refreshProfiles(true);
            void refreshInfo();
          }).catch(() => { /* segundo plano: sem toast */ });
        }
      }
      if (p) {
        setPrefs(p);
        prefsRef.current = p;
        if (p.lang !== langRef.current) { setLangState(p.lang); localStorage.setItem(LANG_KEY, p.lang); }
        // primeira execucao (ou LARP nao encontrado): abre o assistente; nunca com o jogo aberto nem no teste do PDF
        syncOnboardFlag(p);
        const seen = onboardingSeen(p, localStorage.getItem(ONBOARD_KEY));
        if (i && !i.game_running && (!seen || !i.larp_found) && !(await run(api.pdfSelftest))) setOnboardingOpen(true);
        // o LARP da pasta e as builds nativas do kit: leitura local, sempre
        const u = await run(quietApi.checkUpdate);
        if (u) setUpdate(u);
        if (p.check_updates) void checkMods();
      }
    })();

    const offs = [
      on("kit-output", (e) => setKitLog((l) => [...l.slice(-(KITLOG_MAX - 1)), e])),
      on("game-state", (g) => {
        setGame(g);
        setInfo((i) => (i ? { ...i, game_running: g.running } : i));
        if (g.running) {
          setLive([]);
          // a sessao do Jogar anterior deixa de ser "a ultima": Desempenho espera a que este Jogar gravar
          setLastExit(null);
          // um Jogar novo: o cartao do erro anterior sai (o relatorio continua na pasta)
          setCrash((c) => (c?.kind === "headless" ? c : null));
          setNotice(null);
          window.setTimeout(() => setSplash(null), 1800);
        } else {
          setSplash(null);
        }
      }),
      on("perf-sample", (s) => setLive((l) => [...l.slice(-(LIVE_MAX - 1)), s])),
      // a build foi posta (ou conferida) no inicio: a migracao pode ter mudado as preferencias depois
      // da carga inicial (pasta nova, onboarded falso com a pasta antiga guardada): rele e reabre o assistente
      on("dist-synced", () => {
        kitFilesChanged();
        void (async () => {
          const [p, i] = await Promise.all([run(api.getPrefs), takeInfo()]);
          if (i) {
            if (i.kit_found) { void refreshKit(true); void refreshProfiles(true); }
          }
          if (!p) return;
          setPrefs(p);
          prefsRef.current = p;
          syncOnboardFlag(p);
          if (i && !i.game_running && !onboardingSeen(p, localStorage.getItem(ONBOARD_KEY)) && !(await run(api.pdfSelftest))) setOnboardingOpen(true);
        })();
      }),
      on("game-crash", (c) => setCrash(c)),
      // voltou da bandeja quando o jogo fechou (inclusive um jogo aberto fora do launcher): sempre no Inicio
      on("show-home", () => setTab("home")),
      on("crash-report", (r) => setCrashReport(r)),
      on("game-exit", (x) => {
        setGame(idleGame);
        // o launcher reaparece no Inicio, onde ficam o resultado da sessao e os avisos
        setTab("home");
        setLastExit(x.session_id);
        void refreshSessions();
        void refreshInfo();
        // o play.log novo diz o heap em uso: o pedido deixa de ser pendente
        setHeapPending(null);
        // releitura automatica: sem toast vermelho se o status do kit falhar agora
        void refreshKit(true);
        if (x.error) {
          // o jogo nem abriu: a primeira linha e o resumo (o detalhe vai para a saida do kit)
          const d = DICTS[langRef.current];
          const first = x.error.split(/\r?\n/).find((l) => l.trim()) ?? x.error;
          toast(humanizeKit(optLabelsIn(first.trim(), langRef.current), d.tech.caps as Record<string, string>, d.kitText), "error");
        } else if (x.early) {
          // fechou ao abrir (menos de 20 s, sem janela): o motivo no Inicio, nao o "Sessao gravada"
          const early = x.early;
          setNotice({ kind: "early", text: (dd) => earlyExitText(early, dd), pick: !!early.problem });
        } else if (x.session_id) toast(DICTS[langRef.current].toast.newSession, "ok");
      }),
    ];
    return () => offs.forEach((f) => f());
  }, []);

  // jogo aberto por fora do launcher: nao ha evento game-state; consulta ate ele fechar. Vale tambem para um
  // app_info qualquer que disse "rodando" sem evento (antes so a carga inicial ligava a consulta, e um
  // "rodando" lido depois ficava na tela ate outra tela reler o app_info)
  const outsideGame = (game.running && game.started_at === null) || (!game.running && !!info?.game_running);
  useEffect(() => {
    if (!outsideGame) return;
    const iv = window.setInterval(() => {
      void takeInfo().then((i) => {
        if (!i) return;
        // so o estado sem evento sai daqui: um Jogar deste launcher (started_at) segue pelos eventos
        if (!i.game_running) setGame((g) => (g.started_at === null ? idleGame : g));
      });
    }, 3000);
    return () => window.clearInterval(iv);
  }, [outsideGame, takeInfo]);

  // checa atualizacao a cada 6 h quando a preferencia esta ligada
  useEffect(() => {
    if (!prefs?.check_updates) return;
    const iv = window.setInterval(() => { void checkUpdate(); void checkMods(); }, SIX_HOURS);
    return () => window.clearInterval(iv);
  }, [prefs?.check_updates, checkUpdate, checkMods]);

  const rebuilding = rebuildingLocal || !!info?.rebuilding;
  const kitBusy = ops > 0 || !!info?.kit_busy;
  // ocupado por fora desta tela (sincronia de cofre, outra janela): consulta ate liberar
  useEffect(() => {
    if (!info?.kit_busy) return;
    const iv = window.setInterval(() => { void takeInfo(); }, 3000);
    return () => window.clearInterval(iv);
  }, [info?.kit_busy, takeInfo]);
  // o kit ja le o valor pedido no play.log: nada mais pendente
  useEffect(() => { if (heapPending !== null && kit?.heap_mb === heapPending) setHeapPending(null); }, [kit?.heap_mb, heapPending, setHeapPending]);
  const value = useMemo<Store>(() => ({
    tab, setTab, lang, setLang, info, prefs, kit, profiles, sessions, update, game, splash, hideSplash: () => setSplash(null), toasts, toast, dismissToast,
    run, refreshInfo, refreshKit, refreshProfiles, profilesUnread, retryProfiles, refreshSessions, refreshPrefs, checkUpdate, setUpdate, modUpdates, setModUpdates, checkMods, savePrefs, play, lastExitSession, crash, dismissCrash, capture, dismissCapture, quietCapture, crashReport, notice, dismissNotice, pickGameDir,
    rebuild, refreshRebuild, rebuilding, rebuildResult, runRebuild, kitBusy, track, heapPending, setHeapPending,
    onboardingOpen, setOnboardingOpen, openOnboarding, finishOnboarding, afterLarpChanged, kitAsk, setKitAsk, kitReapply, setKitReapply,
  }), [kitAsk, kitReapply, afterLarpChanged, kitBusy, track, heapPending, setHeapPending, refreshPrefs, tab, lang, setLang, info, prefs, kit, profiles, sessions, update, game, splash, toasts, toast,
    dismissToast, run, refreshInfo, refreshKit, refreshProfiles, profilesUnread, retryProfiles, refreshSessions, checkUpdate, modUpdates, checkMods, savePrefs, play, lastExitSession, crash, dismissCrash, capture, dismissCapture, quietCapture, crashReport, notice, dismissNotice, pickGameDir,
    rebuild, refreshRebuild, rebuilding, rebuildResult, runRebuild, onboardingOpen, openOnboarding, finishOnboarding]);

  const clearKitLog = useCallback(() => setKitLog([]), []);
  const liveValue = useMemo<LiveStore>(() => ({ live, kitLog, clearKitLog }), [live, kitLog, clearKitLog]);

  return <Ctx.Provider value={value}><LiveCtx.Provider value={liveValue}>{children}</LiveCtx.Provider></Ctx.Provider>;
}

/** Amostras ao vivo e saida do kit (contexto proprio, ver LiveCtx). */
export function useLive(): LiveStore {
  const s = useContext(LiveCtx);
  if (!s) throw new Error("useLive fora do StoreProvider");
  return s;
}

export function useStore(): Store {
  const s = useContext(Ctx);
  if (!s) throw new Error("useStore fora do StoreProvider");
  return s;
}
