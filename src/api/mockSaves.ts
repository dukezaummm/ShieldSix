import type { CrashBrief, HomeMem, ImportDone, ImportLast, ImportPlan, SaveBackup, SavesStatus } from "./saves";

// Saves e memoria no navegador. ?mock=saves-none: pasta sem saves. ?mock=mem-low: PC com pouca RAM
// livre e paginacao pequena (a linha ambar na Home).
const flag = (v: string) => typeof location !== "undefined" && new URLSearchParams(location.search).getAll("mock").includes(v);

const stamp = (d: Date) => {
  const p = (n: number) => String(n).padStart(2, "0");
  return {
    id: `${d.getFullYear()}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`,
    created: `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`,
  };
};

let list: SaveBackup[] | null = null;
function backups(): SaveBackup[] {
  if (!list) {
    const now = Date.now();
    list = flag("saves-none") ? [] : [0, 1, 3].map((daysAgo, i) => ({
      ...stamp(new Date(now - daysAgo * 86_400_000 - 3_600_000)),
      reason: i === 2 ? "after" : "play", files: 12 - i, bytes: 690_000 - i * 20_000, titles: ["7952987A"], fingerprint: `f${i}`,
    }));
  }
  return list;
}

export function mockSavesStatus(enabled: boolean): SavesStatus {
  const none = flag("saves-none");
  return { enabled, found: !none, source_short: none ? null : "C:\\...\\data", backups: backups(), pending: false };
}

export function mockSavesRestore(id: string, running: boolean): SaveBackup | null {
  if (running) throw "Feche o jogo antes de restaurar os saves.";
  const l = backups();
  if (!l.some((b) => b.id === id)) throw "Esse backup não existe mais.";
  const before: SaveBackup = { ...stamp(new Date()), reason: "restore", files: 12, bytes: 700_000, titles: ["7952987A"], fingerprint: `r${Date.now()}` };
  list = [before, ...l].slice(0, 10);
  return before;
}

/** ?mock=mem-low: o ultimo Jogar achou so 1,6 GB de RAM livre. ?mock=mem-pf: paginacao desligada. */
export function mockMemoryCheck(played: boolean): HomeMem {
  if (flag("mem-pf")) return { played: true, home: { code: "pagefile_off", data: {} } };
  if (flag("mem-low")) return { played: true, home: { code: "ram_free_low", data: { free_gb: "1.6", total_gb: "15.9" } } };
  return { played, home: null };
}

// ---------- copia de outra instalacao ----------
// No mock: qualquer pasta com "larp" e a instalacao atual (recusada); "vazio" nao tem saves; o resto e
// a outra instalacao. ?mock=import-fresh: a instalacao atual ainda nao tem saves (nada a renomear).
let lastImport: ImportLast | null = null;

export function mockImportPlan(path: string): ImportPlan {
  const p = path.trim();
  if (/\\larp$/i.test(p)) throw "Essa é a pasta do jogo atual: escolha a outra instalação.";
  if (/vazio/i.test(p)) throw "Não achei saves nem ajustes do jogo nessa pasta (procurei data\\<título> nela, até três pastas acima e nas pastas dentro dela).";
  const fresh = flag("import-fresh");
  const keep = (n: string) => (fresh ? null : n);
  return {
    source_short: "D:\\...\\Larp-antigo",
    titles: ["7952987A"],
    renames: fresh ? 0 : 3,
    items: [
      { rel: "data\\7952987A\\saves", dir: true, files: 12, bytes: 690_000, keep_as: keep("saves-before-copy") },
      { rel: "data\\7952987A\\storage", dir: true, files: 3, bytes: 2_400_000, keep_as: keep("storage-before-copy") },
      { rel: "data\\7952987A\\settings.ini", dir: false, files: 1, bytes: 3_100, keep_as: keep("settings-before-copy.ini") },
      { rel: "controls.ini", dir: false, files: 1, bytes: 900, keep_as: null },
    ],
  };
}

export function mockImportApply(path: string, running: boolean): ImportDone {
  if (running) throw "Feche o jogo antes de copiar saves e ajustes.";
  const plan = mockImportPlan(path);
  const now = stamp(new Date());
  lastImport = { at: now.created, source_short: plan.source_short, items: plan.items.length, undone: false };
  return { copied: plan.items.length, kept: plan.items.filter((i) => i.keep_as).map((i) => i.rel.replace(/[^\\]+$/, i.keep_as!)), backup: now.id };
}

export function mockImportUndo(running: boolean): ImportDone {
  if (running) throw "Feche o jogo antes de copiar saves e ajustes.";
  if (!lastImport) throw "Não há cópia para desfazer nesta pasta do jogo.";
  if (lastImport.undone) throw "Essa cópia já foi desfeita.";
  lastImport = { ...lastImport, undone: true };
  return { copied: lastImport.items, kept: ["data\\7952987A\\saves-imported", "data\\7952987A\\storage-imported", "data\\7952987A\\settings-imported.ini", "controls-imported.ini"], backup: null };
}

export const mockImportLast = (): ImportLast | null => lastImport;

// ---------- relatorio de erro ----------
/** ?mock=crash: logo depois de abrir, o cartao "O jogo fechou com erro" (excecao com modulo+offset).
 *  ?mock=crash-outside: programas de fora na pilha do erro. ?mock=crash-exit: so codigo de saida. ?mock=headless: vivo sem janela. */
export function mockCrashBrief(): CrashBrief | null {
  const at = stamp(new Date());
  if (flag("crash")) return { id: at.id, kind: "crash", code: "0xc0000005", location: "larp.exe+0x23cf683", exit_code: -1073741819, at: at.created, head: null };
  if (flag("crash-outside")) return { id: at.id, kind: "crash", code: "0xc0000005", location: null, exit_code: -1073741819, at: at.created, head: null, hint: "outside_program", outside: [{ id: "mod", module: "vise_core.dll", in_stack: true, at_fault: true }, { id: "obs", module: "graphics-hook64.dll", in_stack: true, at_fault: false }, { id: "nvidia_overlay", module: "nvspcap64.dll", in_stack: false, at_fault: false }, { id: "mod", module: "Kerosene.asi", in_stack: false, at_fault: false }], commit_full: 98, no_mods: true };
  if (flag("crash-exit")) return { id: at.id, kind: "exit", code: null, location: null, exit_code: 3, at: at.created, head: null };
  if (flag("headless")) return { id: at.id, kind: "headless", code: null, location: null, exit_code: null, at: at.created, head: null };
  return null;
}

export function mockCrashText(id: string): string {
  return [
    "ShieldSix: relatorio do jogo que fechou com erro",
    "motivo:      larp: unhandled exception 0xc0000005 at larp.exe+0x23cf683 (write 0x0: nothing there)",
    "excecao:     0xc0000005",
    "onde:        larp.exe+0x23cf683",
    "codigo:      0xc0000005",
    `relatorio:   ${id}`,
    "perfil:      7-intel-nativo",
    "",
    "--- logs\\play.log, ultimas 60 linhas",
    "2026-12-11T10:15:00.000000Z  INFO larp: frame 41210",
    "2026-12-11T10:15:01.000000Z  WARN larp: %USERPROFILE%\\Desktop\\Larp\\bin\\larp.exe: device busy",
  ].join("\n");
}
