// Aviso, dentro da tela, de que os arquivos do kit mudaram (kit atualizado ou build do ShieldSix posta):
// quem guarda algo lido do kit (a oferta da build nativa) rele.
const EVENT = "shieldsix:kit-files";

export function kitFilesChanged(): void {
  window.dispatchEvent(new Event(EVENT));
}

/** Chama `f` a cada aviso; devolve o cancelamento. */
export function onKitFilesChanged(f: () => void): () => void {
  window.addEventListener(EVENT, f);
  return () => window.removeEventListener(EVENT, f);
}
