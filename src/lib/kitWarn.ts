// Avisos do pre-voo do kit (duke.ps1 Get-ProfileWarnings, kit.warnings) no Inicio: cada um ganha um codigo
// estavel (o texto do kit pode mudar de versao), "Entendi, nao mostrar de novo" guardado por maquina e
// codigo (volta sozinho se a placa mudar) e, quando o launcher tem a correcao, a aba certa.
import type { AppInfo, KitStatus } from "../api/types";
import type { Tab } from "../state/store";

export type WarnCode = "hybrid" | "vram" | "igpu_fg" | "hags" | "driver" | string;

/** O codigo do aviso pelo assunto (o kit manda texto livre, sem id). */
export function warnCode(w: string): WarnCode {
  const s = w.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
  if (/duas placas|two (graphics )?cards|integrada \(saida|monitor na integrada|tela na integrada/.test(s)) return "hybrid";
  if (/memoria propria|own memory|stream_budget/.test(s)) return "vram";
  if (/placa integrada|integrated (card|gpu)/.test(s)) return "igpu_fg";
  if (/\bhags\b|agendamento de gpu|hardware-accelerated gpu scheduling/.test(s)) return "hags";
  if (/driver/.test(s)) return "driver";
  // outro assunto: o proprio texto (um hash curto) decide
  let h = 0;
  for (let i = 0; i < s.length; i++) h = (h * 31 + s.charCodeAt(i)) | 0;
  return `t${(h >>> 0).toString(36)}`;
}

/** A aba do launcher que tem a correcao (null: nenhuma correcao aqui). */
export function warnFix(code: WarnCode): Tab | null {
  if (code === "hybrid" || code === "hags") return "pcsetup";
  if (code === "vram" || code === "igpu_fg") return "tech";
  return null;
}

/** A maquina como o aviso a ve: o par de placas (todas que o Windows lista) e a memoria da principal.
 *  Trocar qualquer placa, a integrada inclusive, muda a chave e o aviso volta. "" so enquanto nem o
 *  kit nem o launcher responderam (o botao fica desligado); sem placa lida a chave e "?". */
export function machineOf(info: AppInfo | null, kit: KitStatus | null): string {
  if (!info && !kit) return "";
  const cards = info?.gpus?.length ? info.gpus : [kit?.gpu?.name, info?.gpu];
  const key = [...cards, kit?.gpu?.vram_mb ?? info?.vram_mb].filter((v) => v !== null && v !== undefined && v !== "").join("|").toLowerCase();
  return key || "?";
}

const KEY = "shieldsix.kitwarn.hidden";

function load(): Record<string, string> {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "{}") as unknown;
    return v && typeof v === "object" ? (v as Record<string, string>) : {};
  } catch { return {}; }
}

/** O aviso foi dispensado nesta maquina (com a mesma placa). */
export function isHidden(code: WarnCode, machine: string): boolean {
  return !!machine && load()[code] === machine;
}

/** "Entendi, nao mostrar de novo": guarda o codigo com a placa de agora. */
export function hideWarn(code: WarnCode, machine: string): void {
  if (!machine) return;
  const m = load();
  m[code] = machine;
  try { localStorage.setItem(KEY, JSON.stringify(m)); } catch { /* sem armazenamento: o aviso volta na proxima abertura */ }
}
