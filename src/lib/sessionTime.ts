import type { SessionSummary } from "../api/types";

/** Tempo jogado de verdade (abertura ate o fechamento do jogo), em segundos. Sessoes antigas e logs
 *  importados nao tem o campo: caem na duracao medida (soma das janelas no mundo). */
export function playedSeconds(sm: Pick<SessionSummary, "played_s" | "duration_s">): number {
  return sm.played_s != null && Number.isFinite(sm.played_s) && sm.played_s > 0 ? sm.played_s : Math.max(0, sm.duration_s);
}

/** A sessao tem o tempo jogado gravado (nao e so o medido). */
export function hasPlayed(sm: Pick<SessionSummary, "played_s">): boolean {
  return sm.played_s != null && Number.isFinite(sm.played_s) && sm.played_s > 0;
}
