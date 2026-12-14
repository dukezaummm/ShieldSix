// Motivo da pasta do jogo e do "fechou ao abrir" no idioma da tela. O Rust (onboard::problem_text,
// game::early_message) manda o codigo junto do texto em PT; aqui o codigo vira o texto do dicionario.
import type { EarlyExit, GameProblem } from "../api/types";
import type { Dict } from "../i18n/pt";
import { tpl } from "../i18n";

/** Texto de um GameProblem (o mesmo de onboard::problem_text, nos dois idiomas). */
export function gameProblemText(code: GameProblem | string, missing: string | null | undefined, t: Dict): string {
  const g = t.toast.gameProblem as Record<string, string>;
  const raw = g[code] ?? g.other;
  return tpl(raw, { again: g.again, missing: missing ?? "" });
}

/** Erro de jogar com a pasta salva invalida: "[game_dir:<codigo>] ..." (onboard::ready_to_play). */
const GAME_DIR_ERR = /^\s*\[game_dir:([a-z_]+)\]\s*(.*)$/s;

/** O codigo de um erro de pasta do jogo, ou null se a mensagem nao e desse tipo. */
export function gameDirErrorCode(message: string): string | null {
  return GAME_DIR_ERR.exec(message)?.[1] ?? null;
}

/** files_missing: a lista que o Rust pos no texto ("Faltam arquivos do jogo nesta pasta: a, b. Sem eles ..."). */
export function missingFromMessage(message: string): string | null {
  return /nesta pasta:\s*(.+?)\.\s+Sem eles/.exec(message)?.[1] ?? null;
}

/** O aviso de jogo que fechou ao abrir: o motivo mais concreto primeiro (pasta, causa conhecida, ultimo erro). */
export function earlyExitText(e: EarlyExit, t: Dict): string {
  return tpl(t.toast.earlyCard, { secs: String(e.secs), why: earlyWhy(e, t) });
}

/** So o motivo do "fechou ao abrir" (pasta, causa conhecida, ultimo erro). */
function earlyWhy(e: EarlyExit, t: Dict): string {
  const d = t.toast;
  const why = e.problem ? gameProblemText(e.problem, null, t)
    : e.hint === "pagefile" ? d.earlyPagefile
    : e.hint === "d3d12_runtime" ? d.earlyD3d12
    : e.hint === "outside_program" && e.detail ? tpl(d.earlyOutside, { file: e.detail })
    : e.detail ? tpl(d.earlyDetail, { detail: e.detail })
    : d.earlyNone;
  return why;
}
