// Mods no mock (npm run dev): pacotes para as telas.
// - menu: como o do kit (209 arquivos; o carregador opcional so entra num larp.exe sem carregador proprio), instalado.
// - camera-livre: pacote de exemplo, instalado e com um arquivo mudado depois (Modificado).
// Na URL: ?mock=nomods (kit sem pacotes), ?mock=modsmodified (menu instalado e mexido), ?mock=modsnoloader (larp.exe sem carregador proprio).
// Catalogo de mods (atualizacoes remotas): o menu tem a v0.11.0 no catalogo (botao Atualizar) e "hud-fotos" so existe no catalogo.
// ?mock=nocatalog (catalogo nao configurado), ?mock=catalogoffline (sem rede: usa a copia guardada),
// ?mock=catalog404 (catalogo nao encontrado, sem copia), ?mock=catalogseed (sem copia: lista embutida no launcher).
// ?mock=nokit: pasta sem o kit (a aba oferece Instalar o kit); com kit-vanished, o aviso de antivirus.
import type { ModCatalogInfo, ModCatalogStatus, ModControl, ModFile, ModPackage, ModRemote, ModResult, ModsList, ModState } from "./types";

const flag = (v: string) => typeof location !== "undefined" && new URLSearchParams(location.search).getAll("mock").includes(v);
const wait = (ms: number) => new Promise<void>((r) => setTimeout(r, ms));

/** Hash de mentira, estavel por caminho. */
function fakeSha(path: string): string {
  let h = 0x811c9dc5;
  for (let i = 0; i < path.length; i++) h = Math.imul(h ^ path.charCodeAt(i), 0x01000193) >>> 0;
  let out = "";
  for (let i = 0; out.length < 64; i++) {
    h = Math.imul(h ^ (i * 2654435761), 0x01000193) >>> 0;
    out += h.toString(16).padStart(8, "0");
  }
  return out.slice(0, 64);
}

type Base = Omit<ModFile, "state" | "backed_up" | "installs" | "shared_with"> & { install: boolean };
const f = (path: string, role: string, origin: string, bytes: number, install = true, optional = false): Base =>
  ({ path, role, origin, sha256: fakeSha(path), bytes, install, optional });

type Def = Omit<ModPackage, "state" | "files" | "installed_version" | "installed_at" | "left" | "builtin_loader" | "package_ok" | "package_error" | "remote" | "prev_version" | "remote_only" | "draft"> & {
  files: Base[];
  /** rascunho (so neste PC): o motivo */
  draft?: string | null;
  /** arquivo que o mock "muda" depois da instalacao no estado Modificado */
  touched: string;
};

const MENU_CONTROLS: ModControl[] = [
  { action: "Abrir / fechar o menu", keys: ["F5"], pad: ["RB + d-pad left"] },
  { action: "Navegar / ajustar", keys: ["↑", "↓", "←", "→"], pad: ["d-pad"] },
  { action: "Selecionar", keys: ["Enter"], pad: ["A"] },
  { action: "Voltar", keys: ["Backspace"], pad: ["B"] },
  { action: "Gravação limpa (esconde tudo)", keys: ["F8"], pad: [] },
  { action: "Ghost Observer", keys: ["F4"], pad: [] },
  { action: "Noclip", keys: ["F11"], pad: [] },
  { action: "Primeira pessoa", keys: ["F12"], pad: [] },
];

const DEFS: Def[] = [
  {
    id: "menu",
    title: "Menu de mods",
    version: "0.10.1-ss2",
    base: "Kerosene 0.10.1-alpha",
    license: "MIT",
    description: null,
    origin: [
      { key: "source", value: "Kerosene-0.10.1-alpha (source zip)" },
      { key: "built", value: "2026-12-10T16:47:13-03:00" },
      { key: "binaries", value: "ViceHook.dll and bin/xinput1_4.dll reused unchanged from Kerosene-0.10.1-alpha-larp" },
    ],
    hotkeys: { keyboard: "F5", controller: "RB + d-pad left" },
    guide: [
      "Feche o jogo e instale aqui no launcher (botão Instalar).",
      "Abra o jogo normalmente e entre no modo história. Use só offline.",
      "Aperte F5 para abrir o menu (no controle: RB + direcional esquerda; no PlayStation, R1 + esquerda).",
      "Navegue com as setas, Enter seleciona e Backspace volta (no controle: direcional, A e B).",
      "O menu fica encostado no lado direito da tela. Para levar para a esquerda: Menu Settings > Dock Right (desligar).",
      "As teclas podem ser trocadas em Menu Settings > Hotkeys. Suas configurações ficam em mods\\Kerosene\\settings.ini, fora do pacote.",
      "Para tirar, feche o jogo e use Remover aqui: a pasta do jogo volta como estava.",
    ],
    controls: MENU_CONTROLS,
    controls_note: "Teclas padrão sob o LARP. As teclas do próprio LARP (F6, F7, F9 e F10) ficam como estão: o menu não usa nenhuma delas.",
    compat: { any: true, larp: [], tested: [], game_build: "1.0.2.1", notes: "Not run in game by the builder.", installed: "1.3.0", ok: false, status: "untested" },
    conflicts: [
      { text: "bin/xinput1_4.dll: optional, not installed by default; if a file of that name exists and its hash differs from this one, do not overwrite", path: "bin/xinput1_4.dll", present: false },
      { text: "mods/ViceHook.dll: only one ViceHook.dll in all mods folders; another copy loads twice", path: "mods/ViceHook.dll", present: false },
      { text: "MFG Unlocker: its menu key is Backspace, which is also the menu's Back key", path: null, present: false },
      { text: "larp keys: larp uses F6, F7, F9, F10; the menu uses F5", path: null, present: false },
    ],
    has_licenses: true,
    touched: "mods/Kerosene.asi",
    files: [
      f("mods/ViceHook.dll", "scripthook", "official", 904_704),
      f("mods/Kerosene.asi", "menu", "rebuilt", 2_772_992),
      f("bin/xinput1_4.dll", "loader", "official", 173_056, false, true),
      f("mods/Kerosene/locations.txt", "data", "official", 143_638),
      f("mods/Kerosene/peds.txt", "data", "official", 110_561),
      f("mods/Kerosene/scenarios.txt", "data", "official", 534),
      f("mods/Kerosene/vehicles.txt", "data", "official", 11_221),
      f("mods/Kerosene/weapons.txt", "data", "official", 7_456),
      f("mods/Kerosene/locales/en-US.ini", "locale", "official", 859_747),
      f("mods/Kerosene/locales/zh-CN.ini", "locale", "official", 704_934),
      f("mods/Kerosene/themes/README.txt", "theme", "official", 3_589),
      f("mods/Kerosene/themes/midnight_gold.ini", "theme", "official", 935),
      f("mods/Kerosene/themes/padrao.ini", "theme", "added", 1_578),
      ...Array.from({ length: 189 }, (_, i) => f(`mods/Kerosene/pricedown/g_${String(i + 33).padStart(3, "0")}.png`, "font", "official", 900 + i * 7)),
      f("licenses/Kerosene-LICENSE.txt", "license", "official", 1_155, false),
      f("licenses/THIRD-PARTY.txt", "license", "official", 8_491, false),
      f("licenses/ViceHook-LICENSE.txt", "license", "official", 1_193, false),
      f("licenses/ViceHook-NOTICE.md", "license", "official", 1_522, false),
      f("source/ss1-src.patch", "doc", "added", 17_125, false),
      f("source/build-ss.cmd", "doc", "added", 901, false),
      f("PATCHES.md", "doc", "added", 5_195, false),
    ],
  },
  {
    id: "camera-livre",
    title: "Câmera livre",
    version: "0.3.0",
    base: "freecam-lite 0.3",
    license: "MIT",
    description: "Câmera solta para fotos e vídeos no modo história: pausa a câmera do jogo e deixa voar com teclado ou controle.",
    origin: [
      { key: "source", value: "freecam-lite 0.3 (source zip)" },
      { key: "built", value: "2026-12-01" },
    ],
    hotkeys: { keyboard: "Num 0", controller: "LB + RB" },
    guide: [
      "Feche o jogo e instale aqui no launcher.",
      "No jogo, aperte Num 0 (ou LB + RB no controle) para soltar a câmera.",
      "Mova com W A S D e o mouse; aperte de novo para voltar.",
    ],
    controls: [
      { action: "Soltar / voltar a câmera", keys: ["Num 0"], pad: ["LB + RB"] },
      { action: "Mover", keys: ["W", "A", "S", "D"], pad: ["L"] },
      { action: "Subir / descer", keys: ["E", "Q"], pad: ["RT", "LT"] },
    ],
    controls_note: null,
    compat: { any: false, larp: ["1.3.0"], tested: ["1.3.0"], game_build: "1.0.2.1", notes: null, installed: "1.3.0", ok: true, status: "listed" },
    conflicts: [],
    has_licenses: false,
    touched: "mods/freecam.ini",
    files: [
      f("mods/freecam.asi", "hook", "rebuilt", 98_304),
      f("mods/freecam.ini", "data", "added", 1_204),
    ],
  },
];

// ---------- catalogo remoto (GitHub) ----------
type Cat = Omit<ModRemote, "launcher_ok" | "newer_than_kit" | "update">;
const CATALOG: Record<string, Cat> = flag("nocatalog") ? {} : {
  menu: {
    version: "0.11.0", title: "Menu de mods", min_launcher: "0.4.0", larp_any: true, larp_compat: [], bytes: 2_412_544,
    notes_pt: "Tema escuro novo e fonte mais nítida.\nO menu lembra a última aba aberta.\nCorrigido: o menu fechava sozinho ao trocar de veículo.",
    notes_en: "New dark theme and a sharper font.\nThe menu remembers the last open tab.\nFixed: the menu closed by itself when switching vehicles.",
  },
  "hud-fotos": {
    version: "1.0.0", title: "Modo foto (HUD)", min_launcher: "0.4.0", larp_any: false, larp_compat: ["1.3.0"], bytes: 184_320,
    notes_pt: "Primeira versão: esconde o HUD com uma tecla para fotos e vídeos.",
    notes_en: "First version: hides the HUD with one key for photos and videos.",
  },
  lafy: {
    version: "1.6.2-lafy1", title: "Lafy Music", min_launcher: "0.4.0", larp_any: true, larp_compat: [], bytes: 16_953_409,
    notes_pt: "Rádio própria na roda do rádio: suas músicas, Spotify ou links do YouTube.",
    notes_en: "A radio station of your own on the radio wheel: your music, Spotify or YouTube links.",
  },
};
const CAT_STATUS: ModCatalogStatus = flag("nocatalog")
  ? { configured: false, checked_at: null, stale: false, error: null, skipped: [] }
  : flag("catalog404")
  ? { configured: true, checked_at: null, stale: true, error: "o GitHub respondeu 404 ao catálogo de mods", error_kind: "not_found", skipped: [] }
  : flag("catalogseed")
  ? { configured: true, checked_at: null, stale: true, error: "sem resposta do GitHub: tempo esgotado", error_kind: "offline", seeded: true, skipped: [] }
  : flag("catalogoffline")
    ? { configured: true, checked_at: "2026-12-08T09:12:44", stale: true, error: "sem resposta do GitHub: tempo esgotado", error_kind: "offline", skipped: [] }
    : { configured: true, checked_at: "2026-12-09T20:10:31", stale: false, error: null, skipped: [] };
/** versao guardada pela ultima atualizacao (Mods\<id>.prev-<v>) */
const PREV: Record<string, string> = {};

/** "0.10.1-ss2" < "0.10.1" < "0.11.0" (semver simplificado para o mock). */
function cmpVer(a: string, b: string): number {
  const p = (v: string) => { const [core, pre] = v.replace(/^v/i, "").split("-", 2); return { n: core.split(".").map(Number), pre: pre ?? null }; };
  const x = p(a), y = p(b);
  for (let i = 0; i < 3; i++) { const d = (x.n[i] ?? 0) - (y.n[i] ?? 0); if (d) return d; }
  if (x.pre === y.pre) return 0;
  if (x.pre === null) return 1;
  if (y.pre === null) return -1;
  return x.pre < y.pre ? -1 : 1;
}

function remoteOf(id: string, kit: string | null, installed: string | null): ModRemote | null {
  const c = CATALOG[id];
  if (!c) return null;
  const newer_than_kit = kit === null || cmpVer(c.version, kit) > 0;
  return { ...c, launcher_ok: true, newer_than_kit, update: installed !== null && cmpVer(c.version, installed) > 0 && newer_than_kit };
}

/** O pacote que so existe no catalogo; vira um pacote do kit depois de instalado. */
const REMOTE_DEFS: Def[] = [{
  id: "hud-fotos",
  title: "Modo foto (HUD)",
  version: "1.0.0",
  base: "hud-toggle 1.0",
  license: "MIT",
  description: "Esconde e mostra o HUD com uma tecla, para fotos e vídeos no modo história.",
  origin: [{ key: "source", value: "hud-toggle 1.0 (source zip)" }],
  hotkeys: { keyboard: "F3", controller: null },
  guide: ["Feche o jogo e instale aqui no launcher.", "No jogo, aperte F3 para esconder ou mostrar o HUD."],
  controls: [{ action: "Esconder / mostrar o HUD", keys: ["F3"], pad: [] }],
  controls_note: null,
  compat: { any: false, larp: ["1.3.0"], tested: ["1.3.0"], game_build: null, notes: null, installed: "1.3.0", ok: true, status: "listed" },
  conflicts: [],
  has_licenses: false,
  touched: "mods/hud-toggle.ini",
  files: [f("mods/hud-toggle.asi", "hook", "rebuilt", 180_224), f("mods/hud-toggle.ini", "config", "added", 412)],
}];

function remoteOnly(id: string, c: Cat): ModPackage {
  return {
    id, title: c.title, version: c.version, base: "", license: "", description: null, origin: [], hotkeys: { keyboard: null, controller: null },
    guide: [], controls: [], controls_note: null,
    compat: { any: c.larp_any, larp: c.larp_compat, tested: [], game_build: null, notes: null, installed: "1.3.0", ok: c.larp_any ? null : c.larp_compat.includes("1.3.0"), status: c.larp_any ? "unknown" : c.larp_compat.includes("1.3.0") ? "listed" : "untested" },
    conflicts: [], state: "not_installed", files: [], package_ok: true, package_error: null, installed_version: null, installed_at: null,
    has_licenses: false, left: [], builtin_loader: null, remote: remoteOf(id, null, null), prev_version: null, remote_only: true, draft: null,
  };
}

type St = { installed: boolean; modified: boolean; at: string | null; left: string[] };
const S: Record<string, St> = {
  menu: { installed: true, modified: flag("modsmodified"), at: "2026-12-08T21:14:03", left: [] },
  "camera-livre": { installed: true, modified: true, at: "2026-12-05T18:40:12", left: [] },
  "hud-fotos": { installed: false, modified: false, at: null, left: [] },
  lafy: { installed: false, modified: false, at: null, left: [] },
};
const builtin = !flag("modsnoloader");

const goesIn = (x: Base) => x.install || (x.role === "loader" && !builtin);

/** Outros pacotes instalados que tem o mesmo arquivo (mesmo caminho e hash). */
function sharedWith(id: string, x: Base): string[] {
  return DEFS.filter((d) => d.id !== id && S[d.id].installed && d.files.some((y) => goesIn(y) && y.path === x.path && y.sha256 === x.sha256)).map((d) => d.title);
}

function pkg(d: Def): ModPackage {
  const s = S[d.id];
  const state: ModState = !s.installed ? "not_installed" : s.modified ? "modified" : "installed";
  const { touched, files, draft, ...rest } = d;
  return {
    ...rest,
    state,
    files: files.map(({ install, ...x }) => {
      const installs = goesIn({ install, ...x });
      return {
        ...x, installs,
        state: !s.installed || !installs ? "missing" : s.modified && x.path === touched ? "differs" : "ok",
        backed_up: false,
        shared_with: installs ? sharedWith(d.id, { install, ...x }) : [],
      };
    }),
    package_ok: true,
    package_error: null,
    installed_version: s.installed ? d.version : null,
    installed_at: s.at,
    left: s.left,
    builtin_loader: d.files.some((x) => x.role === "loader") ? builtin : null,
    remote: remoteOf(d.id, d.version, s.installed ? d.version : null),
    prev_version: PREV[d.id] ?? null,
    remote_only: false,
    draft: draft ?? null,
  };
}

export async function mockModsList(): Promise<ModsList> {
  await wait(180);
  if (flag("nokit")) return { kit_found: false, larp_version: "1.3.0", packages: [], errors: [], catalog: CAT_STATUS };
  if (flag("nomods") || flag("catalog404")) return { kit_found: true, larp_version: "1.3.0", packages: [], errors: [], catalog: CAT_STATUS };
  const only = Object.entries(CATALOG).filter(([id]) => !DEFS.some((d) => d.id === id)).map(([id, c]) => remoteOnly(id, c));
  return { kit_found: true, larp_version: "1.3.0", packages: [...DEFS.map(pkg), ...only], errors: [], catalog: CAT_STATUS };
}

export async function mockModsCatalog(): Promise<ModCatalogInfo> {
  await wait(220);
  const updates = DEFS.filter((d) => S[d.id]?.installed && remoteOf(d.id, d.version, d.version)?.update).map((d) => d.id);
  return { catalog: CAT_STATUS, updates };
}

export async function mockModsUpdate(id: string, running: boolean): Promise<ModResult> {
  const c = CATALOG[id];
  if (!c) throw `O catálogo de mods não tem ${id}: procure atualizações de novo.`;
  if (running) throw "Feche o jogo antes de atualizar um mod.";
  await wait(1400);
  let d = find(id);
  const from = d && S[id].installed ? d.version : null;
  if (!d) {
    d = REMOTE_DEFS.find((x) => x.id === id);
    if (!d) throw `Pacote de mod inválido: ${id}`;
    DEFS.push(d);
  } else {
    PREV[id] = d.version;
    d.version = c.version;
  }
  const s = S[id];
  s.installed = true;
  s.modified = false;
  s.left = [];
  s.at = new Date().toISOString().slice(0, 19);
  const copied = d.files.filter(goesIn).slice(0, 4).map((x) => x.path);
  const head = from ? `Mod atualizado: v${from} -> v${c.version}.` : `Mod v${c.version} instalado do catálogo.`;
  return done(d, `${head}\nPacote ${d.title} ${d.version}: ${d.files.length} arquivos conferidos (SHA-256).\n${copied.length} arquivos copiados e conferidos.`, { copied, mod: pkg(d) });
}

export async function mockModsRollback(id: string, running: boolean): Promise<ModResult> {
  const d = find(id);
  const v = PREV[id];
  if (!d || !v) throw `Não há versão anterior de ${id} guardada no kit.`;
  if (running) throw "Feche o jogo antes de instalar ou remover um mod.";
  await wait(900);
  d.version = v;
  delete PREV[id];
  return done(d, `Voltou para v${v}.\n4 arquivos copiados e conferidos.`, { copied: [d.files[0].path], mod: pkg(d) });
}

function done(d: Def, output: string, extra: Partial<ModResult>): ModResult {
  return { ok: true, exit_code: 0, output, outcome: "ok", note: null, copied: [], backed_up: [], left: [], restored: [], shared: [], preserved: [], mod: pkg(d), ...extra };
}

const find = (id: string) => DEFS.find((d) => d.id === id);

export async function mockModsInstall(id: string, running: boolean): Promise<ModResult> {
  const d = find(id);
  if (!d) throw `O pacote de mod ${id} não está no kit (Mods\\${id}).`;
  if (running) throw "Feche o jogo antes de instalar ou remover um mod.";
  await wait(900);
  const s = S[id];
  const mine = d.files.filter(goesIn);
  // arquivo identico que outro mod ja pos: fica como esta, nada copiado
  const copied = s.installed ? (s.modified ? [d.touched] : []) : mine.filter((x) => sharedWith(id, x).length === 0).map((x) => x.path);
  s.installed = true;
  s.modified = false;
  s.left = [];
  s.at = new Date().toISOString().slice(0, 19);
  const note = d.compat.status === "listed" ? null : "Funciona com qualquer versão. Se algo falhar, remova pelo botão.";
  const out = [
    `Pacote ${d.title} ${d.version}: ${d.files.length} arquivos conferidos (SHA-256).`, ...(note ? [note] : []),
    copied.length ? `${copied.length} arquivos copiados e conferidos.` : "Tudo já estava no lugar: nada copiado.",
  ].join("\n");
  return { ...done(d, out, { copied, mod: pkg(d) }), note };
}

export async function mockModsRemove(id: string, running: boolean): Promise<ModResult> {
  const d = find(id);
  if (!d || !S[id].installed) throw `O mod ${id} não foi instalado pelo launcher: nada a remover.`;
  if (running) throw "Feche o jogo antes de instalar ou remover um mod.";
  await wait(700);
  const s = S[id];
  const mine = d.files.filter(goesIn);
  const shared = mine.map((x) => ({ path: x.path, with: sharedWith(id, x) })).filter((x) => x.with.length > 0);
  const left = s.modified ? [d.touched] : [];
  const n = mine.length - left.length - shared.length;
  s.installed = false;
  s.modified = false;
  s.at = null;
  s.left = left;
  const out = [...left.map((l) => `${l} mudou depois da instalação: ficou no lugar.`), `${n} arquivos do mod apagados, 0 originais de volta.`].join("\n");
  const r = done(d, out, { left, shared, mod: pkg(d) });
  return left.length ? { ...r, outcome: "warn", note: `Ficaram no lugar (mudaram depois da instalação): ${left.join(", ")}` } : r;
}
