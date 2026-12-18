import { tauriBackend } from "./tauri";
import type {
  Args, Backend, CaptureId, CommandName, EventMap, EventName, ExportExt, FeedbackIn, HeapMb, KitAction, OptChange, PathWhich, PlayMode, Prefs, Ret, RtMode, Session, StreamBudget, ConsoleChoice, ScreenUpscaler, TweakName,
} from "./types";

export * from "./types";

/** Sem __TAURI_INTERNALS__ = navegador comum (npm run dev): usa o mock com dados reais desta maquina. */
export const IS_TAURI = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const backendP: Promise<Backend> = IS_TAURI
  ? Promise.resolve(tauriBackend)
  : import("./mock").then((m) => m.mockBackend);

export const backendKind: Backend["kind"] = IS_TAURI ? "tauri" : "mock";

// ---------- erros: todo erro de comando vai para o toast ----------
export type ApiError = { cmd: string; message: string };
type ErrorSink = (e: ApiError) => void;
let sink: ErrorSink = (e) => console.error(`[api] ${e.cmd}: ${e.message}`);
export function setErrorSink(fn: ErrorSink) { sink = fn; }

export function errorText(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  try { return JSON.stringify(e); } catch { return String(e); }
}

/** quiet: checagem em segundo plano (rede, offline, limite do GitHub, 404). O erro vai so para o
 *  console, nunca para o toast vermelho; a tela mostra o estado calmo (stale/error do retorno). */
async function call<K extends CommandName>(cmd: K, args: Args<K>, quiet = false): Promise<Ret<K>> {
  const b = await backendP;
  try {
    return await b.call(cmd, args);
  } catch (e) {
    if (quiet) console.warn(`[api] ${cmd} (segundo plano): ${errorText(e)}`);
    else sink({ cmd, message: errorText(e) });
    throw e;
  }
}

const none = {} as Record<string, never>;

/** Checagens em segundo plano: falha silenciosa (sem toast). Rejeitam do mesmo jeito. */
export const quietApi = {
  checkUpdate: () => call("check_update", none, true),
  launcherUpdateCheck: () => call("launcher_update_check", none, true),
  modsCatalog: (force: boolean) => call("mods_catalog", { force }, true),
  rebuildInfo: () => call("rebuild_info", none, true),
  /** aviso de memoria da Home: falha silenciosa (nunca toast) */
  memoryCheck: () => call("memory_check", none, true),
  /** leituras de tela (Tecnologias, Mods, Log): sem pasta ou sem dados e estado normal, a tela mostra o vazio */
  optionsStatus: () => call("options_status", none, true),
  hwRecommend: () => call("hw_recommend", none, true),
  /** linha "kit ainda nao se preparou" de Tecnologias: falha so no console */
  distStatus: () => call("dist_status", none, true),
  /** kit do launcher na aba Mods sem kit: sem toast */
  kitBundleInfo: () => call("kit_bundle_info", none, true),
  /** controles ligados agora (atalhos dos mods no tipo do controle): sem toast */
  padsNow: () => call("pads_now", none, true),
  /** wallpapers do jogador: o erro (codigo wallpaper:*) e traduzido pela tela, nunca toast cru */
  wallpaperList: () => call("wallpaper_list", none, true),
  wallpaperAdd: (path: string) => call("wallpaper_add", { path }, true),
  wallpaperRemove: (name: string) => call("wallpaper_remove", { name }, true),
  wallpaperData: (name: string) => call("wallpaper_data", { name }, true),
  /** relatorios ao time (Sobre, assistente, botao de feedback): sem toast */
  reportInfo: () => call("report_info", none, true),
  /** feedback: o modal mostra o erro com as palavras dele (sem internet, espere, recusado), nunca o toast vermelho */
  feedbackSend: (input: FeedbackIn) => call("feedback_send", { input }, true),
  /** release do autor do Lafy (card do Lafy): sem toast */
  lafyUpstream: (force: boolean) => call("lafy_upstream", { force }, true),
  modsList: () => call("mods_list", none, true),
  /** releituras automaticas (fim do jogo, build posta, tentativas do assistente): sem toast a cada falha */
  kitStatus: () => call("kit_status", none, true),
  listProfiles: () => call("list_profiles", none, true),
  appInfo: () => call("app_info", none, true),
  /** Desfazer RECOMENDADAS: "nada para desfazer" num item e estado normal (a tela decide o aviso) */
  optionsReset: (ids: string[], mode: "default" | "previous") => call("options_reset", { ids, mode }, true),
  optionsApply: (changes: OptChange[]) => call("options_apply", { changes }, true),
  readLog: (lines: number) => call("read_log", { lines }, true),
};

/** Wrappers tipados por comando do contrato. Rejeitam com o erro (ja mostrado no toast). */
export const api = {
  appInfo: () => call("app_info", none),
  setLarpDir: (path: string) => call("set_larp_dir", { path }),
  getPrefs: () => call("get_prefs", none),
  setPrefs: (prefs: Prefs) => call("set_prefs", { prefs }),
  finishOnboarding: () => call("finish_onboarding", none),
  kitStatus: () => call("kit_status", none),
  listProfiles: () => call("list_profiles", none),
  applyProfile: (id: string, replaceOptiscaler = false) => call("apply_profile", { id, replaceOptiscaler }),
  kitAction: (action: KitAction) => call("kit_action", { action }),
  kitTweak: (name: TweakName, on: boolean) => call("kit_tweak", { name, on }),
  kitStreamBudget: (value: StreamBudget) => call("kit_stream_budget", { value }),
  kitConsole: (value: ConsoleChoice) => call("kit_console", { value }),
  nativeAvailable: () => call("native_available", none, true),
  nativeInstallApply: (id: string) => call("native_install_apply", { id }),
  nativeHeal: () => call("native_heal", none, true),
  setHeap: (mb: HeapMb) => call("set_heap", { mb }),
  heapRead: () => call("heap_read", none),
  mySetup: () => call("my_setup", none),
  displayInfo: () => call("display_info", none, true),
  onboardScreenApply: (resolution: string | null, frameRate: string | null, upscaler: ScreenUpscaler | null) =>
    call("onboard_screen_apply", { resolution, frameRate, upscaler }),
  pcsetupStatus: () => call("pcsetup_status", none),
  pcsetupFix: (fix: string) => call("pcsetup_fix", { fix }),
  pcsetupUndo: (fix: string) => call("pcsetup_undo", { fix }),
  runtimesStatus: () => call("runtimes_status", none),
  runtimesInstall: (ids: string[]) => call("runtimes_install", { ids }),
  componentsStatus: () => call("components_status", none),
  padsdlStatus: () => call("padsdl_status", none, true),
  padDetect: () => call("pad_detect", none),
  padsdlSet: (on: boolean) => call("padsdl_set", { on }),
  hwRecommend: () => call("hw_recommend", none),
  componentsOpen: (folder: string) => call("components_open", { folder }),
  optionsStatus: () => call("options_status", none),
  optionsSet: (id: string, value: string) => call("options_set", { id, value }),
  rtSetMode: (mode: RtMode) => call("rt_set_mode", { mode }),
  autotuneStatus: () => call("autotune_status", none, true),
  autotuneSetEnabled: (on: boolean) => call("autotune_set_enabled", { on }),
  autotuneUndo: () => call("autotune_undo", none),
  optionsReset: (ids: string[], mode: "default" | "previous") => call("options_reset", { ids, mode }),
  optionsApply: (changes: OptChange[]) => call("options_apply", { changes }),
  /** Geracao de quadros (tecnologia + multiplicador) num lote so, montado pelo backend (options.rs fg_changes). */
  optionsSetFrameGeneration: (tech: string, mult: string | null) => call("options_set_frame_generation", { tech, mult }),
  componentsRestorePlan: (paths: string[]) => call("components_restore_plan", { paths }),
  componentsRestore: (paths: string[]) => call("components_restore", { paths }),
  componentsUndo: (id: string) => call("components_undo", { id }),
  componentsUpstream: () => call("components_upstream", none, true),
  componentsUpdate: (pkg: string, release: string) => call("components_update", { package: pkg, release }),
  kitBundleInfo: () => call("kit_bundle_info", none),
  zipLogs: () => call("zip_logs", none),
  shaderCacheInfo: () => call("shader_cache_info", none),
  shaderCacheClear: () => call("shader_cache_clear", none),
  shaderPrepare: () => call("shader_prepare", none),
  autoprepStatus: () => call("autoprep_status", none, true),
  autoprepStart: () => call("autoprep_start", none),
  autoprepCancel: () => call("autoprep_cancel", none),
  autoprepDismiss: () => call("autoprep_dismiss", none, true),
  autoprepSetEnabled: (on: boolean) => call("autoprep_set_enabled", { on }),
  savesStatus: () => call("saves_status", none),
  savesRestore: (id: string) => call("saves_restore", { id }),
  savesOpen: (id: string | null = null) => call("saves_open", { id }),
  savesImportPlan: (path: string) => call("saves_import_plan", { path }),
  savesImportApply: (path: string) => call("saves_import_apply", { path }),
  savesImportUndo: () => call("saves_import_undo", none),
  savesImportLast: () => call("saves_import_last", none, true),
  crashReportText: (id: string) => call("crash_report_text", { id }),
  crashReportOpen: (id: string) => call("crash_report_open", { id }),
  crashUnfinished: () => call("crash_unfinished", none, true),
  crashRepair: () => call("crash_repair", none),
  kitInstall: (zip: string | null, setup: boolean) => call("kit_install", { zip, setup }),
  /** noMods: "Abrir uma vez sem mods" (cartao de erro), so nesta abertura; bench: "Teste de desempenho" */
  play: (mode: PlayMode, noMods?: boolean, bench?: boolean) => call("play", bench ? { mode, bench } : noMods ? { mode, noMods } : { mode }),
  benchReport: (ids: string[]) => call("bench_report", { ids }),
  /** "Nao avisar de novo" do aviso de programas de captura no Jogar */
  captureQuiet: (id: CaptureId) => call("capture_quiet", { id }),
  /** "Nao avisar para este driver" (PC Setup, driver AMD/Intel antigo) */
  driverQuiet: (version: string) => call("driver_quiet", { version }),
  listSessions: () => call("list_sessions", none),
  getSession: (id: string) => call("get_session", { id }),
  abtestCompare: (a: string, b: string) => call("abtest_compare", { a, b }),
  abtestPlan: () => call("abtest_plan", none, true),
  abtestPlanStart: (a: string | null) => call("abtest_plan_start", { a }),
  abtestPlanClear: () => call("abtest_plan_clear", none),
  importSessions: () => call("import_sessions", none),
  renameSession: (id: string, label: string) => call("rename_session", { id, label }),
  readLog: (lines: number) => call("read_log", { lines }),
  openPath: (which: PathWhich) => call("open_path", { which }),
  openUrl: (url: string) => call("open_url", { url }),
  openDefenderSettings: () => call("open_defender_settings", none),
  quitApp: () => call("quit_app", none),
  exportPdf: (path: string) => call("export_pdf", { path }),
  exportMd: (id: string, path: string, live: Session | null) => call("export_md", { id, path, live }),
  exportLog: (path: string) => call("export_log", { path }),
  openFile: (path: string) => call("open_file", { path }),
  pdfSelftest: () => call("pdf_selftest", none),
  checkUpdate: () => call("check_update", none),
  nativeNotes: (folder: string) => call("native_notes", { folder }),
  launcherUpdateCheck: () => call("launcher_update_check", none),
  launcherUpdateInstall: () => call("launcher_update_install", none),
  rebuildInfo: () => call("rebuild_info", none),
  rebuildNative: () => call("rebuild_native", none),
  distStatus: () => call("dist_status", none),
  distRetry: () => call("dist_retry", none),
  distMoveCache: (dest: string | null) => call("dist_move_cache", { dest }),
  distImportCache: (from: string) => call("dist_import_cache", { from }),
  pkgStatus: () => call("pkg_status", none),
  pkgInstall: (ids: string[]) => call("pkg_install", { ids }),
  pkgProgress: () => call("pkg_progress", none, true),
  savesImportCandidates: () => call("saves_import_candidates", none, true),
  vaultStatus: () => call("vault_status", none),
  vaultSync: () => call("vault_sync", none),
  vaultRestore: () => call("vault_restore", none),
  vaultApplySettings: (keys: string[]) => call("vault_apply_settings", { keys }),
  detectLarp: () => call("detect_larp", none),
  detectGame: () => call("detect_game", none),
  gameDirStatus: () => call("game_dir_status", none),
  checkGameDir: (path: string) => call("check_game_dir", { path }),
  setGameDir: (path: string) => call("set_game_dir", { path }),
  modsList: () => call("mods_list", none),
  modsInstall: (id: string) => call("mods_install", { id }),
  modsRemove: (id: string) => call("mods_remove", { id }),
  modsOpenLicenses: (id: string) => call("mods_open_licenses", { id }),
  modsCatalog: (force: boolean) => call("mods_catalog", { force }),
  modsUpdate: (id: string) => call("mods_update", { id }),
  lafyInstallerOpen: () => call("lafy_installer_open", none),
  modsRollback: (id: string) => call("mods_rollback", { id }),
  async pickFolder(title: string): Promise<string | null> {
    const b = await backendP;
    try {
      return await b.pickFolder(title);
    } catch (e) {
      sink({ cmd: "dialog.open", message: errorText(e) });
      throw e;
    }
  },
  async pickFile(title: string, filterName: string, extensions: string[]): Promise<string | null> {
    const b = await backendP;
    try {
      return await b.pickFile(title, filterName, extensions);
    } catch (e) {
      sink({ cmd: "dialog.open", message: errorText(e) });
      throw e;
    }
  },
  async pickSave(title: string, defaultPath: string, ext: ExportExt): Promise<string | null> {
    const b = await backendP;
    try {
      return await b.pickSave(title, defaultPath, ext);
    } catch (e) {
      sink({ cmd: "dialog.save", message: errorText(e) });
      throw e;
    }
  },
};

/** Assina um evento do backend. Devolve a funcao que cancela. */
export function on<E extends EventName>(name: E, cb: (payload: EventMap[E]) => void): () => void {
  let un: (() => void) | null = null;
  let dead = false;
  backendP
    .then((b) => b.listen(name, cb))
    .then((f) => { if (dead) f(); else un = f; })
    .catch((e: unknown) => sink({ cmd: `listen ${name}`, message: errorText(e) }));
  return () => { dead = true; if (un) un(); };
}
