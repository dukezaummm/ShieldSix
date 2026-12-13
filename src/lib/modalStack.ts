/** Pilha dos dialogos abertos: so o de cima trata Esc, Enter e Tab (dois modais nao brigam). */
const stack: symbol[] = [];

/** Registra um dialogo aberto; devolve a funcao que o tira da pilha. */
export function pushModal(token: symbol): () => void {
  stack.push(token);
  return () => {
    const i = stack.lastIndexOf(token);
    if (i >= 0) stack.splice(i, 1);
  };
}

/** O dialogo e o de cima da pilha (o unico que recebe teclas). */
export function isTopModal(token: symbol): boolean {
  return stack.length > 0 && stack[stack.length - 1] === token;
}
