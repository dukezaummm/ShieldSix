// Nome de exibicao de uma sessao. Os rotulos dos testes de threads ("teste-ryzen-N-...") sao nomes de
// pasta e ids que ficam como estao (sessoes antigas, .bat do kit); so a tela mostra o nome amigavel.
type Names = { session: string; testA: string; testB: string; testC: string };

const looksLikeDate = (l: string) => /^\d{2}\/\d{2}\/\d{4}|^\d{4}-\d{2}-\d{2}/.test(l);

export function sessionDisplayName(label: string, t: Names): string {
  const l = label.trim();
  if (/^teste-ryzen-1(\b|-|$)/i.test(l)) return t.testA;
  if (/^teste-ryzen-2(\b|-|$)/i.test(l)) return t.testB;
  if (/^teste-ryzen-3(\b|-|$)/i.test(l)) return t.testC;
  if (!l || looksLikeDate(l)) return t.session;
  return label;
}
