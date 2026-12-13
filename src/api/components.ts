// Componentes: inventario dos runtimes da pasta do LARP (src-tauri/src/components.rs) e a restauracao.
// Todo caminho e relativo a pasta do LARP; nada muda sem clique do dono; origens vem como codigos.

export type CompState = "verified" | "extra" | "tuned" | "unverified" | "different" | "missing";
export type CompSource = "official" | "native" | "kit" | "third_party" | "mod";
/** O fluxo que repoe o arquivo quando nao ha copia identica neste PC. */
export type CompRestore = "official_release" | "kit_profile" | "native_build" | "mod" | "none";
export type CompPackageId = "larp" | "d3d12" | "vcrt" | "dlss" | "streamline" | "fsr" | "xess" | "mfg" | "xemfg" | "optiscaler" | "sdl3" | "mods";
export type CompOriginCode =
  | "official" | "native" | "kit" | "kit_xess" | "kit_managed" | "third_party" | "mod" | "unknown"
  | "exe_official" | "exe_unknown" | "exe_missing";

/** De onde o arquivo vem: codigo + valores (a tela traduz). */
export type CompOrigin = {
  code: CompOriginCode;
  release: string | null;
  stage: string | null;
  folder: string | null;
  name: string | null;
  version: string | null;
  /** Texto livre de um registro do kit, mostrado como esta. */
  detail: string | null;
};

export type CompFile = {
  path: string;
  name: string;
  state: CompState;
  bytes: number | null;
  sha256: string | null;
  expected_sha256: string | null;
  expected_bytes: number | null;
  version: string | null;
  expected_version: string | null;
  source: CompSource | null;
  origin: CompOrigin;
  owner: string | null;
  owner_id: string | null;
  restore: CompRestore;
};

/** current: instalado = validado; update: o kit validou um pacote mais novo; published: o GitHub tem
 *  um mais novo que o validado (so aviso); unknown: nada a comparar. */
export type CompUpStatus = "current" | "update" | "published" | "unknown";

/** Um pacote de origem (catalogo validado do kit): versao do pacote x versoes de cada DLL. */
export type CompRelease = {
  id: string;
  title: string;
  repo: string | null;
  validated: string | null;
  /** Versao do pacote instalado (todo arquivo presente e o do pacote validado). */
  installed: string | null;
  parts: { label: string; version: string }[];
  /** Ultima release no GitHub (cache de 24 h). */
  latest: string | null;
  status: CompUpStatus;
  /** Com status update: o caminho do kit que instala ("native", "profile", "sdl3"); null: pela aba Kit. */
  flow: "native" | "profile" | "sdl3" | null;
};

export type CompPackage = {
  id: CompPackageId;
  name: string;
  /** Pasta relativa ("bin/dlss"), aberta por components_open. */
  folder: string;
  state: CompState;
  version: string | null;
  files: CompFile[];
  releases: CompRelease[];
};

export type CompExe = {
  kind: "official" | "native" | "unknown" | "missing";
  version: string | null;
  stage: string | null;
  features: string | null;
  short: string | null;
};

export type CompUndo = { id: string; at: string; files: string[] };

export type ComponentsStatus = {
  reference: string | null;
  build_line: string | null;
  exe: CompExe | null;
  verified: number;
  total: number;
  missing: number;
  different: number;
  packages: CompPackage[];
  checked_at: string;
  profile: string | null;
  undo: CompUndo | null;
};

export type CompAction = "local_copy" | "profile" | "native" | "mod" | "none";
export type CompFrom = "kit" | "larp_backup" | "update_cache" | "vault";

export type CompPlanItem = {
  path: string;
  state: CompState;
  action: CompAction;
  from: CompFrom | null;
  /** Perfil (profile/native) ou id do mod. */
  target: string | null;
  restore: CompRestore;
  expected_sha256: string | null;
};

export type CompPlan = { items: CompPlanItem[]; game_running: boolean; busy: boolean };

export type CompRestoreItem = {
  path: string;
  ok: boolean;
  action: CompAction;
  code: "restored" | "updated" | "still_different" | "failed" | "no_source" | "changed_since" | "undone";
  detail: string | null;
};

export type CompRestoreReport = {
  ok: boolean;
  items: CompRestoreItem[];
  undo_id: string | null;
  refused: "game_running" | "busy" | "nothing" | null;
  output: string;
};
