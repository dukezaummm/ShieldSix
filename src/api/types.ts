// Tipos do contrato entre a tela e o backend (comandos Tauri). Fonte unica: quem mudar um formato muda aqui e no serde do modulo.

export type Lang = "pt" | "en";

import type { PcFixResult, PcSetup } from "./pcsetup";
export type { PcChange, PcFix, PcFixResult, PcRow, PcRowId, PcSetup, PcStatus } from "./pcsetup";
import type { RuntimeOutcome, RuntimesInstallReport, RuntimesStatus } from "./runtimes";
export type * from "./runtimes";
import type { CompPlan, CompRestoreReport, ComponentsStatus } from "./components";
export type * from "./components";
import type { CrashBrief, HomeMem, ImportDone, ImportLast, ImportPlan, SaveBackup, SavesStatus } from "./saves";
export type * from "./saves";

export type AppInfo = {
  version: string;
  larp_dir: string | null;
  kit_dir: string | null;
  larp_found: boolean;
  kit_found: boolean;
  game_running: boolean;
  rebuilding: boolean;
  /** acao do kit, instalacao ou volta de versao em andamento (jogar fica bloqueado) */
  kit_busy: boolean;
  gpu: string;
  vram_gb: number | null;
  /** fabricante pelo vendor id PCI (DXGI): 0x10DE nvidia, 0x1002 amd, 0x8086 intel; "" sem placa lida */
  gpu_vendor: GpuVendor | "";
  gpu_vendor_id: number | null;
  vram_mb: number | null;
  /** placa integrada (memoria compartilhada): sem geracao de quadros recomendada */
  gpu_integrated: boolean;
  /** todas as placas de verdade (nome, em ordem, sem repetir): o par do notebook ou a integrada do processador */
  gpus?: string[];
  cpu: string;
  threads: number;
  /** nucleos fisicos (0 quando o Windows nao disse) */
  cores: number;
  ram_gb: number;
  /** a build em bin\larp.exe pelo SHA-256 (oficial, nativa ou personalizada); null sem pasta do LARP */
  build?: BuildIdentity | null;
};

/** official/native pelo hash conhecido; unknown = hash que ninguem conhece (feita a mao, fork); missing = larp.exe ilegivel */
export type BuildKind = "official" | "native" | "unknown" | "missing";
/** A build do larp.exe pelo SHA-256 (nunca pelo BUILD.txt). */
export type BuildIdentity = {
  kind: BuildKind;
  sha256: string | null;
  /** 8 primeiros caracteres do SHA-256 */
  short: string | null;
  /** oficial: a versao; nativa: a versao oficial de base; null na personalizada */
  version: string | null;
  variant: string | null;
  stage: string | null;
  /** o que a etapa nativa traz ("XeSS-FG + XeLL") */
  features: string | null;
  /** nativa reconhecida por acceptedSha256 (build anterior da mesma fonte) */
  accepted: boolean;
  /** a versao que o BUILD.txt diz */
  build_txt: string | null;
  /** em portugues, para registros */
  label: string;
};

export type GpuVendor = "nvidia" | "amd" | "intel" | "other";
/** A placa como o kit leu (duke.ps1 status -Json, campo gpu). */
export type KitGpu = {
  vendor: string | null; name: string | null; vram_mb: number | null;
  /** versao do driver NVIDIA, quando o kit leu */
  driver?: string | null;
  /** agendamento de GPU acelerado por hardware: on, off ou unknown */
  hags?: string | null;
};
/** Pecas de terceiros e do LARP que os perfis com Streamline pedem (status -Json, campo parts). */
export type KitParts = {
  mfg_unlocker?: { present: boolean; version: string | null; sha256: string | null; source: string | null } | null;
  streamline?: { ok: boolean; problems: string[] } | null;
};

export type Prefs = {
  lang: Lang;
  close_on_play: boolean;
  live_monitor: boolean;
  larp_dir: string | null;
  check_updates: boolean;
  vault_dir: string | null;
  /** assistente de primeira execucao concluido ou pulado */
  onboarded: boolean;
  /** endereco do catalogo de mods (catalog.json no GitHub); null = o padrao do launcher */
  mods_catalog_url?: string | null;
  /** copia os saves antes de cada Jogar (padrao ligado; ausente = ligado) */
  save_backup?: boolean;
  /** pasta do LarpCity que um ShieldSix antigo usava (so lida: saves e cache) */
  legacy_larp_dir?: string | null;
  /** manda o relatorio de crash ao time sozinho (padrao ligado; ausente = ligado) */
  crash_reports?: boolean;
  /** sobe o processo do jogo para acima do normal quando ele abre (padrao desligado) */
  game_priority?: boolean;
  /** separa os arquivos grandes demais do cache de shaders do driver NVIDIA (padrao ligado; ausente = ligado) */
  dxcache_tidy?: boolean;
  /** "Ray tracing" (rt.rs): auto segue o modo do upscaler, on, off. So o rt_set_mode grava. */
  rt_mode?: RtMode;
  /** programas de captura que o Jogar nao avisa mais (capture.rs). So o capture_quiet grava. */
  capture_quiet?: CaptureId[];
  /** drivers (AMD/Intel, pela versao) cujo aviso de idade foi dispensado. So o driver_quiet grava. */
  driver_quiet?: string[];
};
/** Programas de captura e sobreposicao que o Jogar nomeia (capture.rs PROGRAMS). */
export type CaptureId = "obs" | "rtss" | "tiktok" | "medal";
export type RtMode = "auto" | "on" | "off";

/** Relatorios ao time (report.rs): available = o webhook veio na build (sem ele nao ha botao nem envio). */
export type ReportInfo = { available: boolean; crash_reports: boolean; queued: number };
/** O que houve com o relatorio de um crash: sent (enviado) ou queued (na fila, vai quando houver internet). */
export type CrashReportState = { id: string; state: "sent" | "queued" };
/** Botao de feedback: tipo, mensagem, contato opcional, logs e ate 3 imagens (base64 ou data URL, PNG/JPG). */
export type FeedbackKind = "bug" | "idea" | "other";
export type FeedbackIn = { kind: FeedbackKind; message: string; contact: string | null; include_logs: boolean; images: { data: string }[]; test?: boolean };
/** files = imagens e logs foram junto (false: o servidor recusou e foi so o texto). */
export type FeedbackSent = { files: boolean };

export type CheckLevel = "ok" | "warn" | "fail" | "info";
export type Check = { level: CheckLevel; text: string };

export type KitSettings = {
  upscaler: string | null;
  upscaler_mode: string | null;
  frame_generation: string | null;
  frame_generator: string | null;
  reflex: string | null;
  object_detail_distance: string | null;
};

export type KitStatus = {
  checks: Check[];
  ok: number;
  warn: number;
  fail: number;
  profile: string | null;
  capabilities: Record<string, boolean>;
  native_stage: string | null;
  native_sha256: string | null;
  official_kept: boolean;
  heap_mb: number | null;
  settings: KitSettings;
  menu: KitMenu;
  /** xemfgStandalone do arquivo do MFG Unlocker ("1": XeMFG no lugar do DLSS-G com o Streamline); kits antigos nao dizem */
  xemfg_standalone?: string | null;
  installed_build: string | null;
  /** perfil que o kit recomenda para esta placa, quando o kit diz */
  recommended?: string | null;
  gpu?: KitGpu | null;
  /** OptiScaler: o do kit (perfil 9) e algum instalado por fora; kits antigos nao dizem */
  optiscaler?: KitOpti | null;
  /** heap que o launcher pre-seleciona (1024 ou 2048; null fora da NVIDIA) */
  recommended_heap_mb?: number | null;
  /** avisos do kit sobre o perfil em uso (HAGS, driver), em portugues */
  warnings?: string[];
  parts?: KitParts | null;
  /** o jogo ainda nao rodou nesta pasta (sem data\<id>\settings.ini): os perfis esperam a primeira abertura */
  needs_first_run?: boolean;
  /** ajustes opcionais fora dos perfis (hoje so "desempenho"); kits antigos nao dizem */
  tweaks?: KitTweak[];
  /** stream_budget do options.ini (`options.stream_budget`); kits antigos nao dizem */
  stream_budget?: KitStreamBudget | null;
  /** console com que o jogo abre (`options.console`, duke.ps1 option -Key console); kits antigos nao dizem */
  console?: KitConsole | null;
  /** troca de versao do LARP registrada pelo kit (duke.ps1 versao); kits antigos nao dizem */
  versao?: VersaoActive | null;
  /** a pasta e a da build do ShieldSix (veio com o launcher): sem instalar, voltar ou reconstruir; launchers antigos nao dizem */
  dist?: boolean;
};

/** Os consoles que o launcher oferece (lista fixa, igual a CONSOLES do kit.rs). Series S e o padrao. */
export const CONSOLES = ["series-s", "series-x"] as const;
export type ConsoleChoice = (typeof CONSOLES)[number];

/** Como um inicio como Series X cabe nesta placa (duke.ps1 Get-SeriesXFit). */
export type SeriesXFit = "recommended" | "possible" | "not_recommended" | "blocked" | "unknown";

/** O console como o kit le: series-s salvo se o Series X foi escolhido no launcher (registro do kit, nenhum arquivo do LARP). */
export type KitConsole = {
  current: ConsoleChoice;
  chosen_by_kit: boolean;
  recommended: ConsoleChoice | null;
  series_x_fit: SeriesXFit | null;
  vram_mb: number | null;
  /** orcamento de streaming do proprio jogo neste console: 3977 (S) ou 6236 (X) */
  title_stream_mb: number | null;
  /** escolha do menu F10 (menu_style.ini console =), so leitura */
  menu_console: string | null;
  /** Series X escolhido mas o F10 diz series-s: sem --console o LARP segue o menu */
  menu_overrides: boolean;
};

/** Os valores de stream_budget que o launcher oferece (lista fixa, igual a STREAM_BUDGETS do kit.rs). */
export const STREAM_BUDGETS = ["default", "5000", "4000", "3000", "2500", "2000"] as const;
export type StreamBudget = (typeof STREAM_BUDGETS)[number];

/** stream_budget do options.ini como o kit le: o LARP so abaixa o orcamento do proprio jogo (3977 MB como Series S). */
export type KitStreamBudget = {
  /** "default" ou um numero de MB */
  current: string;
  /** e um dos STREAM_BUDGETS (false: numero posto a mao) */
  valid_choice: boolean;
  recommended: string | null;
  vram_mb: number | null;
  /** console a que os numeros se referem (segue o card Console) */
  console?: ConsoleChoice | null;
  title_own_mb: number | null;
  title_own_mb_series_x: number | null;
  effective_mb: number | null;
  effective_source: "asked" | "auto" | "title" | null;
  /** numero igual ou acima do do jogo: o LARP mantem o do jogo */
  no_effect: boolean;
  chosen_by_kit: boolean;
  previous: string | null;
};

/** Um ajuste opcional do kit (`duke.ps1 tweak`). `on` vem do proprio settings.ini (valores postos a mao contam). */
export type KitTweak = {
  name: string;
  on: boolean;
  /** valores agora, chave por chave (null: sem linha) */
  values: Record<string, string | null>;
  /** valores que o ajuste grava */
  tweak_values: Record<string, string | null>;
  /** o que desligar devolve: o guardado ao ligar, ou o padrao do LARP ("default") */
  previous: Record<string, string | null>;
  /** false: o kit nao guardou nada (valores postos a mao), desligar volta ao padrao do LARP */
  previous_recorded: boolean;
};

export type TweakName = "desempenho";

export type KitOptiFile = { path: string; bytes: number };
export type KitOptiForeign = {
  path: string; name: string; version: string | null; sha256: string | null;
  /** em bin\ com um nome que o larp.exe carrega: roda em todos os perfis */
  active: boolean;
  kind: string;
};
export type KitOpti = {
  /** o perfil que instala e ativa ("9-optiscaler-dlss-xefg") */
  profile: string | null;
  version: string | null;
  license: string | null;
  /** pacote em bin\optiscaler: absent, installed, modified; unavailable quando o kit nao tem */
  package: string;
  /** bin\dxgi.dll e o OptiScaler do kit (por hash) */
  active: boolean;
  /** bin\dxgi.dll: absent, ours, foreign (OptiScaler de fora), unknown (outra DLL) */
  dxgi: string;
  files: KitOptiFile[];
  foreign: KitOptiForeign[];
  /** os arquivos do OptiScaler do usuario guardados no backup do kit enquanto o perfil 9 esta em uso */
  foreign_backup: KitOptiForeign[];
};

export type KitMenu = { mfg_unlocker: string | null; fg_backend: string | null };

export type ProfileTech = {
  upscaler: string | null;
  frame_generator: string | null;
  frame_generation: string | null;
  /** backend de FG que o perfil poe no menu ("streamline" ou "ngx"); kits antigos nao dizem */
  fg_backend?: string | null;
  /** xemfgStandalone que o perfil grava no MFG Unlocker ("1" XeMFG, "0" DLSS-G); kits antigos nao dizem */
  xemfg_standalone?: string | null;
};

export type Profile = {
  id: string;
  name: string;
  notes: string;
  requires: string[];
  available: boolean;
  blocked_reason: string | null;
  active: boolean;
  tech: ProfileTech;
  /** avisos do kit para este perfil neste PC (HAGS desligado, driver antigo), em portugues */
  warnings?: string[];
  /** lido so de Profiles\*.json porque o status do kit nao respondeu: nada se sabe dele ainda */
  unread?: boolean;
};

/** ok = feito; warn = feito com algo pendente (codigos 2 e 3 do duke.ps1); fail = falhou. */
export type Outcome = "ok" | "warn" | "fail";
export type ActionResult = {
  ok: boolean; exit_code: number | null; output: string; outcome: Outcome; note: string | null;
  /** instalacao do LARP: arquivos seus mantidos (o do zip ficou ao lado como .larp-new) */
  kept?: string[];
  /** recusa com texto traduzido pela tela: chave de t.actionCodes ({arg} = code_arg); output fica em PT para o log */
  code?: string | null;
  code_arg?: string | null;
};

export type KitAction = "check" | "update" | "native_install" | "native_remove" | "diag" | "export" | "restore" | "rebuild";
export const KIT_ACTIONS: readonly KitAction[] = ["check", "update", "native_install", "native_remove", "diag", "export", "restore", "rebuild"];

export type HeapMb = 1024 | 2048;

export type TestId = "ryzen-1" | "ryzen-2" | "ryzen-3";
export type PlayMode = { kind: "normal" } | { kind: "test"; test: TestId };

export type Sample = {
  t: number;
  clock: string;
  fps: number;
  ms_frame: number;
  prep_ms: number;
  draws: number;
  busy_pct: number;
  present_median_ms: number | null;
  present_p99_ms: number | null;
  present_longest_ms: number | null;
  present_frames: number | null;
  sleep_ms: number | null;
  vram_mb: number | null;
  out_fps: number | null;
};

/** Teste de desempenho (bench.rs): numeros de um trecho ou da partida toda. */
export type BenchMetrics = {
  /** quadros contados (null: pelas janelas de 5 s, sem marcas) */
  frames: number | null;
  seconds: number;
  fps: number;
  p99_ms: number;
  p99_worst_ms: number;
  worst_ms: number;
  h50: number;
  h100: number;
  vram_peak_mb: number;
  vram_median_mb: number;
  exact: boolean;
};
export type BenchReport = { id: string; parts: { n: number; m: BenchMetrics }[]; overall: BenchMetrics | null; marked: boolean };

export type SessionSummary = {
  id: string;
  label: string;
  started_at: string;
  duration_s: number;
  /** tempo jogado de verdade (abertura ate o fechamento do jogo), em s; ausente em sessoes antigas */
  played_s?: number | null;
  build: string | null;
  tech: { upscaler: string | null; frame_generator: string | null; recording_threads: number | null };
  fps_avg: number;
  fps_median: number;
  low1_fps: number;
  low01_fps: number;
  out_fps_avg: number | null;
  stutters: number;
  longest_ms: number;
  prep_ms_median: number;
  draws_median: number;
  vram_max_mb: number | null;
  sleep_ms_median: number | null;
  xess_sr: { executed: number; failed: number } | null;
  xefg: { ok: boolean; reason: string | null; per_present: number | null; failed: number } | null;
  xell: { active: boolean; sleep_avg_ms: number | null; reports_ok: boolean | null } | null;
  dstorage: "read" | "emptied" | null;
  notes: string[];
  /** o larp.exe da sessao pelo hash, gravado quando o launcher abriu o jogo; null = sessao antiga ou importada */
  exe_build?: BuildIdentity | null;
  /** qualidade no inicio da sessao (settings.ini + ambiente); ausente/null = resumo antigo ou log sem a linha */
  settings?: QualitySettings | null;
  /** mudancas feitas no menu durante a sessao; t = s desde o 1o quadro no mundo (null: o log nao diz quando) */
  settings_changes?: SettingChange[];
  /** valor que valeu na maior parte do tempo no mundo; null numa chave = mudou sem hora conhecida */
  settings_effective?: QualitySettings | null;
  /** as variaveis de abertura que o jogo disse ter recebido (linha launch do log); ausente = log antigo */
  start_vars?: string[] | null;
};

export type QualityKey = "resolution" | "upscaler" | "upscaler_mode" | "frame_generation" | "reflex" | "object_detail_distance" | "frame_rate" | "texture_detail";
export type QualitySettings = Partial<Record<QualityKey, string | null>>;
export type SettingChange = { key: string; from: string; to: string; t: number | null; clock: string | null };

export type Session = { summary: SessionSummary; samples: Sample[]; stutter_times: number[] };

// ---------- Comparar A/B (abtest.rs) ----------
export type AbWhich = "a" | "b";
export type AbMetric = "fps_avg" | "fps_screen" | "low1" | "low01" | "stutters_pm" | "longest_ms";
export type AbSide = {
  id: string; label: string; started_at: string;
  /** s medidos no mundo */
  duration_s: number;
  world: boolean;
  fps_avg: number | null;
  /** com geracao de quadros: os exibidos; sem: os do proprio jogo */
  fps_screen: number | null;
  generated: boolean;
  low1: number | null; low01: number | null; stutters_pm: number | null; longest_ms: number | null;
  /** os primeiros 60 s ficaram fora das travadas e do maior quadro */
  warmup_out: boolean;
  resolution: string | null;
  build: string | null;
  /** as variaveis de abertura que o jogo recebeu de verdade onde A e B diferem (NOME=valor; NOME= sem ela) */
  vars?: string[];
};
export type AbRow = {
  metric: AbMetric; a: number | null; b: number | null;
  /** B contra A em %, com sinal do valor */
  diff_pct: number | null;
  lower_is_better: boolean;
  better: AbWhich | null;
};
export type AbVerdict = { kind: "faster"; who: AbWhich; pct: number } | { kind: "tie"; pct: number } | { kind: "no_data" };
export type AbWarn =
  | { kind: "short"; side: AbWhich; duration_s: number }
  | { kind: "no_world"; side: AbWhich }
  | { kind: "duration"; ratio: number }
  | { kind: "first_after_update"; side: AbWhich }
  | { kind: "resolution"; a: string; b: string }
  | { kind: "preset"; keys: QualityKey[] }
  | { kind: "changed_during"; side: AbWhich; keys: QualityKey[] }
  | { kind: "build" }
  | { kind: "vars"; keys: string[] }
  | { kind: "vars_same"; keys: string[] };
export type AbComparison = {
  a: AbSide; b: AbSide; rows: AbRow[]; verdict: AbVerdict;
  steadier: AbWhich | null; warnings: AbWarn[]; comparable: boolean;
};
/** "Testar um ajuste": A guardada; a proxima partida com mundo vira B. */
export type AbPlan = { a: string; at: string; b: string | null };


export type RebuildInfo = {
  available: boolean; script: string; tag: string | null;
  needed: boolean; ready: boolean; native_in_place: boolean; running: boolean;
  /** Ferramentas de desenvolvedor fora do PATH (git, cargo): rebuild indisponivel, sem erro. */
  missing_tools: string[];
};
export type RebuildResult = ActionResult & { tag: string | null; work_dir: string | null; conflicts: string | null };

export type VaultSnapshot = {
  taken_at: string; larp_version: string | null; native_stage: string | null; native_sha256: string | null;
  profile: string | null; heap_mb: number | null;
  settings: Record<string, string | null>; menu_style: Record<string, string>;
  options: Record<string, string | null>; unlocker: Record<string, unknown>;
  exe_sha256?: string | null; build_kind?: BuildKind | null;
};
export type VaultStatus = {
  dir: string; source: "prefs" | "exe" | "localappdata"; writable: boolean;
  last_sync: string | null; files: number; bytes: number; larp_dir: string | null;
  snapshot: VaultSnapshot | null; busy: boolean; error: string | null;
};
export type VaultSync = {
  ok: boolean; copied: number; removed: number; unchanged: number; files: number; bytes: number;
  synced_at: string; dir: string; output: string;
};
export type StepStatus = "ok" | "warn" | "fail" | "skip";
export type RestoreStep = { id: string; status: StepStatus; text: string };
export type SettingDiff = { key: string; current: string | null; saved: string };
export type RestoreReport = {
  ok: boolean; larp_dir: string; steps: RestoreStep[]; settings_diff: SettingDiff[];
  heap_saved: number | null; heap_current: number | null;
  profile_applied: string | null; output: string;
};

/** O LARP na pasta (lido localmente: o launcher nao baixa nem instala versoes oficiais; Kit > Versao do LARP faz isso). */
export type UpdateInfo = {
  installed: string | null;
  native_stage: string | null;
  checked_at: string;
  error: string | null;
  /** a build em bin\larp.exe pelo hash */
  build?: BuildIdentity | null;
  /** troca de versao do kit registrada (tag): Kit > Versao do LARP desfaz */
  versao?: string | null;
  /** as builds nativas do Fonte\ do kit (etapa mais nova primeiro), a instalada marcada */
  natives?: NativeNote[];
};

/** Uma build nativa do kit (Fonte\<pasta>\BUILD-NATIVA.json): estado e notas. */
export type NativeNote = {
  folder: string; stage: string; title: string; based_on: string | null; base_version: string | null; for_build: string;
  /** os testes que a build passou, como o manifesto diz */
  tests: string | null;
  installed: boolean;
  has_notes: boolean;
};

// ---------- atualizacao do proprio launcher (tauri-plugin-updater) ----------
export type LauncherRelease = { version: string; notes: string | null; date: string | null };
/** configured=false: endpoint/chave ainda sao os placeholders (nada e procurado, sem erro).
 *  Busca que falhou: error_code "offline" (nao alcancou o servidor) ou "unavailable" (qualquer outra falha);
 *  error_detail e o texto cru do updater, so para o log. error ficou por compatibilidade (o backend manda null). */
export type LauncherUpdate = {
  configured: boolean; current: string; available: LauncherRelease | null; checked_at: string; error: string | null;
  error_code?: "offline" | "unavailable" | null; error_detail?: string | null;
  /** Copia portatil (zip): a versao nova e baixada pela pagina da release, sem instalador. */
  portable: boolean;
};
export type LauncherProgress = { bytes: number; total: number };

export type PathWhich = "larp" | "kit" | "logs" | "sessions" | "docs" | "music" | "game";

// ---------- primeira execucao (assistente) ----------
export type LarpFound = { dir: string; version: string | null; kit_found: boolean; configured: boolean };
export type LarpDetect = { found: LarpFound | null; others: string[]; elapsed_ms: number; timed_out: boolean };
/** exe = game_scarlett_master.exe (obrigatorio); config = MicrosoftGame.config (opcional). */
/**
 * Por que a pasta do jogo nao serve (onboard::verify e status no Rust):
 * bracket ([ ou ] no caminho), exe_missing, exe_cloud (so na nuvem), exe_small (menos de 1 MB),
 * exe_unreadable (nao abre ou nao e programa x64), files_missing (ver GameCheck.missing),
 * launch_unreadable (game-dir.txt num formato que o script nao le), not_set.
 */
export type GameProblem =
  | "bracket" | "exe_missing" | "exe_cloud" | "exe_small" | "exe_unreadable" | "files_missing" | "launch_unreadable" | "not_set";
/** valid = sem problem: o jogo pode abrir desta pasta. */
export type GameCheck = {
  dir: string; exe: boolean; config: boolean; valid: boolean;
  problem: GameProblem | null;
  /** so com problem "files_missing": os arquivos que faltam ("appdata0.rpf, ...") */
  missing: string | null;
};
export type GameDirStatus = {
  larp_dir: string | null; file: string | null; file_exists: boolean; saved: string | null; saved_check: GameCheck | null;
};
/** Sem busca no disco: candidates = a pasta salva quando valida; rejected = a salva quando nao passa (com problem). */
export type GameDetect = { status: GameDirStatus; candidates: GameCheck[]; rejected: GameCheck[]; elapsed_ms: number; timed_out: boolean };
export type GameDirSaved = { status: GameDirStatus; changed: boolean; backup: string | null };

// ---------- mods (pacotes opcionais do kit: DUKE-LARP-XESS\Mods\<id>) ----------
/** not_installed: nenhum arquivo do mod no lugar; installed: todos com o hash do manifesto; modified: algum com outro hash; partial: faltam arquivos. */
export type ModState = "not_installed" | "installed" | "modified" | "partial";
export type ModFileState = "ok" | "missing" | "differs";
export type ModHotkeys = { keyboard: string | null; controller: string | null };
/** Uma linha da tabela de controles do pacote: teclas do teclado e do controle (alternativas). */
export type ModControl = { action: string; keys: string[]; pad: string[] };
/** Caminho relativo a pasta do LARP (ex.: bin/xinput1_4.dll); nunca um caminho do computador. */
export type ModFile = {
  path: string; role: string; origin: string; sha256: string; bytes: number; state: ModFileState; backed_up: boolean;
  /** Outros mods instalados que usam este mesmo arquivo (caminho e SHA-256): ele fica quando este mod sai. */
  shared_with: string[];
  /** Vai para a pasta do LARP (false: licencas e docs, ou o carregador que um larp.exe com carregador proprio nao precisa). */
  installs: boolean; optional: boolean;
};
/** Nunca bloqueia instalar. listed: testado nesta versao; untested: outra versao (aviso ambar); unknown: versao do LARP desconhecida. */
export type ModCompatStatus = "listed" | "untested" | "unknown";
/** ok: a versao do LARP instalada esta na lista; null = versao desconhecida. */
export type ModCompat = {
  /** any: feito para qualquer versao do LARP; tested vazio = ainda nao testado em jogo; game_build = versao do jogo de que depende. */
  any: boolean; larp: string[]; tested: string[]; game_build: string | null;
  notes: string | null; installed: string | null; ok: boolean | null; status: ModCompatStatus;
  /** so na tela: a lista veio com build_custom (larp.exe personalizado), compatibilidade nao verificada nesta build */
  custom?: boolean;
};
/** present: o arquivo em conflito esta na pasta do LARP (instalar e recusado). */
export type ModConflict = { text: string; path: string | null; present: boolean };
export type ModPackage = {
  id: string; title: string; version: string; base: string; license: string; description: string | null;
  origin: { key: string; value: string }[]; hotkeys: ModHotkeys; guide: string[]; controls: ModControl[]; controls_note: string | null; compat: ModCompat; conflicts: ModConflict[];
  state: ModState; files: ModFile[]; package_ok: boolean; package_error: string | null;
  installed_version: string | null; installed_at: string | null; has_licenses: boolean;
  /** Arquivos que a ultima remocao deixou no lugar (mudaram depois da instalacao). */
  left: string[];
  /** larp.exe tem carregador de mods proprio (o opcional bin/xinput1_4.dll nao e instalado); null = desconhecido. */
  builtin_loader: boolean | null;
  /** Entrada do catalogo de mods (ultima leitura), quando ha. */
  remote: ModRemote | null;
  /** Versao guardada pela ultima atualizacao (Mods\<id>.prev-<v>): botao "Voltar para vX". */
  prev_version: string | null;
  /** So no catalogo (ainda nao esta no kit): instalar baixa o pacote. */
  remote_only: boolean;
  /** Rascunho (status DRAFT no manifesto): o motivo. Instala so neste PC; o kit exportado o deixa de fora. null = pacote pronto. */
  draft: string | null;
};
/** A versao do catalogo de mods. update: instalado e o catalogo tem versao mais nova; newer_than_kit: instalar baixa antes. */
export type ModRemote = {
  version: string; title: string; notes_pt: string | null; notes_en: string | null; min_launcher: string | null;
  /** este launcher pode instalar (min_launcher) */
  launcher_ok: boolean; larp_any: boolean; larp_compat: string[]; bytes: number; newer_than_kit: boolean; update: boolean;
};
/** Estado do catalogo: configurado, quando foi lido, offline (stale = usando a copia guardada). Nunca vira toast de erro. */
/** error_kind: "offline" | "not_found" | "rate" | "other"; seeded: sem copia lida da rede, a lista embutida no launcher esta em uso. */
export type ModCatalogStatus = { configured: boolean; checked_at: string | null; stale: boolean; error: string | null; skipped: string[]; error_kind?: string | null; seeded?: boolean };
export type ModCatalogInfo = { catalog: ModCatalogStatus; updates: string[] };
/** larp_version: a da build pelo hash (oficial ou nativa), null na personalizada; build_custom: compatibilidade nao verificada nesta build (aviso, nunca bloqueio). */
/** O release do autor do Lafy, sem endereco nem nome do dono: com zip instala pelo catalogo; sem zip, o instalador dele. */
export type LafyView = { version: string; has_zip: boolean; has_installer: boolean; installer_bytes: number; installer_checked: boolean };
export type ModsList = { kit_found: boolean; larp_version: string | null; build_custom?: boolean; packages: ModPackage[]; errors: string[]; catalog: ModCatalogStatus };
/** ActionResult + o que foi copiado, guardado, deixado e restaurado; `mod` = o pacote como ficou. */
/** Arquivo que ficou na remocao porque outro mod instalado usa o mesmo arquivo (`with` = titulos). */
export type ModSharedFile = { path: string; with: string[] };
export type ModResult = ActionResult & {
  copied: string[]; backed_up: string[]; left: string[]; restored: string[]; shared: ModSharedFile[];
  /** Reinstalar ou atualizar: arquivos de configuracao que o usuario mudou, mantidos como estavam. */
  preserved: string[];
  mod: ModPackage | null;
};

// ---------- eventos ----------
export type KitOutputEvent = { action: KitAction | "profile" | "tweak" | "stream-budget" | "console" | "heap" | "update" | "vault" | "kit_install" | "zip_logs" | "shader_cache" | "shader_prepare"; line: string };

/** A build do ShieldSix (nativa do kit) para este LARP (native_available). Compatibilidade pela VERSAO
 *  da pasta (BUILD.txt + arquivos-chave), nunca pelo hash do exe. ok = entra no proximo perfil aplicado. */
export type NativeOffer = {
  ok: boolean;
  in_place: boolean;
  has_builds: boolean;
  /** a pasta e o pacote (versao e arquivos-chave) para o qual a build foi feita; launchers antigos nao dizem */
  compatible?: boolean;
  /** "Voltar ao LARP oficial" pedido: perfis 7 e 8 indisponiveis ate instalar de novo em Kit */
  opted_out?: boolean;
  /** motivo calmo quando a pasta nao serve (texto do backend, PT) */
  reason?: string | null;
  /** primeira linha do BUILD.txt */
  build_line?: string | null;
  /** arquivos-chave do pacote que faltam */
  missing_files?: string[];
  folder: string | null;
  stage: string | null;
  /** Versão do LARP para a qual a build foi feita ("v1.3.0"). */
  for_version: string | null;
  installed_version: string | null;
  file: string;
  bytes: number | null;
  sha256: string | null;
  /** changes.diff (fonte das mudanças, GPL-3) está na pasta da build. */
  source: boolean;
  /** DLLs da Intel que a build nativa carrega de bin\xess, como o XeSS\MANIFEST.json do kit registra; launchers antigos nao dizem */
  dlls?: NativeDll[];
  /** origem das DLLs (manifest: origin + tag) */
  dll_origin?: string | null;
  /** troca de versao do kit registrada (tag): a build nativa espera a volta da versao; launchers antigos nao dizem */
  versao?: string | null;
};
/** Troca de versao do LARP registrada pelo kit (versao -List -Json active / status -Json versao). */
export type VersaoActive = {
  tag: string;
  build_line: string | null;
  previous_build_line: string | null;
  /** "installed", ou "installing" (troca interrompida: voltar termina) */
  state: string | null;
  installed_at: string | null;
  backup_ok: boolean;
  files_total: number;
  files_ok: number;
  /** arquivos mudados depois da troca (voltar recusa estes) */
  files_changed: string[];
  /** etapa nativa guardada pela troca (volta junto) */
  native_stage: string | null;
  /** onde o kit copiou data\ antes da troca (kits novos) */
  data_backup?: string | null;
  /** quantos arquivos de data\ o kit copiou e o tamanho (data_snapshot do kit) */
  data_files?: number | null;
  data_bytes?: number | null;
  /** nota do kit sobre o cache de shaders desta troca (kits novos) */
  cache_note?: string | null;
};
/** Um pacote em Versoes\<tag>\ do kit. ready = tudo conferido e nada registrado (veredito do backend). */
/** Uma DLL da Intel do kit (XeSS\MANIFEST.json files[]). */
export type NativeDll = {
  name: string; component: string | null; version: string | null; bytes: number | null; sha256: string | null; signer: string | null;
};

/** O kit que vem com o launcher (resources/kit/duke-kit-<versao>.zip + .sha256) e o estado da pasta do LARP.
 *  version: a do kit que vem junto; installed_version: a do kit instalado (null sem VERSION);
 *  update_available: ha kit instalado e o que vem junto e mais novo (ou o instalado nao diz versao). */
export type KitBundle = {
  bundled: boolean; has_sha: boolean; larp_found: boolean; kit_found: boolean;
  version: string | null; installed_version: string | null; update_available: boolean;
  /** pasta de desenvolvimento do kit (DEV.local): nunca oferece nem instala kit por cima; launchers antigos nao dizem */
  dev?: boolean;
};
/** Instalacao do kit a partir do zip: arquivos novos, trocados (com copia guardada), iguais; setup opcional. */
export type KitInstall = {
  ok: boolean;
  outcome: Outcome;
  added: number;
  replaced: number;
  same: number;
  /** nome da pasta da copia dos arquivos trocados (dentro da pasta do LARP) */
  backup: string | null;
  setup: ActionResult | null;
  note: string | null;
  output: string;
};
export type GameState = { running: boolean; pid: number | null; started_at: string | null; mode: PlayMode | null };
export type GameExit = {
  code: number | null;
  session_id: string | null;
  /** o jogo nem abriu (launch.ps1 falhou): texto em PT, varias linhas; a primeira e o resumo */
  error?: string | null;
  /** o larp.exe rodou mas fechou em menos de 20 s sem mostrar a janela */
  early?: EarlyExit | null;
};
/** Jogo que fechou ao abrir: o motivo mais concreto primeiro (pasta, causa conhecida, ultimo erro do log). */
export type EarlyExit = {
  secs: number;
  /** problema atual da pasta do jogo salva, quando tem */
  problem: GameProblem | null;
  /** so com problem "files_missing": os arquivos que faltam */
  missing?: string | null;
  /** causa conhecida do relatorio de crash ("pagefile", "d3d12_runtime", ...) */
  hint: string | null;
  /** ultima linha de erro do play.log desta sessao (pastas do usuario apagadas) */
  detail: string | null;
  /** a mensagem inteira em PT, como saiu no log do launcher */
  message: string;
};

export type EventMap = {
  "kit-output": KitOutputEvent;
  "game-state": GameState;
  "perf-sample": Sample;
  "game-exit": GameExit;
  /** o jogo fechou com erro (ou ficou sem janela): relatorio gravado, cartao calmo no Inicio */
  "game-crash": CrashBrief;
  /** o relatorio do crash foi enviado ao time (ou ficou na fila sem internet) */
  "crash-report": CrashReportState;
  "launcher-update-progress": LauncherProgress;
  /** a build do ShieldSix foi posta (ou conferida) na pasta e as preferencias apontam para ela */
  "dist-synced": DistStatus;
  /** "Sair" da bandeja com o jogo aberto: a janela voltou e a tela pergunta antes */
  "quit-ask": null;
  /** o launcher voltou da bandeja quando o jogo fechou: a tela vai para o Inicio */
  "show-home": null;
  /** o ajuste automatico leu a partida que acabou e decidiu algo (vale na proxima abertura) */
  "autotune-changed": AutoTuneEntry;
};
export type EventName = keyof EventMap;

/** Formatos de exportacao do Desempenho. */
export type ExportExt = "pdf" | "md" | "log";

/** Resultado de export_pdf/export_md: caminho gravado e tamanho em bytes (0 no mock, que usa window.print). */
export type PdfExported = { path: string; bytes: number };

// ---------- Opcoes do LARP (options.rs) ----------
export type OptTxt = { pt: string; en: string };

/** Ajuste automatico: o que cada decisao fez (autotune.rs Kind). */
export type AutoTuneKind = "change" | "kept" | "undo_worse" | "undo_all" | "off" | "on";
export type AutoTuneEntry = {
  /** hora local "AAAA-MM-DDTHH:MM:SS" */
  at: string;
  kind: AutoTuneKind;
  knob: string | null;
  from: string | null;
  to: string | null;
  /** as sessoes que a decisao leu */
  sessions: string[];
  /** o que aconteceu, em palavras simples */
  msg: OptTxt;
};
export type AutoTuneActive = { knob: string; value: string; text: OptTxt };
export type AutoTuneStatus = {
  enabled: boolean;
  last: AutoTuneEntry | null;
  /** os ajustes que valem na proxima abertura */
  active: AutoTuneActive[];
  /** um ajuste espera a proxima partida para ser conferido */
  pending: boolean;
  /** partidas validas desde a ultima mudanca (as regras pedem 2 parecidas) */
  counted: number;
  history: AutoTuneEntry[];
  /** perfil de desempenho sugerido pela placa e pelas ultimas partidas (nunca aplicado sozinho) */
  suggest?: { profile: string; why: { pt: string; en: string } } | null;
};
/** `auto_value`: sem escolha do jogador, o valor que o launcher passa sozinho na proxima abertura (null: nenhum). */
export type OptVal = { current: string | null; modified: boolean; undo: boolean; undo_value: string | null; auto_value?: string | null };
/** Uma mudanca de um lote: "set" com value, "default" (padrao do LARP) ou "previous" (desfazer). */
export type OptChange = { id: string; op: "set"; value: string } | { id: string; op: "default" | "previous" };

export type OptionsStatus = {
  larp_dir: string; larp_ran: boolean; kit_state: boolean; medir: boolean; running: boolean; kit_busy: boolean;
  /** A build nativa do kit (XeSS) esta no bin\larp.exe: as variaveis so dela aparecem e sao gravaveis. */
  native: boolean;
  /** O que o bin\larp.exe e para as opcoes por build (rc4, D, E); launchers antigos nao dizem */
  builds?: string[];
  /** O jogo abre como Series S (escolha de console do kit): upscaler_mode native nao e oferecido (V20-01). */
  series_s?: boolean;
  /** Marca da placa (nvidia, amd, intel, other; "" sem leitura): a tela marca opcoes de placa de outra marca. */
  gpu_vendor?: string;
  /** O tweak desempenho do kit segura as linhas dele no settings.ini: upscaler_mode e do kit; desligado, a tela grava. */
  tweak_on: boolean;
  files: Record<string, string>; values: Record<string, OptVal>; env_active: string[];
  notes: Record<string, OptTxt>; backups_dir: string;
  /** Linhas de arquivo que o Ajuste automatico segura agora (id da linha -> valor): mostradas como automaticas. */
  tuned?: Record<string, string>;
};

// ---------- comandos (nome Tauri -> args, retorno) ----------
export type NoArgs = Record<string, never>;

// ---------- a build do ShieldSix (dist propria) ----------
export type RootHealth = {
  /** a pasta onde o ShieldSix foi instalado esta no OneDrive (o cache seria enviado) */
  onedrive: boolean; brackets: boolean; free_mb: number | null; low_space: boolean;
  /** o cache esta em outro disco (Avancado): forma curta de onde */
  cache_away: string | null;
};
export type DistStatus = {
  bundled: boolean; build_id: string | null; build_line: string | null;
  /** a build esta posta em <instalacao>\game e pronta */
  ready: boolean; root_short: string | null; up_to_date: boolean; synced_at: string | null;
  /** a pasta do LarpCity de um ShieldSix antigo: so lida (saves e cache) */
  legacy: string | null; legacy_short: string | null;
  syncing: boolean; progress: [number, number] | null; sync_error: string | null;
  cpu_ok: boolean; cpu_lacks: string[]; problem: string | null; health: RootHealth | null;
  /** por que o kit nao conseguiu se preparar sozinho na pasta (texto PT do backend; o proximo perfil tenta de novo). null: tudo certo */
  kit_error: string | null;
  /** o kit faltando depois da abertura: copia falhou (note = motivo), sumiu logo depois (antivirus) ou nao ha kit. null: kit no lugar */
  kit_place?: { code: "failed" | "vanished" | "missing"; note: string | null } | null;
};
export type SyncReport = { up_to_date: boolean; written: number; removed: number; seeded: number; build: string };
export type CacheMove = { moved_files: number; moved_mb: number; now: string };
export type CacheImport = { copied_files: number; copied_mb: number; skipped: boolean };
export type PkgItem = {
  id: string; title: string; publisher: string; required: boolean;
  /** ok: os arquivos fixados; other: outro arquivo no lugar (mantido); missing: falta; no_root: sem raiz ainda */
  status: "ok" | "other" | "missing" | "no_root";
  missing: string[]; other: string[]; source_url: string; compatibility: string;
};
export type SavesCandidate = {
  path: string; short: string; kind: "larpcity" | "vodka" | "clancy" | "larp_data" | "other";
  titles: number; has_cache: boolean;
};

/** "Meu Setup": veredito definitivo por tecnologia nesta placa, com a build que vem com o ShieldSix. */
export type SetupTechId = "xess_sr" | "xess_fg" | "xell" | "dlss_sr" | "dlss_fg";
export type SetupTech = {
  id: SetupTechId;
  /** ok: roda aqui; no: esta placa nao roda (code diz por que); need: roda depois de ajustar (driver, HAGS) */
  status: "ok" | "no" | "need";
  code: "ok" | "cpu" | "no_card" | "not_nvidia" | "no_dp4a" | "not_rtx" | "unlocker" | "driver" | "hags";
  min_driver: string | null;
};
export type MySetup = {
  gpu: string; vendor: string; vram_mb: number | null; integrated: boolean; driver: string | null;
  cpu: string; threads: number; cpu_ok: boolean; cpu_lacks: string[]; ram_gb: number; ram_low: boolean;
  techs: SetupTech[];
  /** DirectX Raytracing da placa ("1.1"); null quando nao lido ou sem suporte */
  dxr?: string | null;
};
/** A tela onde o launcher esta (tela Tela do assistente): nome do monitor (EDID, null sem nome), tamanho e Hz atuais. */
export type DisplayInfo = { name: string | null; width: number; height: number; hz: number };
/** Upscaler da tela Tela: DLSS, FSR, o do jogo (off) ou o padrao da camada (default: DLSS onde a placa tem, senao FSR). */
export type ScreenUpscaler = "dlss" | "fsr" | "off" | "default";
/** O heap de shader da NVIDIA lido agora (larp.exe nv-profile da build, so consulta). */
export type HeapRead = {
  nvidia: boolean;
  state: "set" | "default" | "failed" | "game_running" | "no_build";
  mb: number | null; rec: HeapMb; why: "spawn" | "timeout" | "output" | null;
};

export type Commands = {
  app_info: { args: NoArgs; ret: AppInfo };
  set_larp_dir: { args: { path: string }; ret: AppInfo };
  get_prefs: { args: NoArgs; ret: Prefs };
  set_prefs: { args: { prefs: Prefs }; ret: Prefs };
  /** marca o assistente como concluido (o unico jeito de onboarded virar true) */
  finish_onboarding: { args: NoArgs; ret: Prefs };
  kit_status: { args: NoArgs; ret: KitStatus };
  list_profiles: { args: NoArgs; ret: Profile[] };
  apply_profile: { args: { id: string; replaceOptiscaler?: boolean }; ret: ActionResult };
  kit_action: { args: { action: KitAction }; ret: ActionResult };
  kit_tweak: { args: { name: TweakName; on: boolean }; ret: ActionResult };
  kit_stream_budget: { args: { value: StreamBudget }; ret: ActionResult };
  kit_console: { args: { value: ConsoleChoice }; ret: ActionResult };
  set_heap: { args: { mb: HeapMb }; ret: ActionResult };
  /** O heap atual pela build (so consulta, nunca grava) e o recomendado para a VRAM. */
  heap_read: { args: NoArgs; ret: HeapRead };
  /** "Meu Setup": placa, processador, RAM e o veredito de cada tecnologia. So leitura. */
  my_setup: { args: NoArgs; ret: MySetup };
  display_info: { args: NoArgs; ret: DisplayInfo | null };
  /** tela Tela do assistente ao Concluir: null = nao mexe (saida em settings.ini, taxa em options.ini, upscaler em settings.ini) */
  onboard_screen_apply: { args: { resolution: string | null; frameRate: string | null; upscaler: ScreenUpscaler | null }; ret: OptionsStatus };
  kit_bundle_info: { args: NoArgs; ret: KitBundle };
  /** zip null = o kit que vem com o launcher (SHA-256 obrigatorio) */
  kit_install: { args: { zip: string | null; setup: boolean }; ret: KitInstall };
  play: { args: { mode: PlayMode; noMods?: boolean; bench?: boolean }; ret: { started: true; capture?: CaptureId[] } };
  capture_quiet: { args: { id: CaptureId }; ret: Prefs };
  driver_quiet: { args: { version: string }; ret: Prefs };
  list_sessions: { args: NoArgs; ret: SessionSummary[] };
  get_session: { args: { id: string }; ret: Session };
  /** Teste de desempenho: o relatorio de cada sessao pedida, na mesma ordem. */
  bench_report: { args: { ids: string[] }; ret: BenchReport[] };
  /** Comparar A/B: lado a lado, veredito e o que tira a comparabilidade. */
  abtest_compare: { args: { a: string; b: string }; ret: AbComparison };
  /** "Testar um ajuste" esperando ou pronto (null: nenhum). */
  abtest_plan: { args: NoArgs; ret: AbPlan | null };
  /** a = null: a sessao mais nova vira A. */
  abtest_plan_start: { args: { a: string | null }; ret: AbPlan };
  abtest_plan_clear: { args: NoArgs; ret: null };
  import_sessions: { args: NoArgs; ret: { imported: number } };
  rename_session: { args: { id: string; label: string }; ret: SessionSummary };
  read_log: { args: { lines: number }; ret: string };
  open_path: { args: { which: PathWhich }; ret: null };
  open_url: { args: { url: string }; ret: null };
  open_defender_settings: { args: NoArgs; ret: null };
  /** "Sair mesmo assim" do aviso da bandeja: fecha o launcher (o jogo continua aberto) */
  quit_app: { args: NoArgs; ret: null };
  export_pdf: { args: { path: string }; ret: PdfExported };
  /** Markdown com os dados brutos da sessao; `live` = a sessao em andamento da tela (sai como parcial). */
  export_md: { args: { id: string; path: string; live: Session | null }; ret: PdfExported };
  export_log: { args: { path: string }; ret: PdfExported };
  open_file: { args: { path: string }; ret: null };
  pdf_selftest: { args: NoArgs; ret: string | null };
  check_update: { args: NoArgs; ret: UpdateInfo };
  /** NOTAS.txt de uma build nativa do kit (uma pasta que check_update lista) */
  native_notes: { args: { folder: string }; ret: string };
  launcher_update_check: { args: NoArgs; ret: LauncherUpdate };
  /** Baixa, confere a assinatura e roda o instalador: o launcher fecha e abre a versao nova. */
  launcher_update_install: { args: NoArgs; ret: null };
  native_available: { args: NoArgs; ret: NativeOffer };
  native_install_apply: { args: { id: string }; ret: ActionResult };
  /** A build do ShieldSix estava registrada e o LARP trocou o larp.exe: volta se a pasta segue na mesma versao. */
  native_heal: { args: NoArgs; ret: ActionResult | null };
  rebuild_info: { args: NoArgs; ret: RebuildInfo };
  rebuild_native: { args: NoArgs; ret: RebuildResult };
  /** A build do ShieldSix: a que vem com o launcher, a pasta dela (raiz) e se esta em dia. */
  dist_status: { args: NoArgs; ret: DistStatus };
  /** Se a pasta serve de raiz (null = a padrao, na pasta de dados do ShieldSix). So leitura. */
  dist_retry: { args: NoArgs; ret: DistStatus };
  /** Cria a raiz, poe a build (conferida por SHA-256) e o kit que vem com o launcher; salva como pasta do jogo. */
  dist_move_cache: { args: { dest: string | null }; ret: CacheMove };
  /** Copia o cache de outra instalacao (so lida) para o cache vazio da raiz. */
  dist_import_cache: { args: { from: string }; ret: CacheImport };
  /** As DLLs de terceiros que a build carrega (Agility, DLSS, FSR, XeSS e opcionais), por SHA-256. */
  pkg_status: { args: NoArgs; ret: PkgItem[] };
  /** Baixa do site de cada fabricante (lista vazia = os obrigatorios que faltam); nunca troca arquivo que ja existe. */
  pkg_install: { args: { ids: string[] }; ret: RuntimeOutcome[] };
  /** O pacote baixando agora (bytes ja baixados e o total, quando o site diz); null = nada baixando. */
  pkg_progress: { args: NoArgs; ret: { id: string; done: number; total: number | null } | null };
  /** Outras instalacoes neste PC com saves (LarpCity antiga, VODKA, Clancy, data padrao do LARP). So leitura. */
  saves_import_candidates: { args: NoArgs; ret: SavesCandidate[] };
  vault_status: { args: NoArgs; ret: VaultStatus };
  vault_sync: { args: NoArgs; ret: VaultSync };
  vault_restore: { args: NoArgs; ret: RestoreReport };
  vault_apply_settings: { args: { keys: string[] }; ret: ActionResult };
  detect_larp: { args: NoArgs; ret: LarpDetect };
  detect_game: { args: NoArgs; ret: GameDetect };
  game_dir_status: { args: NoArgs; ret: GameDirStatus };
  check_game_dir: { args: { path: string }; ret: GameCheck };
  set_game_dir: { args: { path: string }; ret: GameDirSaved };
  mods_list: { args: NoArgs; ret: ModsList };
  mods_install: { args: { id: string }; ret: ModResult };
  mods_remove: { args: { id: string }; ret: ModResult };
  mods_open_licenses: { args: { id: string }; ret: null };
  /** Le o catalogo de mods (force = sempre; senao so com "Procurar atualizacoes" ligado e fora do intervalo). */
  mods_catalog: { args: { force: boolean }; ret: ModCatalogInfo };
  /** Baixa a versao do catalogo (tamanho e SHA-256 conferidos) e instala por cima; falha = tudo volta. */
  mods_update: { args: { id: string }; ret: ModResult };
  /** Lafy Music no release do autor (cache; force pergunta ao GitHub agora). null: nunca lido. */
  lafy_upstream: { args: { force: boolean }; ret: LafyView | null };
  /** Depois da confirmacao: baixa o instalador do autor, confere e abre. */
  lafy_installer_open: { args: NoArgs; ret: string };
  /** Volta para a versao guardada pela ultima atualizacao. */
  mods_rollback: { args: { id: string }; ret: ModResult };
  /** PC Setup: checagens so de leitura do PC (nada muda; o heap se corrige por set_heap). */
  pcsetup_status: { args: NoArgs; ret: PcSetup };
  /** Uma correcao do PC Setup, so no clique (gpu_pref, hags, pagefile); guarda o valor antigo. */
  pcsetup_fix: { args: { fix: string }; ret: PcFixResult };
  /** Devolve o valor que a correcao trocou. */
  pcsetup_undo: { args: { fix: string }; ret: PcFixResult };
  /** Runtimes do Windows que o LARP, o kit e o launcher precisam (so leitura: registro e versao de arquivo). */
  runtimes_status: { args: NoArgs; ret: RuntimesStatus };
  /** Instala no clique (lista vazia = todos os que faltam): download oficial da Microsoft, assinatura conferida, UAC. */
  runtimes_install: { args: { ids: string[] }; ret: RuntimesInstallReport };
  /** Componentes: runtimes da pasta do LARP conferidos por SHA-256 (so leitura). */
  components_status: { args: NoArgs; ret: ComponentsStatus };
  /** Suporte a controle PlayStation (SDL3.dll do kit em bin): estado, so leitura. O launcher pede ao kit
   *  para instalar sozinho ao jogar ou ao escolher ícones PlayStation. */
  padsdl_status: { args: NoArgs; ret: PadSdl };
  /** Passo "Controle" da configuracao inicial: controles ligados agora (HID, so leitura) e, para um
   *  PlayStation, o SDL3 do kit (versao, origem, sha256, onde esta). */
  pad_detect: { args: NoArgs; ret: PadDetect };
  /** So os controles ligados agora (aba Mods: atalhos no tipo do controle). */
  pads_now: { args: NoArgs; ret: Pad[] };
  /** No clique: o kit instala o SDL3.dll dele (registro antes, copia conferida, nunca por cima de outro)
   *  ou tira a copia dele pelo hash (a pasta volta como estava). */
  padsdl_set: { args: { on: boolean }; ret: ActionResult };
  /** "Aplicar recomendadas": o que este PC deve usar, so o que a placa roda (mysetup.rs recommend). */
  hw_recommend: { args: NoArgs; ret: HwRec };
  /** Abre a pasta (relativa) de um pacote de componentes no Explorer. */
  components_open: { args: { folder: string }; ret: null };
  /** O que restaurar faria (so leitura); paths vazio = todos os faltando/diferentes. */
  components_restore_plan: { args: { paths: string[] }; ret: CompPlan };
  /** Restaura (jogo fechado, copia antes, SHA-256 conferido depois). */
  components_restore: { args: { paths: string[] }; ret: CompRestoreReport };
  /** Desfaz a restauracao `id` (so arquivos que nao mudaram depois). */
  components_undo: { args: { id: string }; ret: CompRestoreReport };
  /** Checagem do GitHub (no maximo 1x/24 h, silenciosa): true = ler o status de novo. */
  components_upstream: { args: NoArgs; ret: boolean };
  /** Atualiza um pacote pelo caminho do kit (backup + registro + conferencia por SHA-256). */
  components_update: { args: { package: string; release: string }; ret: CompRestoreReport };
  /** Opcoes do LARP: valor atual de cada opcao do catalogo, notas de precedencia, o que trava a escrita. */
  options_status: { args: NoArgs; ret: OptionsStatus };
  /** Grava uma opcao (valor da lista branca do catalogo; jogo fechado; copia + valor anterior guardados). */
  options_set: { args: { id: string; value: string }; ret: OptionsStatus };
  /** "Ray tracing": guarda a escolha e ja ajusta as linhas de ray tracing do settings.ini (e LARP_RT na etapa U). */
  rt_set_mode: { args: { mode: RtMode }; ret: OptionsStatus };
  /** "default": padrao do LARP; "previous": desfaz a ultima mudanca do launcher. Uma opcao ou um grupo. */
  options_reset: { args: { ids: string[]; mode: "default" | "previous" }; ret: OptionsStatus };
  /** Varias opcoes de uma vez (predefinicao, limite de FPS): tudo ou nada, cada arquivo copiado e gravado uma vez. */
  options_apply: { args: { changes: OptChange[] }; ret: OptionsStatus };
  options_set_frame_generation: { args: { tech: string; mult: string | null }; ret: OptionsStatus };
  /** Ajuste automatico (autotune.rs): ultima decisao, o que esta valendo, ligado ou nao. */
  autotune_status: { args: NoArgs; ret: AutoTuneStatus };
  /** Liga ou desliga o ajuste automatico (desligar devolve tudo ao que era). Jogo fechado. */
  autotune_set_enabled: { args: { on: boolean }; ret: AutoTuneStatus };
  /** "Desfazer ajustes automaticos": tudo volta, o historico fica. Jogo fechado. */
  autotune_undo: { args: NoArgs; ret: AutoTuneStatus };
  /** Kit > Ferramentas: o proprio `larp zip-logs` (zip em <Larp>\logs, mostrado no Explorer). */
  zip_logs: { args: NoArgs; ret: ZipLogs };
  /** Tamanho de <Larp>\cache\shaders + pipelines (o LARP_CACHE_DIR do launch.ps1). */
  shader_cache_info: { args: NoArgs; ret: ShaderCacheInfo };
  /** Apaga o conteudo de cache\shaders e cache\pipelines (jogo fechado; dstorage e images ficam). */
  shader_cache_clear: { args: NoArgs; ret: ShaderCacheClear };
  /** Ferramentas > Preparar shaders: o jogo abre so para compilar os shaders ja usados e fecha sozinho. Espera fechar. */
  shader_prepare: { args: NoArgs; ret: ShaderPrep };
  /** Preparar shaders sozinho: pendente depois de atualizar, corrida em segundo plano, preferencia. */
  autoprep_status: { args: NoArgs; ret: AutoPrepStatus };
  /** Comeca agora em segundo plano, prioridade baixa (nunca com o jogo aberto). */
  autoprep_start: { args: NoArgs; ret: AutoPrepStatus };
  /** Cancelar: para a corrida; volta a ser oferecida quando o launcher abrir de novo. */
  autoprep_cancel: { args: NoArgs; ret: AutoPrepStatus };
  /** "Agora nao" antes de comecar sozinho. */
  autoprep_dismiss: { args: NoArgs; ret: AutoPrepStatus };
  /** "Preparar automaticamente apos atualizar". */
  autoprep_set_enabled: { args: { on: boolean }; ret: AutoPrepStatus };
  /** Backups dos saves (%LOCALAPPDATA%\ShieldSix\saves-backup), o mais novo primeiro. */
  saves_status: { args: NoArgs; ret: SavesStatus };
  /** Restaura um backup (jogo fechado); antes copia os saves atuais. Devolve esse backup previo. */
  saves_restore: { args: { id: string }; ret: SaveBackup | null };
  /** Abre a pasta dos backups (id null) ou de um backup. */
  saves_open: { args: { id: string | null }; ret: null };
  /** O aviso grave de memoria do ultimo Jogar (o resto vai so para o Log). Nunca bloqueia o Jogar. */
  memory_check: { args: NoArgs; ret: HomeMem };
  /** O que a copia de outra instalacao faria (nada e gravado). path: a instalacao, data, saves ou a pasta acima. */
  saves_import_plan: { args: { path: string }; ret: ImportPlan };
  /** Copia (jogo fechado): backup dos saves antes, o que ja existe fica renomeado ao lado. */
  saves_import_apply: { args: { path: string }; ret: ImportDone };
  /** Desfaz a ultima copia: os itens de antes voltam, as copias ficam de lado (-imported). */
  saves_import_undo: { args: NoArgs; ret: ImportDone };
  saves_import_last: { args: NoArgs; ret: ImportLast | null };
  /** Texto do relatorio de erro (para Copiar). */
  crash_report_text: { args: { id: string }; ret: string };
  crash_report_open: { args: { id: string }; ret: null };
  /** No inicio do launcher: a ultima sessao que nao terminou bem vira cartao (le uma vez). */
  crash_unfinished: { args: NoArgs; ret: CrashBrief | null };
  /** "Reparar" do cartao de erro: linhas do que foi feito. */
  crash_repair: { args: NoArgs; ret: string[] };
  /** Relatorios ao time: ha webhook, o ajuste e quantos crashes esperam na fila. */
  report_info: { args: NoArgs; ret: ReportInfo };
  /** Envia o feedback. Erros sao codigos: feedback:off, feedback:rate:<s>, feedback:offline, feedback:refused, feedback:empty, feedback:image. */
  feedback_send: { args: { input: FeedbackIn }; ret: FeedbackSent };
  /** Meus wallpapers (Sobre): imagens do jogador na pasta de dados do launcher. Erros sao codigos:
   *  wallpaper:type, wallpaper:size, wallpaper:image, wallpaper:read, wallpaper:name, wallpaper:gone. */
  wallpaper_list: { args: NoArgs; ret: Wallpaper[] };
  wallpaper_add: { args: { path: string }; ret: Wallpaper };
  wallpaper_remove: { args: { name: string }; ret: null };
  /** A imagem como data URL (nada de escopo de arquivos aberto para a tela). */
  wallpaper_data: { args: { name: string }; ret: string };
};
/** Um wallpaper do jogador: nome = 16 hex do sha256 + extensao; added = segundos desde 1970. */
export type Wallpaper = { name: string; bytes: number; added: number };
export type CommandName = keyof Commands;
export type Args<K extends CommandName> = Commands[K]["args"];
export type Ret<K extends CommandName> = Commands[K]["ret"];

/** Um backend executa comandos e entrega eventos. Ha dois: Tauri (real) e mock (navegador). */
export type Backend = {
  kind: "tauri" | "mock";
  call<K extends CommandName>(cmd: K, args: Args<K>): Promise<Ret<K>>;
  listen<E extends EventName>(name: E, cb: (payload: EventMap[E]) => void): Promise<() => void>;
  pickFolder(title: string): Promise<string | null>;
  /** Dialogo "abrir arquivo" filtrado por extensao; null se cancelado. */
  pickFile(title: string, filterName: string, extensions: string[]): Promise<string | null>;
  /** Dialogo "salvar como" filtrado por extensao (pdf ou md); null se cancelado. */
  pickSave(title: string, defaultPath: string, ext: ExportExt): Promise<string | null>;
};

/** Kit > Ferramentas: zip de logs do `larp zip-logs` e limpeza do cache de shaders. */
export type ZipLogs = { ok: boolean; zip: string | null; kb: number | null; files: number; output: string };
/** list: partidas anteriores deixaram a lista de shaders que "Preparar shaders" compila. */
export type ShaderCacheInfo = { dir: string; exists: boolean; bytes: number; files: number; list: boolean };
/** done: compilou e fechou sozinho; no_list: nenhuma partida ainda (nada abriu); unfinished: fechou antes do fim. */
/** code/code_text: codigo de saida do jogo; pipelines_done: o jogo escreveu "preload done" (shaders prontos mesmo com codigo de erro). */
export type ShaderPrep = { state: "done" | "no_list" | "unfinished" | "cancelled"; secs: number; made: number | null; code: number | null; code_text: string | null; pipelines_done: boolean };
/** Preparar shaders sozinho (autoprep.rs): a ultima corrida em segundo plano, numerada para o aviso sair uma vez. */
export type AutoPrepLast = { seq: number; state: "done" | "no_list" | "unfinished" | "cancelled" | "paused" | "error"; secs: number; made: number | null; message: string | null; code_text: string | null; pipelines_done: boolean };
/** pending: o larp.exe instalado ainda nao foi preparado; auto: a contagem para comecar sozinho pode correr; can_start: nada impede agora. */
export type AutoPrepStatus = {
  enabled: boolean; pending: boolean; running: boolean; manual: boolean; auto: boolean; can_start: boolean;
  /** "Agora nao" / Cancelar para esta versao: o Inicio esconde o cartao ate o launcher abrir de novo. */
  dismissed?: boolean;
  elapsed_s: number | null; expected_s: number | null; percent: number | null; queued: number | null; last: AutoPrepLast | null;
};
export type ShaderCacheClear = { ok: boolean; freed: number; files: number; failed: number; output: string };

/** bin\SDL3.dll (suporte a controle PlayStation). state: absent | kit (copiado e registrado pelo kit) |
 *  same (o oficial, posto por outro) | foreign (outro SDL3.dll: o launcher nunca escreve por cima). */
/** Um controle ligado: tipo e nome para a tela. */
export type Pad = { kind: "playstation" | "xbox" | "generic"; name: string };
export type PadDetect = {
  pads: Pad[]; sdl: PadSdl;
  /** sha256 do SDL3.dll do kit (o do manifesto) e de onde ele vem. */
  sha256: string | null; origin: string | null;
  /** O kit pode instalar agora / tirar a copia dele (registrada). */
  can_install: boolean; can_remove: boolean;
};
/** Recomendacao por hardware (mysetup.rs HwRec). */
export type HwRec = {
  /** Perfis do kit, o melhor primeiro, so com o que esta placa roda. */
  profiles: string[];
  upscaler: "dlss" | "xess" | "fsr" | null; frame_gen: "dlss" | "xess" | "fsr" | null;
  quality: "quality" | "balanced" | "performance" | null;
  console: ConsoleChoice; stream_budget: StreamBudget; heap_mb: HeapMb | null;
  /** true: Resizable BAR visto ligado; null: nao da para saber. */
  rebar: boolean | null;
  /** settings.ini crowd_density e traffic_density ("75%") num processador com menos de 8 threads; null: 100% do jogo. */
  world_density: string | null;
  /** Linhas de imagem sem custo (nitidez 0.3 com upscaler, iluminacao global nunca baixa nem ultra, sombras RT
   *  de luzes locais no maximo baixa, espelhos medios abaixo de 10 GB): so propostas fora de `keep` (null = padrao do jogo). */
  picture: PicRec[];
  why: string[];
};
export type PicRec = { id: string; value: string; keep: (string | null)[] };
export type PadSdl = {
  state: "absent" | "kit" | "same" | "foreign";
  installed: boolean;
  version: string | null;
  available: boolean;
  wanted: boolean;
  why: "prompts" | "pad" | null;
  pad: string | null;
  kit_installed: boolean;
  opted_out: boolean;
};
