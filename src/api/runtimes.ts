// Runtimes (comandos runtimes_status e runtimes_install): so os runtimes do Windows que o LARP 1.3.0,
// o kit e o launcher precisam de verdade. O texto PT/EN fica no painel
// (src/components/RuntimesPane.tsx).

export type RuntimeId = "vcredist" | "webview2";
/** ok: instalado no Windows e novo o bastante. bundled: o Windows nao tem (ou tem velho), mas as
 *  copias na pasta bin do LARP servem o larp.exe. old: instalado e mais velho que o minimo. missing: nao tem. */
export type RuntimeState = "ok" | "bundled" | "old" | "missing";

export type RuntimeItem = {
  id: RuntimeId;
  required: boolean;
  /** quem precisa: "larp" (larp.exe e DLLs do pacote/kit) ou "launcher" (a janela do ShieldSix) */
  needed_by: "larp" | "launcher";
  status: RuntimeState;
  /** versao instalada no Windows */
  installed: string | null;
  /** versao minima; null = qualquer (ele se atualiza sozinho) */
  min: string | null;
  /** versao das copias em bin\ do LARP (so Visual C++) */
  bundled: string | null;
  /** URL oficial da Microsoft de onde o instalador vem */
  source_url: string;
  publisher: string;
  file: string;
  can_install: boolean;
};

export type RuntimesStatus = {
  items: RuntimeItem[];
  /** obrigatorios faltando ou velhos (bundled conta como servido) */
  missing_required: number;
  game_running: boolean;
  busy: boolean;
};

/** done, reboot, already, cancelled, in_progress, unsupported_os, failed, download_failed, bad_size,
 *  bad_signature, game_running, busy, unknown */
export type RuntimeOutcome = { id: string; ok: boolean; code: string; detail: string | null; reboot: boolean };

export type RuntimesInstallReport = { results: RuntimeOutcome[]; status: RuntimesStatus };
