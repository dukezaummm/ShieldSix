// Backup dos saves antes de jogar (saves_status / saves_restore / saves_open) e checagem de
// memoria no Jogar (memory_check). Codigos e numeros vem do backend; o texto PT/EN fica no i18n.

export type SaveBackup = {
  /** nome da pasta (aaaammdd-hhmmss) */
  id: string;
  /** hora local aaaa-mm-ddThh:mm:ss */
  created: string;
  /** play (antes de jogar), after (depois que o jogo fechou), restore (antes de uma restauracao), import (antes de copiar de outra instalacao) */
  reason: "play" | "after" | "restore" | "import" | string;
  files: number;
  bytes: number;
  titles: string[];
  fingerprint: string;
};

export type SavesStatus = {
  /** preferencia save_backup */
  enabled: boolean;
  /** a pasta do LARP tem data\<titulo>\saves ou storage */
  found: boolean;
  /** forma curta da pasta de dados (sem caminho do dono) */
  source_short: string | null;
  /** mais novo primeiro (no maximo 10) */
  backups: SaveBackup[];
  /** um backup ficou para quando o jogo fechar */
  pending: boolean;
};

export type MemWarnCode = "ram_free_low" | "pagefile_off" | "pagefile_small" | "vram_low" | "vram_busy";
export type MemWarning = { code: MemWarnCode; data: Record<string, string> };
/** Inicio: so o aviso grave do ultimo Jogar (paginacao desligada ou RAM livre < 2 GB). played=false: nenhum Jogar nesta execucao. */
export type HomeMem = { played: boolean; home: MemWarning | null };

/** Copia de saves e ajustes de outra instalacao do jogo (saves_import_*): nada e apagado. */
export type ImportItem = {
  /** caminho dentro da instalacao (data\7952987A\saves, controls.ini) */
  rel: string;
  dir: boolean;
  files: number;
  bytes: number;
  /** a instalacao atual ja tem: fica guardado com este nome ao lado (saves-before-copy) */
  keep_as: string | null;
};
export type ImportPlan = { source_short: string; titles: string[]; items: ImportItem[]; renames: number };
export type ImportDone = {
  copied: number;
  /** nomes com que os itens atuais ficaram guardados (ou, no desfazer, as copias postas de lado) */
  kept: string[];
  /** backup dos saves feito antes (Sobre > Saves) */
  backup: string | null;
};
export type ImportLast = { at: string; source_short: string; items: number; undone: boolean };

/** O jogo fechou com erro: o relatorio fica em sessions\crash-reports\<id>.txt. */
export type CrashBrief = {
  id: string;
  /** crash (registro no crashes.log), exit (codigo de saida diferente de 0), headless (vivo sem janela),
   *  unfinished (o launcher nao viu o ultimo jogo fechar: o PC desligou ou travou com o jogo aberto) */
  kind: "crash" | "exit" | "headless" | "unfinished";
  /** codigo da excecao (0xc0000005) */
  code: string | null;
  /** modulo+offset (larp.exe+0x23cf683) */
  location: string | null;
  exit_code: number | null;
  /** hora local aaaa-mm-ddThh:mm:ss */
  at: string;
  /** primeira linha do registro (panic, falha da GPU), sem pastas do dono */
  head: string | null;
  /** causa conhecida com proximo passo: pagefile (erro 1455/1450), d3d12_runtime (0x887E0003),
   *  outside_program (programa de fora dentro do jogo na hora do erro) */
  hint?: "pagefile" | "d3d12_runtime" | "outside_program" | null;
  /** programas de fora dentro do jogo (sobreposicoes, captura, mods postos a mao), o mais perto do erro primeiro */
  outside?: Outsider[];
  /** memoria do Windows no limite no fim (ultima linha "system commit A of B" do play.log, 97% ou mais), em % */
  commit_full?: number | null;
  /** um mod estava no jogo no erro e o jogo abre sem mods: o cartao oferece "Abrir uma vez sem mods" */
  no_mods?: boolean;
};

/** Qual programa de fora (chave de t.crash.outside). */
export type OutsideId = "obs" | "rtss" | "overwolf" | "discord" | "steam" | "reshade" | "specialk" | "nvidia_overlay" | "amd_overlay" | "medal" | "tiktok" | "mod";
/** Um programa de fora achado na pilha do erro (crashes.log) ou carregado como mod (play.log). */
export type Outsider = {
  id: OutsideId;
  /** o arquivo como o registro o nomeia (graphics-hook64.dll) */
  module: string;
  /** na pilha do erro (senao so carregado, pelo play.log) */
  in_stack: boolean;
  /** o erro aconteceu dentro dele, nao no ShieldSix */
  at_fault: boolean;
};
