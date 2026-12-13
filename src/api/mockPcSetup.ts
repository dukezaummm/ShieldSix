import type { PcChange, PcFixResult, PcRow, PcSetup } from "./pcsetup";

// PC Setup no navegador. Padrao: PC em dia. ?mock=pc-issues: um PC com tudo para olhar
// (driver antigo, paginacao pequena, heap padrao, duas placas, HAGS desligado, overlays com FG, disco cheio, jogo sem pasta).
// As correcoes mudam o "registro" de mentira daqui e guardam o valor antigo (Desfazer volta).
const flag = (v: string) => typeof location !== "undefined" && new URLSearchParams(location.search).getAll("mock").includes(v);

const GPU_KEY = "HKCU\\Software\\Microsoft\\DirectX\\UserGpuPreferences";
const HAGS_KEY = "HKLM\\SYSTEM\\CurrentControlSet\\Control\\GraphicsDrivers";
const PF_KEY = "HKLM\\SYSTEM\\CurrentControlSet\\Control\\Session Manager\\Memory Management";
const PF_MANAGED = "?:\\pagefile.sys";
const EXE = "C:\\...\\larp.exe";

type Reg = { gpu_pref: string | null; hags: string | null; pagefile: string | null };
let reg: Reg | null = null;
const kept: Partial<Record<keyof Reg, { prev: string | null; reboot: boolean }>> = {};
function cur(): Reg {
  if (!reg) reg = flag("pc-issues")
    ? { gpu_pref: null, hags: "1", pagefile: "C:\\pagefile.sys 1024 4096" }
    : { gpu_pref: "GpuPreference=2;", hags: "2", pagefile: PF_MANAGED };
  return reg;
}
const want: Record<keyof Reg, string> = { gpu_pref: "GpuPreference=2;", hags: "2", pagefile: PF_MANAGED };
const where: Record<keyof Reg, [string, string]> = { gpu_pref: [GPU_KEY, EXE], hags: [HAGS_KEY, "HwSchMode"], pagefile: [PF_KEY, "PagingFiles"] };
const isFix = (f: string): f is keyof Reg => f === "gpu_pref" || f === "hags" || f === "pagefile";

const row = (id: PcRow["id"], status: PcRow["status"], code: string, data: Record<string, string> = {}, fix: PcRow["fix"] = null, admin = false, reboot = false): PcRow =>
  ({ id, status, code, data, fix, admin, reboot, change: null, undo: null, pending_reboot: false });

/** Linha de uma correcao: oferece a mudanca quando o valor nao e o certo; Desfazer quando ha valor guardado. */
function fixRow(id: keyof Reg, okCode: string, badCode: string, data: Record<string, string>, admin: boolean, reboot: boolean, okStatus: PcRow["status"] = "ok"): PcRow {
  const r = cur();
  const [key, name] = where[id];
  const good = id === "gpu_pref" ? !!r.gpu_pref?.includes("GpuPreference=2;") : r[id] === want[id];
  const out = good ? row(id, okStatus, okCode, data) : row(id, "warn", badCode, data, id, admin, reboot);
  if (!good) out.change = { key, name, from: r[id], to: want[id] } satisfies PcChange;
  const k = kept[id];
  if (k) { out.undo = { key, name, from: r[id], to: k.prev }; out.pending_reboot = k.reboot; }
  return out;
}

export function mockPcSetup(heapMb: number | null): PcSetup {
  const issues = flag("pc-issues");
  const rows: PcRow[] = issues ? [
    row("gpu", "ok", "ok", { name: "NVIDIA GeForce RTX 3060", vram_gb: "12" }),
    row("driver", "warn", "old", { version: "566.36", min: "572.00" }),
    fixRow("pagefile", "managed", "small", { max_gb: "4" }, true, true),
    row("heap", "warn", "default", { rec: "2048" }, "heap", true),
    fixRow("gpu_pref", "ok", "not_set", { adapters: "2" }, false, false),
    fixRow("hags", "on", "off", {}, true, true),
    row("overlays", "warn", "running", { names: "RivaTuner Statistics Server, MSI Afterburner" }),
    row("memory", "warn", "disk_low", { ram_gb: "16", ram_free_gb: "6", disk_free_gb: "12", drive: "D:" }),
    row("folders", "error", "game_bad", { larp: "C:\\...\\Larp", game: "D:\\...\\Jogo" }),
  ] : [
    row("gpu", "ok", "ok", { name: "NVIDIA GeForce RTX 3060", vram_gb: "12" }),
    row("driver", "ok", "ok", { version: "576.52", min: "572.00" }),
    fixRow("pagefile", "managed", "small", { max_gb: "4" }, true, true),
    heapMb && heapMb >= 1024
      ? row("heap", "ok", "ok", { mb: String(heapMb), rec: "2048" })
      : row("heap", "warn", "default", { rec: "2048" }, "heap", true),
    fixRow("hags", "on", "off", {}, true, true),
    row("overlays", "ok", "none", { names: "" }),
    row("memory", "ok", "ok", { ram_gb: "32", ram_free_gb: "18", disk_free_gb: "210", drive: "C:" }),
    row("folders", "ok", "ok", { larp: "C:\\...\\Larp", game: "C:\\...\\Jogo" }),
  ];
  return { rows, issues: rows.filter((r) => r.status === "warn" || r.status === "error").length, recommended_heap_mb: 2048 };
}

export function mockPcFix(fix: string): PcFixResult {
  if (!isFix(fix)) return { ok: false, code: "unsupported", detail: null, reboot: false };
  const r = cur();
  if (r[fix] === want[fix]) return { ok: true, code: "already", detail: null, reboot: false };
  // ?mock=pc-uac: o pedido de administrador e recusado
  if (fix !== "gpu_pref" && flag("pc-uac")) return { ok: false, code: "cancelled", detail: null, reboot: false };
  const reboot = fix !== "gpu_pref";
  if (!kept[fix]) kept[fix] = { prev: r[fix], reboot };
  r[fix] = fix === "gpu_pref" && r.gpu_pref ? `${r.gpu_pref.replace(/GpuPreference=\d;/, "")}GpuPreference=2;` : want[fix];
  return { ok: true, code: "done", detail: null, reboot };
}

export function mockPcUndo(fix: string): PcFixResult {
  if (!isFix(fix) || !kept[fix]) return { ok: false, code: "nothing", detail: null, reboot: false };
  cur()[fix] = kept[fix]!.prev;
  const reboot = kept[fix]!.reboot;
  delete kept[fix];
  return { ok: true, code: "done", detail: null, reboot };
}
