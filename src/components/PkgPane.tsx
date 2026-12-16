// Arquivos de terceiros da build do ShieldSix (Agility, DLSS, FSR, XeSS e opcionais): estado por SHA-256
// e baixar so no clique, do site de cada fabricante. Um arquivo que ja existe nunca e trocado.
// A mesma lista em card do assistente (A4): nome, fabricante, selo Falta/Baixando NN%/OK e barra.
import { useCallback, useEffect, useState } from "react";
import { Download, RotateCcw } from "lucide-react";
import { api, type PkgItem, type RuntimeOutcome } from "../api";
import { DICTS, tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";
import type { BadgeKind } from "./Badge";
import { ListRow } from "./ListRow";
import { RT_TXT } from "./RuntimesPane";

export function usePkgs() {
  const { run } = useStore();
  const [items, setItems] = useState<PkgItem[] | null>(null);
  const load = useCallback(async () => setItems((await run(api.pkgStatus)) ?? null), [run]);
  useEffect(() => { void load(); }, [load]);
  return { items, load };
}

/** Os obrigatorios que faltam (vazio = tudo no lugar ou sem raiz). */
export const pkgMissing = (items: PkgItem[] | null) => (items ?? []).filter((i) => i.required && i.status === "missing");

export type PkgRowState = { phase: "wait" | "dl" | "done" | "fail"; pct?: number | null; why?: string };

/** Baixa os obrigatorios que faltam, um de cada vez, com a barra de cada um (o backend diz quanto ja veio). */
export function usePkgDownload(pkgs: { items: PkgItem[] | null; load: () => Promise<void> }, onDone?: (r: RuntimeOutcome[]) => void) {
  const { lang } = useI18n();
  const { track, refreshKit, refreshProfiles, info } = useStore();
  const [rt, setRt] = useState<Record<string, PkgRowState>>({});
  const [busy, setBusy] = useState(false);
  const downloadPackages = async (todo: string[]) => {
    if (!todo.length) return;
    setBusy(true);
    setRt(Object.fromEntries(todo.map((x) => [x, { phase: "wait" } as PkgRowState])));
    const iv = window.setInterval(() => {
      void api.pkgProgress().then((p) => {
        if (!p) return;
        const pct = p.total ? Math.min(100, Math.round((p.done / p.total) * 100)) : null;
        setRt((m) => (m[p.id]?.phase === "dl" ? { ...m, [p.id]: { phase: "dl", pct } } : m));
      }).catch(() => { /* so a barra fica parada */ });
    }, 300);
    const all: RuntimeOutcome[] = [];
    try {
      for (const x of todo) {
        setRt((m) => ({ ...m, [x]: { phase: "dl", pct: null } }));
        const r = await track(() => api.pkgInstall([x]));
        const out = r?.find((y) => y.id === x);
        if (out) all.push(out);
        setRt((m) => ({ ...m, [x]: out?.ok ? { phase: "done" } : { phase: "fail", why: pkgFailText(out?.code, lang) } }));
      }
    } finally {
      window.clearInterval(iv);
      setBusy(false);
      // um pacote baixado libera perfis (Tecnologias, Inicio): o estado do kit e os perfis acompanham
      // (sem o kit no lugar, como no comeco do assistente, nao ha estado para ler: sem toast de erro)
      await Promise.all([pkgs.load(), ...(info?.kit_found ? [refreshKit(), refreshProfiles()] : [])]);
      onDone?.(all);
    }
  };
  const failed = Object.values(rt).some((x) => x.phase === "fail");
  const downloadMissing = () => downloadPackages(pkgMissing(pkgs.items).map((i) => i.id));
  return { rt, busy, failed, downloadMissing, downloadPackages };
}

/** O motivo de uma falha de download em texto de gente (nunca o erro cru do backend). */
export function pkgFailText(code: string | undefined, lang: "pt" | "en"): string {
  if (code === "bad_signature") return DICTS[lang].upd.pkgBadSig;
  const r = RT_TXT[lang].results;
  return (code && r[code]) || r.failed;
}

/** Selo de uma linha: Falta / Na fila / Baixando NN% / OK / Falhou. */
export function usePkgBadge() {
  const { t } = useI18n();
  const o = t.onboard;
  return (i: PkgItem, s: PkgRowState | undefined): { text: string; kind: BadgeKind; pct?: number | null; why?: string } => {
    if (s?.phase === "dl") return { text: s.pct != null ? tpl(o.rtPct, { pct: s.pct }) : o.rtPill.dl, kind: "cyan", pct: s.pct ?? null };
    if (s?.phase === "wait") return { text: o.rtPill.wait, kind: "muted" };
    if (s?.phase === "fail") return { text: o.rtPill.fail, kind: "bad", why: s.why };
    if (i.status === "ok" || s?.phase === "done") return { text: o.rtPill.ok, kind: "ok" };
    if (i.status === "other") return { text: o.rtPill.other, kind: "muted" };
    return { text: o.rtPill.missing, kind: "warn" };
  };
}

/** Lista completa (Atualizacoes): todos os arquivos, opcionais marcados, e o botao grande dos que faltam. */
export function PkgList({ pkgs }: { pkgs: { items: PkgItem[] | null; load: () => Promise<void> } }) {
  const { t } = useI18n();
  const o = t.onboard;
  const { game, kitBusy } = useStore();
  const dl = usePkgDownload(pkgs);
  const badgeOf = usePkgBadge();
  const items = pkgs.items;
  // um download que comecou antes (a tela foi trocada e voltou): o loop segue no fundo e o kit fica
  // ocupado; o botao fica travado e diz "Baixando" enquanto o backend relata um pacote em andamento
  const [bgDl, setBgDl] = useState(false);
  useEffect(() => {
    if (!kitBusy || dl.busy) { setBgDl(false); return; }
    let live = true;
    const look = () => { void api.pkgProgress().then((p) => { if (live) setBgDl(!!p); }, () => undefined); };
    look();
    const iv = window.setInterval(look, 1000);
    return () => { live = false; window.clearInterval(iv); };
  }, [kitBusy, dl.busy]);
  if (!items) return null;
  const missing = pkgMissing(items);
  return (
    <div className="pkg-box">
      <div className="onb-list pkg-cards">
        {items.map((i) => {
          const b = badgeOf(i, dl.rt[i.id]);
          const sub = b.why ?? `${i.publisher}${i.required ? "" : ` · ${o.rtOptional}`}`;
          return (
            <ListRow key={i.id} name={i.title} sub={sub} badge={b.text} kind={b.kind} pct={b.pct}>
              {i.id === "dlss-int8" && i.status === "missing" && (
                <button type="button" className="btn sub sm" disabled={dl.busy || kitBusy || game.running}
                  onClick={() => void dl.downloadPackages([i.id])}>
                  <Download size={14} aria-hidden />{t.tech.pkgGet}
                </button>
              )}
            </ListRow>
          );
        })}
      </div>
      {missing.length > 0 && (
        <button type="button" className="onb-cta pkg-cta" disabled={dl.busy || kitBusy || game.running} onClick={() => void dl.downloadMissing()}>
          {dl.failed && !dl.busy ? <RotateCcw size={17} aria-hidden /> : <Download size={17} aria-hidden />}
          {dl.busy || bgDl ? o.rtDownloading : dl.failed ? o.rtRetry : o.rtDownload}
        </button>
      )}
    </div>
  );
}
