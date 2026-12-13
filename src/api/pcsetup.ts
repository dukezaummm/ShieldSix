// PC Setup (comando pcsetup_status): checagens so de leitura do PC. Cada linha traz um codigo de
// estado e valores; o texto PT/EN fica na pagina (src/pages/PcSetup.tsx).

export type PcStatus = "ok" | "warn" | "error" | "info";
export type PcRowId = "gpu" | "driver" | "pagefile" | "heap" | "gpu_pref" | "hags" | "overlays" | "remappers" | "memory" | "folders";
/** Acao que corrige a linha pelo launcher. Fase 1: so "heap" (set_heap). Fase 2: hags, pagefile, gpu_pref. */
export type PcFix = "heap" | "hags" | "pagefile" | "gpu_pref";

export type PcRow = {
  id: PcRowId;
  status: PcStatus;
  /** estado por linha ("ok", "low_vram", "off"...) */
  code: string;
  /** valores do texto (nome, versao, tamanhos). Nunca caminho absoluto. */
  data: Record<string, string>;
  fix: PcFix | null;
  admin: boolean;
  reboot: boolean;
  /** o que a correcao grava (chave, valor, de, para), para a confirmacao */
  change: PcChange | null;
  /** o que "Desfazer" devolve, quando o launcher mudou e guardou o valor antigo */
  undo: PcChange | null;
  /** mudado pelo launcher e o Windows ainda nao reiniciou (HAGS, paginacao) */
  pending_reboot: boolean;
};

/** Um valor do registro antes e depois (null = o valor nao existe). */
export type PcChange = { key: string; name: string; from: string | null; to: string | null };

/** done, already, cancelled, failed, nothing, unsupported, no_larp */
export type PcFixResult = { ok: boolean; code: string; detail: string | null; reboot: boolean };

export type PcSetup = {
  rows: PcRow[];
  /** linhas em aviso ou erro ("N para olhar") */
  issues: number;
  /** heap sugerido numa NVIDIA (1024 ou 2048) */
  recommended_heap_mb: number | null;
};
