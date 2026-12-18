import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Sparkles, TriangleAlert, Undo2 } from "lucide-react";
import { api, errorText, quietApi, type ActionResult, type ConsoleChoice, type HeapMb, type HwRec, type OptionsStatus, type StreamBudget } from "../api";
import { tpl, useI18n } from "../i18n";
import { OPT_BY_ID, canWrite, invalidateOptions, kitFree, optLabelsIn, readOptions, tx } from "../lib/larpOptions";
import { pcName } from "../lib/recommend";
import { recText } from "../lib/recText";
import { kitSay, outcomeOf, resultToast } from "../lib/result";
import { activeProfile, nativeGate, profileShortName } from "../lib/tech";
import { useStore } from "../state/store";
import { Modal } from "./Modal";
import { useNativeOffer } from "./NativeOffer";
import { RecBadge } from "./RecBadge";
import "../styles/rec.css";

/** `pic:<id>`: uma linha de imagem sem custo (HwRec.picture), gravada e desfeita como opcao do jogo. */
type Key = "profile" | "quality" | "console" | "stream" | "heap" | "world" | `pic:${string}`;
const picId = (k: Key): string | null => (k.startsWith("pic:") ? k.slice(4) : null);
type Item = { key: Key; what: string; now: string; next: string; prev: string | null; nextRaw: string; tweak?: boolean; why: string; note: string; warn: string; run: () => Promise<ActionResult | undefined> };
/** O que o ultimo "Aplicar RECOMENDADAS" mudou: o valor de antes e o que ele gravou, por item. */
type UndoRec = { at: string; items: { key: Key; prev: string | null; next: string; tweak?: boolean }[] };

const QUALITY_OPT = "settings:upscaler_mode";
/** Densidade de pessoas e de transito (settings.ini, etapa U): gravadas juntas, "crowd|traffic" no Desfazer. */
const WORLD_OPTS = ["settings:crowd_density", "settings:traffic_density"] as const;
const pct = (v: string | null | undefined) => (v ? Number(v.replace("%", "")) : 100);
const UNDO_KEY = "shieldsix.rec.undo";
/** Evento da janela: opcoes do jogo gravadas fora da pagina de Opcoes (ela relê). */
export const OPTIONS_CHANGED = "shieldsix:options-changed";

function loadUndo(): UndoRec | null {
  try { return JSON.parse(localStorage.getItem(UNDO_KEY) ?? "null") as UndoRec | null; } catch { return null; }
}

/** Desfazer de uma opcao (leitura quieta, sem toast cru): "skip" quando nao ha registro do launcher ou o
 *  valor ja mudou depois (nada a voltar: nao e falha); senao o motivo, sem o id interno da opcao. */
type UndoOut = "ok" | "skip" | { fail: string };
async function optUndo(p: () => Promise<OptionsStatus>, lang: "pt" | "en"): Promise<UndoOut> {
  try { await p(); return "ok"; } catch (e) {
    const msg = errorText(e);
    if (/nada para desfazer|nothing to undo|o valor mudou depois/i.test(msg)) return "skip";
    return { fail: optLabelsIn(msg, lang) };
  }
}

/** Uma escrita de opcao do jogo como ActionResult, para o mesmo aviso dos fluxos do kit. */
async function optRun(p: () => Promise<OptionsStatus>, what: string): Promise<ActionResult | undefined> {
  try { await p(); return { ok: true, exit_code: 0, output: what, outcome: "ok", note: null }; } catch { return undefined; }
}

/**
 * "Aplicar RECOMENDADAS": o que este PC deve usar (hw_recommend: placa, VRAM, processador, RAM e
 * Resizable BAR; so o que a placa roda), numa tabela atual -> recomendado so com o que difere, uma caixa
 * por linha. Aplica pelos fluxos que ja existem (perfil do kit, qualidade do upscaler, console, memoria
 * de streaming, heap), um de cada vez, e guarda o valor de antes de cada um para "Desfazer".
 */
export function ApplyRecommended() {
  const { lang, t } = useI18n();
  const r = recText(lang);
  const a = r.a;
  const st = useStore();
  const { kit, profiles, info, game, kitBusy, heapPending, track, toast } = st;
  const offer = useNativeOffer();
  const [open, setOpen] = useState<"apply" | "undo" | null>(null);
  const [off, setOff] = useState<Set<Key>>(new Set());
  const [busy, setBusy] = useState<string | null>(null);
  const [hw, setHw] = useState<HwRec | null>(null);
  const [opts, setOpts] = useState<OptionsStatus | null>(null);
  const [undo, setUndo] = useState<UndoRec | null>(loadUndo);
  // motivos da ultima tentativa de Aplicar que falhou (o modal fica aberto mostrando)
  const [fails, setFails] = useState<string[]>([]);

  // so a leitura pedida por ultimo entra (uma de antes de uma escrita, chegando depois, traria o valor velho)
  const optSeq = useRef(0);
  const readOpts = useCallback(async (keepOnError: boolean) => {
    const n = ++optSeq.current;
    const o = await readOptions().catch(() => undefined);
    if (n !== optSeq.current) return;
    if (o) setOpts(o); else if (!keepOnError) setOpts(null);
  }, []);
  const load = useCallback(async () => {
    const [h] = await Promise.all([quietApi.hwRecommend().catch(() => null), readOpts(false)]);
    setHw(h);
  }, [readOpts]);
  useEffect(() => { void load(); }, [load]);
  // uma acao do kit terminou (ocupado -> livre): rele as opcoes (o estado do kit vem do store)
  const wasBusy = useRef(kitBusy);
  useEffect(() => {
    if (wasBusy.current && !kitBusy) void readOpts(true);
    wasBusy.current = kitBusy;
  }, [kitBusy, readOpts]);
  // uma opcao gravada em outra parte da tela (Essenciais, pagina Opcoes): o "agora" das linhas acompanha
  useEffect(() => {
    const on = () => void readOpts(true);
    window.addEventListener(OPTIONS_CHANGED, on);
    return () => window.removeEventListener(OPTIONS_CHANGED, on);
  }, [readOpts]);

  const qName = (v: string | null | undefined) => (v ? a.q[v] ?? v : a.q.default);
  const picName = (v: string | null) => (v === null ? a.picVal.default : a.picVal[v] ?? v);
  const whatOf = (k: Key) => {
    const id = picId(k);
    if (id) { const o = OPT_BY_ID.get(id); return o ? tx(o.label, lang) : id; }
    return k === "profile" ? a.profile : k === "quality" ? a.quality : k === "console" ? a.console : k === "stream" ? a.stream : k === "world" ? a.world : a.heap;
  };
  const cname = (v: ConsoleChoice) => (v === "series-x" ? t.tech.console.x : t.tech.console.s);
  const sname = (v: string) => (v === "default" ? t.tech.stream.game : tpl(t.tech.stream.mb, { mb: v }));
  const names = t.tech.names as Record<string, string>;
  const gpu = pcName(info, kit, r);
  const whyOf = (code: string) => tpl(r.forPc, { gpu, why: a.hw[code] ?? "" });

  const items = useMemo<Item[]>(() => {
    if (!kit || !profiles || !hw) return [];
    const out: Item[] = [];
    const firstRun = !!kit.needs_first_run;
    const active = activeProfile(profiles, kit);
    const base = hw.why.find((w) => ["rtx", "nvidia", "amd", "intel", "igpu"].includes(w)) ?? "";
    // o primeiro perfil da lista que esta instalacao roda (ou que a build do ShieldSix libera num clique)
    const p = hw.profiles.map((id) => profiles.find((x) => x.id === id)).find((x) => !!x && (x.available || nativeGate(x, kit, offer) === "offer")) ?? null;
    if (p && p.id !== active?.id && !firstRun) {
      const native = !p.available && nativeGate(p, kit, offer) === "offer";
      out.push({
        key: "profile", what: a.profile, now: active ? profileShortName(active, names) : a.noProfile, next: profileShortName(p, names), prev: active?.id ?? null, nextRaw: p.id,
        why: `${whyOf(base)}${hw.why.includes("fg_vram") ? ` ${a.fgOff}` : ""}`,
        note: native ? `${a.nativeNote} ${a.profileNote}` : a.profileNote, warn: "",
        run: () => track(() => (native ? api.nativeInstallApply(p.id) : api.applyProfile(p.id, false))),
      });
    }
    const qo = OPT_BY_ID.get(QUALITY_OPT);
    const qNow = opts?.values[QUALITY_OPT]?.current ?? null;
    // com o tweak desempenho segurando a qualidade: desliga o tweak pelo kit (copia antes) e grava; Desfazer religa
    const held = !!qo && !!opts && kitFree(qo) && opts.tweak_on;
    if (qo && opts && hw.quality && (canWrite(qo, opts) || held) && !opts.running && qNow !== hw.quality) {
      const v = hw.quality;
      out.push({
        key: "quality", what: a.quality, now: qName(qNow), next: qName(v), prev: qNow, nextRaw: v, tweak: held, why: whyOf(base),
        note: held ? `${a.tweakOff} ${a.qualityNote}` : a.qualityNote,
        warn: "", run: async () => {
          if (held) {
            const r = await track(() => api.kitTweak("desempenho", false));
            if (!r?.ok) return r;
          }
          const res = await optRun(() => api.optionsSet(QUALITY_OPT, v), `${a.quality}: ${qName(v)}`);
          // a qualidade nao gravou: o tweak volta a ficar ligado, como estava (como a pagina Opcoes faz)
          if (!res && held) await track(() => api.kitTweak("desempenho", true));
          return res;
        },
      });
    }
    const c = kit.console;
    if (c && hw.console !== c.current && !firstRun && !(hw.console === "series-x" && c.series_x_fit === "blocked")) {
      const v = hw.console;
      const code = hw.why.find((w) => w.startsWith("series_")) ?? "";
      out.push({
        key: "console", what: a.console, now: cname(c.current), next: cname(v), prev: c.current, nextRaw: v, why: whyOf(code), note: t.tech.console.confirmNote,
        warn: v === "series-s" ? a.consoleLower : "",
        run: () => track(() => api.kitConsole(v)),
      });
    }
    const sb = kit.stream_budget;
    // AMD de 9000 MB ou mais com ate 3000 posto: e o remedio dos menus que fecham sozinhos, do jogador (mysetup.rs amd_stream)
    const amdRemedy = !!sb && hw.why.includes("amd_stream") && sb.current !== "default" && Number(sb.current) > 0 && Number(sb.current) <= 3000;
    if (sb && hw.stream_budget !== sb.current && !firstRun && !amdRemedy) {
      const v: StreamBudget = hw.stream_budget;
      const cur = sb.current === "default" ? (sb.effective_mb ?? sb.title_own_mb ?? Infinity) : Number(sb.current);
      out.push({
        key: "stream", what: a.stream, now: sname(sb.current), next: sname(v), prev: sb.current, nextRaw: v, why: whyOf(hw.why.includes("amd_stream") ? "amd_stream" : base), note: t.tech.stream.confirmNote,
        warn: v !== "default" && Number(v) < cur ? a.lower : "",
        run: () => track(() => api.kitStreamBudget(v)),
      });
    }
    const heapNow = heapPending ?? kit.heap_mb ?? null;
    if (hw.heap_mb && hw.heap_mb !== heapNow) {
      const v: HeapMb = hw.heap_mb;
      out.push({
        key: "heap", what: a.heap, now: heapNow ? `${heapNow} MB` : a.unknown, next: `${v} MB`, prev: heapNow ? String(heapNow) : null, nextRaw: String(v),
        why: tpl(r.forPc, { gpu, why: v === 1024 ? r.why.heap1024 : r.why.heap2048 }), note: a.heapNote, warn: "",
        run: async () => {
          const res = await track(() => api.setHeap(v));
          if (res?.ok) st.setHeapPending(v);
          return res;
        },
      });
    }
    // processador abaixo do alvo do jogo: menos pessoas e carros (so baixa, nunca sobe o que o usuario ja baixou)
    const wo = WORLD_OPTS.map((id) => OPT_BY_ID.get(id));
    if (hw.world_density && opts && !opts.running && wo.every((o) => !!o && canWrite(o, opts))) {
      const v = hw.world_density;
      const cur = WORLD_OPTS.map((id) => opts.values[id]?.current ?? null);
      if (cur.some((c) => pct(c) > pct(v))) {
        const show = (c: string | null) => c ?? "100%";
        const next = cur.map((c) => (pct(c) > pct(v) ? v : c ?? ""));
        out.push({
          key: "world", what: a.world, now: cur.map(show).join(" / "), next: next.map((c) => c || "100%").join(" / "), prev: cur.map((c) => c ?? "").join("|"), nextRaw: next.join("|"),
          why: whyOf("cpu_threads"), note: a.worldNote, warn: "",
          run: () => optRun(() => api.optionsApply(WORLD_OPTS.flatMap((id, i) => (next[i] !== (cur[i] ?? "") ? [{ id, op: "set" as const, value: next[i] }] : []))), `${a.world}: ${v}`),
        });
      }
    }
    // imagem sem custo: so a linha cujo valor de agora as regras deixam de fora (nunca sobe o custo)
    for (const pr of hw.picture ?? []) {
      const o = OPT_BY_ID.get(pr.id);
      if (!o || !opts || opts.running || !canWrite(o, opts)) continue;
      const raw = opts.values[pr.id]?.current ?? null;
      const cur = raw === null || raw === "" || raw === "default" ? null : raw;
      // numeros pelo valor: 1.0 e 0.30 contam como 1 e 0.3
      const num = (x: string | null) => (x !== null && x.trim() !== "" && !isNaN(Number(x)) ? Number(x) : null);
      if (pr.keep.some((k) => k === cur || (num(k) !== null && num(k) === num(cur)))) continue;
      out.push({
        key: `pic:${pr.id}`, what: tx(o.label, lang), now: picName(cur), next: picName(pr.value), prev: cur, nextRaw: pr.value,
        why: tpl(r.forPc, { gpu, why: a.picWhy[pr.id] ?? "" }), note: a.picNote, warn: "",
        run: () => optRun(() => api.optionsSet(pr.id, pr.value), `${tx(o.label, lang)}: ${picName(pr.value)}`),
      });
    }
    return out;
  }, [kit, profiles, info, offer, heapPending, hw, opts, lang]); // eslint-disable-line react-hooks/exhaustive-deps

  // Desfazer: so os itens que ainda estao no valor que o Aplicar gravou
  const undoItems = useMemo(() => {
    if (!undo || !kit) return [];
    const nowOf = (k: Key): string | null => {
      if (k === "profile") return profiles ? activeProfile(profiles, kit)?.id ?? null : null;
      if (k === "quality") return opts?.values[QUALITY_OPT]?.current ?? null;
      if (k === "console") return kit.console?.current ?? null;
      if (k === "stream") return kit.stream_budget?.current ?? null;
      if (k === "world") return WORLD_OPTS.map((id) => opts?.values[id]?.current ?? "").join("|");
      const pid = picId(k);
      if (pid) { const c = opts?.values[pid]?.current ?? null; return c === "default" || c === "" ? null : c; }
      return String(heapPending ?? kit.heap_mb ?? "");
    };
    return undo.items.filter((i) => nowOf(i.key) === i.next && (i.key !== "heap" || i.prev === "1024" || i.prev === "2048"));
  }, [undo, kit, profiles, opts, heapPending]);

  const picked = items.filter((i) => !off.has(i.key));
  const blocked = game.running || kitBusy || !!busy;
  // a pagina de Opcoes (e o topo Essenciais em Tecnologias) relê os arquivos: a qualidade pode ter mudado
  const refresh = () => {
    invalidateOptions();
    window.dispatchEvent(new Event(OPTIONS_CHANGED));
    return Promise.all([st.refreshKit(), st.refreshProfiles(), st.refreshInfo(), st.refreshRebuild(), load()]);
  };

  const go = async () => {
    if (blocked || !picked.length) return;
    setFails([]);
    let ok = 0;
    let fail = 0;
    const why: string[] = [];
    const done: UndoRec["items"] = [];
    for (const [i, it] of picked.entries()) {
      setBusy(tpl(a.applying, { i: i + 1, n: picked.length, what: it.what }));
      const res = await it.run();
      // sem resultado o erro ja foi para o toast (api); no modal fica so o item
      if (!res) { fail++; why.push(it.what); continue; }
      const m = resultToast(res, t, it.what, it.next);
      toast(m.text, m.kind);
      if (outcomeOf(res) === "fail") { fail++; why.push(m.text); }
      else { ok++; done.push({ key: it.key, prev: it.prev, next: it.nextRaw, tweak: it.tweak }); }
    }
    // tudo certo: o modal fecha ja (a releitura do estado do kit pode levar alguns segundos e, no meio
    // dela, o modal ficava aberto mostrando "nada a aplicar"); com falha fica aberto com o motivo
    if (!fail) { setOpen(null); setOff(new Set()); }
    else setFails(why);
    if (done.length) {
      // mescla com o registro anterior por item: um Aplicar novo nao apaga o Desfazer de outro item; no
      // mesmo item, se ele partiu do valor que o Aplicar anterior gravou, o Desfazer volta ao valor original
      const old = loadUndo()?.items ?? [];
      const merged = done.map((d) => {
        const o = old.find((x) => x.key === d.key);
        return o && o.next === d.prev ? { ...d, prev: o.prev, tweak: d.tweak || o.tweak } : d;
      });
      const rec: UndoRec = { at: new Date().toISOString(), items: [...old.filter((x) => !done.some((d) => d.key === x.key)), ...merged] };
      localStorage.setItem(UNDO_KEY, JSON.stringify(rec));
      setUndo(rec);
    }
    await refresh();
    setBusy(null);
    toast(fail ? tpl(a.doneFail, { ok, fail }) : tpl(a.done, { n: ok }), fail ? "warn" : "ok");
  };

  const goUndo = async () => {
    if (blocked || !undoItems.length) return;
    let ok = 0;
    let fail = 0;
    const left: UndoRec["items"] = [];
    for (const [i, u] of undoItems.entries()) {
      const what = whatOf(u.key);
      const pid = picId(u.key);
      setBusy(tpl(a.applying, { i: i + 1, n: undoItems.length, what }));
      // ok: voltou; skip: nada a voltar (sem registro ou o valor ja mudou por fora), nao conta como falha
      let out: UndoOut;
      const kitOut = (res: ActionResult | undefined): UndoOut => {
        if (res && outcomeOf(res) !== "fail") return "ok";
        if (!res) return { fail: "" }; // o erro ja foi para o toast (api)
        return { fail: resultToast(res, t, what).text };
      };
      if (pid) out = await optUndo(() => quietApi.optionsApply([u.prev ? { id: pid, op: "set" as const, value: u.prev } : { id: pid, op: "default" as const }]), lang);
      else if (u.key === "profile") out = u.prev ? kitOut(await track(() => api.applyProfile(u.prev!, false))) : "skip";
      else if (u.key === "quality") {
        out = u.tweak ? kitOut(await track(() => api.kitTweak("desempenho", true))) : await optUndo(() => quietApi.optionsReset([QUALITY_OPT], "previous"), lang);
      }
      else if (u.key === "console") out = u.prev ? kitOut(await track(() => api.kitConsole(u.prev as ConsoleChoice))) : "skip";
      else if (u.key === "stream") out = u.prev ? kitOut(await track(() => api.kitStreamBudget(u.prev as StreamBudget))) : "skip";
      else if (u.key === "world") {
        // o valor de antes de cada uma; vazio = linha fora (o padrao do jogo)
        const prev = (u.prev ?? "|").split("|");
        out = await optUndo(() => quietApi.optionsApply(WORLD_OPTS.map((id, i) => (prev[i] ? { id, op: "set" as const, value: prev[i] } : { id, op: "default" as const }))), lang);
      }
      else if (!u.prev) out = "skip";
      else {
        const v = Number(u.prev) as HeapMb;
        const res = await track(() => api.setHeap(v));
        if (res?.ok) st.setHeapPending(v);
        out = kitOut(res);
      }
      if (out === "ok") ok++;
      else if (out !== "skip") {
        fail++;
        left.push(u);
        // o texto do kit ja vem com o nome do item (resultToast); o da opcao ganha o nome aqui
        if (out.fail) toast(out.fail.startsWith(what) ? out.fail : `${what}: ${kitSay(out.fail, t)}`, "error");
      }
    }
    // o modal fecha ja: o motivo de cada falha foi para o toast e a releitura do kit vem depois
    setOpen(null);
    // so falha de verdade continua no registro (com o Desfazer); voltou ou nada a voltar sai
    if (left.length) {
      const rec: UndoRec = { at: undo?.at ?? new Date().toISOString(), items: left };
      localStorage.setItem(UNDO_KEY, JSON.stringify(rec));
      setUndo(rec);
    } else {
      localStorage.removeItem(UNDO_KEY);
      setUndo(null);
    }
    await refresh();
    setBusy(null);
    // so falha de verdade e amarelo; nada a voltar (tudo "skip") e um aviso neutro
    toast(fail ? tpl(a.undoPart, { ok, fail }) : ok ? a.undone : a.undoSkip, fail ? "warn" : ok ? "ok" : "info");
  };

  const flip = (k: Key) => {
    const n = new Set(off);
    if (n.has(k)) n.delete(k); else n.add(k);
    setOff(n);
  };
  const ram = info?.ram_gb ? `${Math.round(info.ram_gb)} GB` : a.unknown;
  const vram = kit?.gpu?.vram_mb ?? info?.vram_mb ?? null;
  const hwLine = tpl(a.hwLine, { gpu, vram: vram ? `${Math.round(vram / 1024)} GB` : a.unknown, ram, cpu: info?.threads ?? "-" }) + (hw?.rebar ? ` ${a.rebarOn}` : "");

  return (
    <>
      <span className="ar-bar">
        <button type="button" className="btn primary ar-big" disabled={!kit || !profiles || !hw} onClick={() => { setFails([]); setOpen("apply"); }}>
          <Sparkles size={15} aria-hidden />{a.big}{items.length > 0 && <span className="ar-n">{items.length}</span>}
        </button>
        {undoItems.length > 0 && (
          <button type="button" className="btn sub sm" disabled={blocked} onClick={() => setOpen("undo")}>
            <Undo2 size={13} aria-hidden />{a.undo}
          </button>
        )}
      </span>
      {open === "apply" && (
        <Modal
          title={items.length ? a.title : a.none} onClose={() => { if (!busy) setOpen(null); }}
          onConfirm={items.length ? () => void go() : undefined} confirmLabel={a.apply}
          busy={blocked || !picked.length} tone={picked.some((i) => i.warn) ? "warn" : "normal"}
        >
          <p className="sub small">{hwLine}</p>
          {!items.length ? <p className="sub">{a.noneLead}</p> : (
            <>
              <p className="sub small">{a.lead}</p>
              <table className="diff ar-table">
                <thead>
                  <tr><th aria-hidden /><th>{a.colWhat}</th><th>{a.colNow}</th><th aria-hidden /><th>{a.colNext}</th></tr>
                </thead>
                <tbody>
                  {items.map((i) => (
                    <tr key={i.key} className={off.has(i.key) ? "same" : ""}>
                      <td><input type="checkbox" checked={!off.has(i.key)} disabled={!!busy} onChange={() => flip(i.key)} aria-label={`${i.what}: ${i.now} → ${i.next}`} /></td>
                      <th>{i.what}</th>
                      <td>{i.now}</td>
                      <td aria-hidden>{"→"}</td>
                      <td><b>{i.next}</b> <RecBadge why={i.why} /></td>
                    </tr>
                  ))}
                </tbody>
              </table>
              <ul className="ar-notes">
                {items.filter((i) => !off.has(i.key)).map((i) => (
                  <li key={i.key}>
                    <b>{i.what}:</b> {i.why}
                    {i.warn && <span className="warn small ar-warn"><TriangleAlert size={12} aria-hidden /> {i.warn}</span>}
                    <span className="muted"> {i.note}</span>
                  </li>
                ))}
              </ul>
              <p className="sub small">{a.safety}</p>
              {game.running && <p className="warn small" role="alert"><TriangleAlert size={12} aria-hidden /> {a.gameOpen}</p>}
              {busy && <p className="sub small" role="status">{busy}</p>}
              {!busy && fails.length > 0 && (
                <div className="warn small" role="alert"><TriangleAlert size={12} aria-hidden /> {a.applyFail}<ul>{fails.map((f) => <li key={f}>{f}</li>)}</ul></div>
              )}
            </>
          )}
        </Modal>
      )}
      {open === "undo" && (
        <Modal
          title={a.undoTitle} onClose={() => { if (!busy) setOpen(null); }}
          onConfirm={() => void goUndo()} confirmLabel={a.undoApply} busy={blocked || !undoItems.length}
        >
          <p className="sub small">{a.undoLead}</p>
          <table className="diff ar-table">
            <thead><tr><th>{a.colWhat}</th><th>{a.colNow}</th><th aria-hidden /><th>{a.colPrev}</th></tr></thead>
            <tbody>
              {undoItems.map((u) => {
                const what = whatOf(u.key);
                const show = (v: string | null) => {
                  if (picId(u.key)) return picName(v);
                  if (u.key === "profile") { const p = profiles?.find((x) => x.id === v); return p ? profileShortName(p, names) : a.noProfile; }
                  if (u.key === "quality") return qName(v);
                  if (u.key === "console") return v ? cname(v as ConsoleChoice) : a.unknown;
                  if (u.key === "stream") return v ? sname(v) : a.unknown;
                  if (u.key === "world") return (v ?? "|").split("|").map((c) => c || "100%").join(" / ");
                  return v ? `${v} MB` : a.unknown;
                };
                return <tr key={u.key}><th>{what}</th><td>{show(u.next)}</td><td aria-hidden>{"→"}</td><td><b>{show(u.prev)}</b></td></tr>;
              })}
            </tbody>
          </table>
          {game.running && <p className="warn small" role="alert"><TriangleAlert size={12} aria-hidden /> {a.gameOpen}</p>}
          {busy && <p className="sub small" role="status">{busy}</p>}
        </Modal>
      )}
    </>
  );
}
