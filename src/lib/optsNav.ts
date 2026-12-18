// Abrir a tela de Opcoes direto numa aba (Inicio: resumo do perfil; Tecnologias: atalho de upscaling e
// quadros). A aba pedida fica na sessao e a tela de Opcoes le uma vez ao abrir.
const KEY = "shieldsix.opts.tab";

export function openOptionsAt(setTab: (t: "opts") => void, tab: string): void {
  try { sessionStorage.setItem(KEY, tab); } catch { /* sem sessionStorage: abre na primeira aba */ }
  setTab("opts");
}

/** A aba pedida por outra tela (e esquece o pedido), ou null. */
export function takeOptionsTab(): string | null {
  try {
    const v = sessionStorage.getItem(KEY);
    sessionStorage.removeItem(KEY);
    return v;
  } catch { return null; }
}
