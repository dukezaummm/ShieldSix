import { useEffect, useState } from "react";
import { api, type Session } from "../api";
import { useStore } from "../state/store";

// cada Session traz todas as amostras: guarda so as ultimas abertas (a mais usada fica no fim do Map)
const CACHE_MAX = 8;
const store = new Map<string, Session>();
const cache = {
  get(id: string): Session | undefined {
    const s = store.get(id);
    if (s) { store.delete(id); store.set(id, s); }
    return s;
  },
  set(id: string, s: Session) {
    store.delete(id);
    store.set(id, s);
    while (store.size > CACHE_MAX) store.delete(store.keys().next().value as string);
  },
  delete(id: string) { store.delete(id); },
};

// uma sessao esquecida (renomeada, apagada) avisa quem a mostra: relê com o nome novo
let gen = 0;
const subs = new Set<() => void>();
function useGen(): number {
  const [g, setG] = useState(gen);
  useEffect(() => {
    const f = () => setG(gen);
    subs.add(f);
    return () => { subs.delete(f); };
  }, []);
  return g;
}

/** Carrega uma sessao pelo id (com cache). Erro vira toast; aqui devolve null (nunca a sessao anterior). */
export function useSession(id: string | null): { session: Session | null; loading: boolean; failed: boolean } {
  const { run } = useStore();
  const g = useGen();
  const [session, setSession] = useState<Session | null>(id ? cache.get(id) ?? null : null);
  const [loading, setLoading] = useState(false);
  const [failedId, setFailedId] = useState<string | null>(null);
  useEffect(() => {
    if (!id) { setSession(null); setLoading(false); return; }
    const hit = cache.get(id);
    if (hit) { setSession(hit); setLoading(false); return; }
    let alive = true;
    setLoading(true);
    // outra sessao: a anterior sai da tela ja (mesma sessao relida depois de renomear: fica ate chegar a nova)
    setSession((cur) => (cur?.summary.id === id ? cur : null));
    void run(() => api.getSession(id)).then((s) => {
      if (!alive) return;
      if (s) cache.set(id, s);
      setSession(s ?? null);
      setFailedId(s ? null : id);
      setLoading(false);
    });
    // trocou de id no meio da carga: a proxima rodada decide o loading de novo
    return () => { alive = false; setLoading(false); };
  }, [id, run, g]);
  return { session, loading, failed: !!id && failedId === id && !session };
}

/** Carrega varias sessoes (comparacao). */
export function useSessions(ids: string[]): Session[] {
  const { run } = useStore();
  const g = useGen();
  const [list, setList] = useState<Session[]>([]);
  const key = ids.join("|");
  useEffect(() => {
    let alive = true;
    void Promise.all(ids.map(async (id) => cache.get(id) ?? (await run(() => api.getSession(id))) ?? null)).then((xs) => {
      if (!alive) return;
      const ok = xs.filter((x): x is Session => x !== null);
      ok.forEach((s) => cache.set(s.summary.id, s));
      setList(ok);
    });
    return () => { alive = false; };
    // ids entra pela chave
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, run, g]);
  return list;
}

export function forgetSession(id: string) {
  cache.delete(id);
  gen++;
  subs.forEach((f) => f());
}
