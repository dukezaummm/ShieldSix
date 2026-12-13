// Exportar do Desempenho (PDF e Markdown): nome do arquivo, pasta padrao, modo de exportacao do PDF e o gancho de teste.
import { api, IS_TAURI, type ExportExt } from "../api";

/** Classe do <body> no modo de exportacao (CSS em App.css, largura fixa EXPORT_WIDTH_PX). */
export const EXPORT_CLASS = "pdf-export";
/** Largura do layout no modo de exportacao, em px CSS: igual a src-tauri/src/pdf.rs (EXPORT_WIDTH_PX). */
export const EXPORT_WIDTH_PX = 1280;
const DIR_KEY = "shieldsix.pdfDir";

/** Nome de arquivo seguro no Windows: sem <>:"/\|?* nem controle, sem ponto/espaco no fim, ate 120 caracteres. */
export function safeFileName(raw: string): string {
  const s = raw
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "-")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 120)
    .replace(/[. ]+$/, "");
  return s || "ShieldSix";
}

/** Data local AAAA-MM-DD HHhMM (sem ":" para caber em nome de arquivo). */
export function fileStamp(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return "";
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}h${p(d.getMinutes())}`;
}

function dirOf(path: string): string | null {
  const i = Math.max(path.lastIndexOf("\\"), path.lastIndexOf("/"));
  return i > 0 ? path.slice(0, i) : null;
}

/** Caminho sugerido no dialogo (PDF ou Markdown): ultima pasta usada, senao Documentos, senao so o nome. */
export async function defaultExportPath(name: string, ext: ExportExt): Promise<string> {
  const file = `${safeFileName(name)}.${ext}`;
  let dir = localStorage.getItem(DIR_KEY);
  if (!dir && IS_TAURI) {
    try {
      const { documentDir } = await import("@tauri-apps/api/path");
      dir = await documentDir();
    } catch { dir = null; }
  }
  if (!dir) return file;
  return `${dir.replace(/[\\/]+$/, "")}\\${file}`;
}

export function defaultPdfPath(name: string): Promise<string> {
  return defaultExportPath(name, "pdf");
}

/** Garante a extensao no fim do caminho escolhido. */
export function withExt(path: string, ext: ExportExt): string {
  return path.toLowerCase().endsWith(`.${ext}`) ? path : `${path}.${ext}`;
}

export function rememberPdfDir(path: string) {
  const d = dirOf(path);
  if (d) localStorage.setItem(DIR_KEY, d);
}

const frame = () => new Promise<void>((r) => requestAnimationFrame(() => r()));
const sleep = (ms: number) => new Promise<void>((r) => window.setTimeout(r, ms));

/**
 * Espera o layout de exportacao assentar: 2 quadros para o ResizeObserver dos graficos ver a largura nova,
 * tempo para o React redesenhar os SVG, fontes carregadas e mais 2 quadros. Animacoes ja estao desligadas no CSS.
 */
export async function settle(extraMs = 0) {
  await frame();
  await frame();
  await sleep(250 + extraMs);
  try { await document.fonts.ready; } catch { /* sem FontFaceSet */ }
  await frame();
  await frame();
}

let selftest: Promise<string | null> | null = null;

/**
 * Gancho de teste (SHIELDSIX_PDF_SELFTEST=<caminho .pdf>): o app abre o Desempenho e exporta uma vez.
 * Sem a variavel (uso normal) devolve null e nada acontece.
 */
export function selftestPath(): Promise<string | null> {
  if (!selftest) selftest = IS_TAURI ? api.pdfSelftest().catch(() => null) : Promise.resolve(null);
  return selftest;
}

let selftestUsed = false;
/** Consome o gancho uma unica vez por execucao. */
export function takeSelftest(): boolean {
  if (selftestUsed) return false;
  selftestUsed = true;
  return true;
}
