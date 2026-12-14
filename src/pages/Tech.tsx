import { Fragment, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { Check, ChevronDown, Cpu, Lock, TriangleAlert, X } from "lucide-react";
import { api, type HeapMb, type KitStatus, type KitTweak, type Profile } from "../api";
import { BuildBadge } from "../components/BuildBadge";
import { ConsolePane } from "../components/Console";
import { Modal } from "../components/Modal";
import { nativeGateText, useNativeOffer } from "../components/NativeOffer";
import { ProfileConfirm, profileHelp, profileLine } from "../components/ProfileConfirm";
import { OptiTutorial } from "../components/OptiTutorial";
import { PkgGet } from "../components/PkgGet";
import { FRow, PageHead, Pane, SetRow } from "../components/Panel";
import { NotReady } from "../components/NotReady";
import { RebuildBanner } from "../components/Rebuild";
import { Seg } from "../components/Seg";
import { Skeleton } from "../components/Skeleton";
import { StreamBudgetPane } from "../components/StreamBudget";
import { Switch } from "../components/Switch";
import { Tooltip } from "../components/Tooltip";
import { tpl, useI18n, type Dict } from "../i18n";
import { blockText } from "../lib/block";
import { outcomeOf, resultToast } from "../lib/result";
import { humanizeKit } from "../lib/kitText";
import { useLocal } from "../lib/useLocal";
import {
  TECH, activeProfile, currentStack, isOptiProfile, nativeGate, profileShortName, profileStack, byProfileNumber, type Slot, type Stack,
} from "../lib/tech";
import { fgVramTight, isNvidia, stackFor } from "../lib/gpu";
import { heapRec, profileRec } from "../lib/recommend";
import { recText } from "../lib/recText";
import { OptionsEssentials } from "./OptionsLazy";
import { ApplyRecommended } from "../components/ApplyRecommended";
import { RecBadge } from "../components/RecBadge";
import { XessRow } from "../components/XessRow";
import { KitPrepNote } from "../components/KitPrepNote";
import { optiNotes } from "../lib/optiscaler";
import { useStore } from "../state/store";

type T = Dict["tech"];
const isBool = (v: unknown): v is boolean => typeof v === "boolean";

/** Nome curto e linha unica do perfil (traduzidos pelo numero; senao, o titulo do kit ate o ":"). */
function human(p: Profile, t: T): { name: string; line: string } {
  return { name: profileShortName(p, t.names as Record<string, string>), line: profileLine(p, t) };
}

/** Ajuda do cartao "Em uso": o que a tecnologia faz e o que cada opcao quer dizer. */
function tileHelp(k: "up" | "fg" | "lat", t: T): string {
  const h = t.help;
  if (k === "up") return [h.up, h.sr, h.dlss, h.fsr].join("\n\n");
  if (k === "fg") return [h.fg, h.xefg, h.dlssfg, h.mvfg, h.fsrfg].join("\n\n");
  return [h.lat, h.xell, h.reflex].join("\n\n");
}

/** Chips curtos do perfil: so o que liga; latencia so quando e XeLL (o Reflex nao muda entre perfis). */
function chipsOf(st: Stack): Slot[] {
  return [st.up, st.fg, ...(st.lat.intel ? [st.lat] : [])].filter((s) => s.label !== null);
}

function modeLabel(m: string | null | undefined, t: T): string | null {
  if (!m) return null;
  const key = m.trim().toLowerCase().replace(/[\s-]+/g, "_");
  return (t.modes as Record<string, string>)[key] ?? m.charAt(0).toUpperCase() + m.slice(1);
}

/** Um valor do settings.ini como texto: "default" e o padrao do LARP, numero com a virgula do idioma. */
function iniText(v: string | null | undefined, t: T, mode: boolean): string {
  if (v === null || v === undefined || v === "") return t.tweak.none;
  if (v.trim().toLowerCase() === "default") return t.tweak.larpDefault;
  if (mode) return v.trim().toLowerCase() === "balanced" ? t.tweak.balanced : modeLabel(v, t) ?? v;
  return v.trim().replace(".", t.tweak.dec);
}

/** Ajuste extra de desempenho: fora dos perfis, liga com confirmacao (reduz graficos), desliga devolvendo o que estava. */
function TweakPane({ kit, locked }: { kit: KitStatus | null; locked: boolean }) {
  const { t } = useI18n();
  const tt = t.tech;
  const tw = tt.tweak;
  const { track, toast, refreshKit } = useStore();
  const [ask, setAsk] = useState(false);
  const [busy, setBusy] = useState(false);
  // o que o kit acabou de gravar: a chave fica na posicao nova ate a releitura do estado chegar
  const [want, setWant] = useState<boolean | null>(null);
  // um estado do kit novo chegou: ele manda (o valor otimista sai)
  useEffect(() => { setWant(null); }, [kit]);
  const tweak: KitTweak | null = kit?.tweaks?.find((x) => x.name === "desempenho") ?? null;
  const firstRun = !!kit?.needs_first_run;
  const disabled = !kit || !tweak || firstRun || locked || busy;
  const v = tweak?.values ?? {};
  const prev = tweak?.previous ?? {};

  const run = async (on: boolean) => {
    setBusy(true);
    const r = await track(() => api.kitTweak("desempenho", on));
    setBusy(false);
    setAsk(false);
    if (r) {
      const m = resultToast(r, t, tw.label, on ? tt.on : tt.off);
      toast(m.text, m.kind);
      if (outcomeOf(r) !== "fail") setWant(on);
      // o valor otimista sai quando um estado do kit novo chegar (uma releitura descartada pela sequencia
      // ou que falhou nao faz a selecao piscar no valor antigo)
      await refreshKit();
    }
  };
  const flip = (on: boolean) => {
    if (disabled) return;
    if (on) setAsk(true);
    else void run(false);
  };

  const state = !kit ? null
    : !tweak ? tw.needKit
    : firstRun ? tw.firstRun
    : tweak.on ? tw.on
    : tpl(tw.off, { mode: iniText(v.upscaler_mode, tt, true), lod: iniText(v.object_detail_distance, tt, false) });

  // ligado: o que desligar devolve, na mesma linha do estado (inteiro no title)
  const back = !tweak?.on ? null
    : tweak.previous_recorded
      ? tpl(tw.offBack, { mode: iniText(prev.upscaler_mode, tt, true), lod: iniText(prev.object_detail_distance, tt, false) })
      : tw.byHand;

  // o modal fica fora do painel: o backdrop-filter do .pane prenderia o position: fixed dentro dele
  return (
    <>
    <Pane className="a-tweak">
      {!kit ? <Skeleton h={48} /> : (
        <SetRow inline title={tw.title} help={tw.help} desc={tw.desc}>
          <div className="tset-c"><Switch on={want ?? !!tweak?.on} label={tw.label} disabled={disabled} onChange={flip} /></div>
          {state && (
            <p className={`tset-s ${tweak?.on ? "tw-on" : "muted"}`} role="status" title={[state, back].filter(Boolean).join(" ")}>
              {tweak?.on && <Check size={12} aria-hidden />}{state}{back && <span className="tset-x"> {back}</span>}
            </p>
          )}
        </SetRow>
      )}
    </Pane>
      {ask && tweak && (
        <Modal title={tw.confirmTitle} tone="warn" confirmLabel={tw.apply} busy={busy} onClose={() => setAsk(false)} onConfirm={() => void run(true)}>
          <p className="warn small"><TriangleAlert size={12} aria-hidden /> {tw.confirmLead}</p>
          <table className="diff">
            <tbody>
              {[
                { k: tw.mode, from: iniText(v.upscaler_mode, tt, true), to: tw.balanced },
                { k: tw.lod, from: iniText(v.object_detail_distance, tt, false), to: iniText("0.5", tt, false) },
              ].map((c) => (
                <tr key={c.k} className={c.from === c.to ? "same" : ""}>
                  <th>{c.k}</th>
                  <td>{c.from}</td>
                  <td aria-hidden>{"→"}</td>
                  <td><b>{c.from === c.to ? tt.same : c.to}</b></td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="sub small">{tw.confirmNote}</p>
        </Modal>
      )}
    </>
  );
}

/** Cartoes que vao para a coluna mais curta (0 = esquerda, com Perfis; 1 = direita, com Em uso). */
type Card = "gpu" | "tweak" | "mem";
const CARDS: Card[] = ["gpu", "tweak", "mem"];
type Place = Record<Card, 0 | 1>;
const PLACE0: Place = { gpu: 1, tweak: 1, mem: 0 };
const GAP = 24;

/** Altura natural do painel (sem o esticar da coluna): ultimo filho + padding de baixo. Sem a lista aberta
 *  de indisponiveis, para abrir e fechar a lista nao trocar os cartoes de coluna. */
function natural(el: HTMLElement | null): number {
  if (!el) return 0;
  const last = el.lastElementChild as HTMLElement | null;
  const cs = getComputedStyle(el);
  const top = el.getBoundingClientRect().top;
  // .fill estica com a coluna (space-between empurra o ultimo filho para baixo): mede a soma dos filhos, nao a posicao
  const outer = (c: Element) => { const s = getComputedStyle(c); return c.getBoundingClientRect().height + parseFloat(s.marginTop) + parseFloat(s.marginBottom); };
  const bottom = !last ? top + parseFloat(cs.paddingTop)
    : last.classList.contains("fill")
      ? last.getBoundingClientRect().top + Array.from(last.children).reduce((a, c) => a + outer(c), 0) + parseFloat(getComputedStyle(last).marginBottom)
      : last.getBoundingClientRect().bottom + parseFloat(getComputedStyle(last).marginBottom);
  const open = el.querySelector<HTMLElement>("#th-blocked");
  return bottom - top + parseFloat(cs.paddingBottom) + parseFloat(cs.borderBottomWidth) - (open ? open.offsetHeight + 6 : 0);
}

/** Melhor divisao dos cartoes entre as colunas: menor diferenca de altura; "Sua placa" prefere a direita (junto de Em uso). */
function pickCols(h: Record<"prof" | "use" | Card, number>): Place {
  let best = PLACE0;
  let cost = Infinity;
  for (let m = 0; m < 8; m++) {
    const p: Place = { gpu: (m & 1) as 0 | 1, tweak: ((m >> 1) & 1) as 0 | 1, mem: ((m >> 2) & 1) as 0 | 1 };
    let l = h.prof;
    let r = h.use;
    for (const k of CARDS) { if (p[k]) r += GAP + h[k]; else l += GAP + h[k]; }
    const c = Math.abs(l - r) + (p.gpu ? 0 : 40);
    if (c < cost) { cost = c; best = p; }
  }
  return best;
}

export function Tech() {
  const { t, lang } = useI18n();
  const tt = t.tech;
  const rt = recText(lang);
  const { kit, profiles, profilesUnread, retryProfiles, info, game, track, kitBusy, heapPending, setHeapPending, refreshKit, toast } = useStore();
  // o status do kit nao respondeu e nao ha lista lida: profiles fica nulo no store (carregando, nunca
  // "tudo Indisponivel"); o store rele sozinho e, se desistir, a tela diz por que e oferece "Tentar de novo"
  const unreadWhy = profilesUnread?.stuck
    ? humanizeKit(profilesUnread.why, t.tech.caps as Record<string, string>, t.kitText, t.kitText.say.prepFail).trim() || t.kitText.say.prepFail
    : "";
  // a troca de perfil sempre pergunta antes (ProfileConfirm); nada e aplicado no clique da linha
  const [confirm, setConfirm] = useState<Profile | null>(null);
  const [optiTut, setOptiTut] = useState(false);
  const [heapAsk, setHeapAsk] = useState<HeapMb | null>(null);
  const [busy, setBusy] = useState(false);
  const [showBlocked, setShowBlocked] = useState(false);
  const [adv, setAdv] = useLocal<boolean>("shieldsix.tech.adv", false, isBool);
  const list = useRef<HTMLDivElement>(null);
  const cols = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<Place>(PLACE0);

  const sorted = profiles ? byProfileNumber(profiles) : null;
  // bloqueado so pela build nativa, e a do kit serve para este larp.exe: escolhivel (instala e aplica num clique)
  const offer = useNativeOffer();
  const offered = (p: Profile) => nativeGate(p, kit, offer) === "offer";
  const ready = sorted?.filter((p) => p.available || offered(p)) ?? null;
  const blocked = sorted?.filter((p) => !p.available && !offered(p)) ?? [];
  const active = activeProfile(profiles, kit);
  const nvidia = isNvidia(info, kit);
  // o selo "Recomendado" da lista: o mesmo calculo do assistente e da linha XeSS (lib/recommend)
  const rec = profileRec(profiles, kit, info, offer, rt);
  const hRec = heapRec(kit, info, rt);
  // DLSS e Reflex so sao afirmados em placa NVIDIA
  const now = stackFor(currentStack(kit, active), nvidia);
  const locked = game.running || busy || kitBusy;
  // geracao de quadros ligada numa placa de 8 GB ou menos: os quadros extras pesam na memoria de video
  const fgTight = !!now.fg.label && fgVramTight(info?.vram_mb);

  const setHeap = async (mb: HeapMb) => {
    setBusy(true);
    const r = await track(() => api.setHeap(mb));
    setBusy(false);
    setHeapAsk(null);
    if (r) {
      // o kit le o heap do play.log: ate a proxima abertura, mostra o pedido
      if (r.ok) setHeapPending(mb);
      const m = resultToast(r, t, tt.heap, `${mb} MB, ${tt.heapPending}`);
      toast(m.text, m.kind);
      await refreshKit();
    }
  };

  // a linha so abre a confirmacao (a mesma para o clique unico da build nativa e para o OptiScaler)
  const pick = (p: Profile) => {
    if (p.active || locked) return;
    setConfirm(p);
  };
  const notes = optiNotes(kit, active, tt.opti);

  // radiogroup: setas, Home e End movem o foco; Enter ou Espaco escolhe (abre a confirmacao)
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const rows = Array.from(list.current?.querySelectorAll<HTMLButtonElement>("[role=radio]") ?? []);
    const i = rows.indexOf(document.activeElement as HTMLButtonElement);
    if (i < 0 || !rows.length) return;
    const n = e.key === "ArrowDown" || e.key === "ArrowRight" ? (i + 1) % rows.length
      : e.key === "ArrowUp" || e.key === "ArrowLeft" ? (i - 1 + rows.length) % rows.length
      : e.key === "Home" ? 0 : e.key === "End" ? rows.length - 1 : -1;
    if (n < 0) return;
    e.preventDefault();
    rows[n].focus();
  };

  const heapShown = heapPending ?? kit?.heap_mb ?? null;
  const lod = Number(kit?.settings.object_detail_distance ?? NaN);
  const lodLow = Number.isFinite(lod) && lod < 1;

  const gpu = info?.gpu ?? "";
  const arc = /arc/i.test(gpu);
  const can: { name: string; ok: boolean; state: string; note: string; help: string }[] = [
    { name: TECH.sr, ok: true, state: tt.canYes, note: tt.canSrNote, help: tt.help.sr },
    { name: TECH.fg, ok: true, state: tt.canYes, note: tt.canFgNote, help: tt.help.xefg },
    { name: TECH.xell, ok: true, state: tt.canCond, note: tt.canXellNote, help: tt.help.xell },
    { name: TECH.mfg, ok: arc, state: arc ? tt.canYes : tt.arcOnly, note: tt.canMfgNote, help: tt.help.mfg },
  ];

  const meta = kit ? [
    kit.native_stage ? tpl(tt.metaNative, { s: __APP_VERSION__ }) : tt.metaOfficial,
    heapPending ? `${tpl(tt.metaHeap, { mb: heapPending })} (${tt.heapPending})` : kit.heap_mb ? tpl(tt.metaHeap, { mb: kit.heap_mb }) : null,
    modeLabel(kit.settings.upscaler_mode, tt) ? tpl(tt.metaMode, { m: modeLabel(kit.settings.upscaler_mode, tt)! }) : null,
  ].filter(Boolean) : [];

  const tiles: { k: string; s: Slot; help: string }[] = [
    { k: tt.upscaler, s: now.up, help: tileHelp("up", tt) },
    { k: tt.fg, s: now.fg, help: tileHelp("fg", tt) },
    { k: tt.latency, s: now.lat, help: tileHelp("lat", tt) },
  ];
  const focusId = ready?.find((p) => p.active)?.id ?? ready?.[0]?.id;

  const activeName = active ? human(active, tt).name : null;
  const heapNote = `${nvidia ? tt.heapDesc : tt.heapNvidiaOnly}${nvidia && heapPending !== null ? ` ${tpl(tt.metaHeap, { mb: heapPending })}: ${tt.heapPending}.` : ""}`;

  // cartoes que trocam de coluna para as duas terminarem niveladas (pickCols)
  const cards: Record<Card, ReactNode> = {
    gpu: (
            <Pane className="a-gpu" label={tt.gpu} hint={gpu || undefined}>
              <ul className="vlist">
                {can.map((c) => (
                  <li key={c.name} className={`vrow${c.ok ? " ok" : " no"}`}>
                    {c.ok ? <Check size={13} aria-hidden /> : <X size={13} aria-hidden />}
                    <span className="vrow-n">{c.name}</span>
                    <span className="vrow-v">{c.state}<span className="sr-only">. {c.note}</span></span>
                    <Tooltip text={`${c.help}\n\n${c.note}`} label={tpl(tt.helpFor, { name: c.name })} place="left" />
                  </li>
                ))}
              </ul>
              {info && !nvidia && <p className="help-p">{tt.gpuNote}</p>}
            </Pane>
    ),
    tweak: <TweakPane kit={kit} locked={locked} />,
    mem: (
      <Pane className="a-mem" label={tt.memory}>
        {/* fill: se o cartao esticar para nivelar as colunas, a sobra vai entre as linhas (nao fica um buraco embaixo) */}
        <div className="mem-rows fill">
        <ConsolePane kit={kit} locked={locked} />
        <StreamBudgetPane kit={kit} locked={locked} />
        <div className="a-heap">
          <SetRow title={tt.heap} id="th-heap">
            <div className="tset-c">
              <Seg<HeapMb>
                variant="pills" label={tt.heap} labelledBy="th-heap" value={heapShown === 1024 || heapShown === 2048 ? heapShown : null}
                disabled={!kit || locked || !nvidia}
                options={([1024, 2048] as const).map((mb) => ({ value: mb, label: mb === hRec.v ? <>{mb} MB<RecBadge why={hRec.why} /></> : `${mb} MB` }))}
                onChange={(v) => { if (v !== heapShown) setHeapAsk(v); }}
              />
            </div>
            <p className="tset-s muted" title={heapNote}>{heapNote}</p>
          </SetRow>
        </div>
        </div>
      </Pane>
    ),
  };

  // duas colunas (1000 px ou mais): mede os paineis e manda cada cartao para onde as colunas fecham mais niveladas.
  // As colunas tem a mesma largura, entao a altura de um cartao nao muda ao trocar de lado (nao oscila).
  // o observador e a escuta da largura nascem uma vez; quando o que esta na tela muda (cartao trocou de
  // coluna, lista abriu, dados chegaram), so volta a observar os paineis novos e mede de novo
  const layout = useRef<{ ro: ResizeObserver; run: () => void } | null>(null);
  useLayoutEffect(() => {
    const wide = window.matchMedia("(min-width: 1000px)");
    let frame = 0;
    const run = () => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => {
        const root = cols.current;
        if (!root || !wide.matches) return;
        const q = (c: string) => natural(root.querySelector<HTMLElement>(`.${c}`));
        const h = { prof: q("a-prof"), use: q("a-use"), gpu: q("a-gpu"), tweak: q("a-tweak"), mem: q("a-mem") };
        if (!h.prof || !h.use) return;
        const next = pickCols(h);
        setPlace((cur) => (CARDS.every((k) => cur[k] === next[k]) ? cur : next));
      });
    };
    const ro = new ResizeObserver(run);
    layout.current = { ro, run };
    wide.addEventListener("change", run);
    return () => { cancelAnimationFrame(frame); ro.disconnect(); wide.removeEventListener("change", run); layout.current = null; };
  }, []);
  const shownKey = `${CARDS.map((k) => place[k]).join("")}|${ready?.length ?? -1}|${blocked.length}|${showBlocked}|${!!kit}|${!!profiles}|${lang}`;
  useLayoutEffect(() => {
    const root = cols.current;
    const l = layout.current;
    if (!root || !l) return;
    l.ro.disconnect();
    root.querySelectorAll(".pane").forEach((el) => l.ro.observe(el));
    root.querySelectorAll(".pane > *").forEach((el) => l.ro.observe(el));
    l.run();
  }, [shownKey]);

  // sem a build no lugar (primeira abertura) nao ha perfis para ler: estado vazio calmo, sem esqueleto eterno
  if (info && !info.kit_found) {
    return (
      <div className="stack">
        <PageHead title={tt.title} sub={tt.sub} />
        <Pane><NotReady /></Pane>
      </div>
    );
  }

  return (
    <div className="stack">
      <RebuildBanner />
      <PageHead title={tt.title} sub={tt.sub} actions={<>
        <ApplyRecommended />
        <BuildBadge build={info?.build} />
        {game.running && <span className="warn small th-lock"><Lock size={12} aria-hidden /> {t.common.gameOpenBlocked}</span>}
      </>} />
      <XessRow />
      <KitPrepNote />
      {/* o que todo mundo quer no topo: a qualidade do upscaler muda aqui, sem trocar de tecnologia */}
      <OptionsEssentials />
      <div className="panes tech-cols" ref={cols}>
        <div className="col">
          {/* ---------- perfis ---------- */}
          <Pane className="a-prof" label={tt.profiles} labelId="th-prof" hint={activeName && `${tt.inUse}: ${activeName}`}>
            <div className="rlist" role="radiogroup" aria-labelledby="th-prof" aria-disabled={locked || undefined} ref={list} onKeyDown={onKey}>
              {!ready && profilesUnread?.stuck ? (
                <div className="warn small" role="alert">
                  <p><b>{t.onboard.profUnreadTitle}</b>: {unreadWhy}</p>
                  <button type="button" className="btn sub sm" onClick={retryProfiles}>{tt.profRetry}</button>
                </div>
              ) : !ready && profilesUnread && <p className="sub small" role="status">{tt.profReading}</p>}
              {!ready && !profilesUnread?.stuck && [0, 1, 2, 3].map((i) => <div key={i} className="rrow sk"><Skeleton h={14} w="30%" /><Skeleton h={11} w="50%" /></div>)}
              {ready?.map((p) => {
                const h = human(p, tt);
                const st = stackFor(profileStack(p, kit), nvidia);
                // o aviso de "fps de base abaixo de 40" saiu a pedido do dono (kits antigos ainda o mandam)
                const warns = (p.warnings ?? []).filter((w) => !/fps de base/i.test(w));
                return (
                  <Fragment key={p.id}>
                  <div className="rrow-h">
                    <button
                      type="button" role="radio" aria-checked={p.active} aria-disabled={(!p.active && locked) || undefined}
                      tabIndex={p.id === focusId ? 0 : -1} className={`rrow${p.active ? " on" : ""}`}
                      title={`${h.line}\n${p.name}`} onClick={() => pick(p)}
                    >
                      <span className="rdot" aria-hidden />
                      <span className={`rrow-n${rec.p?.id === p.id ? " has-rec" : ""}`}><span className="rrow-nt">{h.name}</span>{rec.p?.id === p.id && <RecBadge why={rec.why} />}<span className="sr-only">. {h.line}{warns.length > 0 && `. ${warns.join(" ")}`}</span></span>
                      <span className="rrow-v chips" title={chipsOf(st).map((s) => s.label).join(", ")}>
                        {chipsOf(st).map((s) => <span key={s.label} className={`chip${p.active && s.intel ? " cyan" : ""}`}>{s.label}</span>)}
                        {!p.available && <span className="chip rrow-note">{tt.native.note}</span>}
                      </span>
                      {/* avisos do kit para este perfil neste PC (HAGS, driver): icone ambar na linha, texto no title */}
                      {warns.length > 0 ? <span className="rrow-wi" title={warns.join("\n")} aria-hidden><TriangleAlert size={14} /></span> : <span aria-hidden />}
                    </button>
                    {/* fora do botao da linha: abrir a ajuda nunca escolhe o perfil */}
                    <Tooltip text={isOptiProfile(p) ? `${profileHelp(p, tt)}\n\n${tt.opti.help}` : profileHelp(p, tt)} label={tpl(tt.helpFor, { name: h.name })} place="left" />
                  </div>
                  </Fragment>
                );
              })}
            </div>

            {/* ---------- indisponiveis ---------- */}
            {blocked.length > 0 && (
              <div className="th-disc">
                <button type="button" className="disc-btn" aria-expanded={showBlocked} aria-controls="th-blocked" onClick={() => setShowBlocked(!showBlocked)}>
                  <Lock size={13} aria-hidden />{tpl(tt.unavailable, { n: blocked.length })}
                  <ChevronDown size={14} aria-hidden className="disc-chev" />
                </button>
                {showBlocked && (
                  <ul className="rlist" id="th-blocked">
                    {blocked.map((p) => {
                      const h = human(p, tt);
                      const g = nativeGate(p, kit, offer);
                      const b = g === "version" || g === "removed"
                        ? { text: nativeGateText(g, offer, tt.native), native: true, pkgs: [] as string[] }
                        : blockText(p, kit, tt, t.kitText);
                      const tip = [p.name, b.text].filter(Boolean).join(". ");
                      return (
                        <li key={p.id} className="rrow dis" title={tip} aria-label={`${h.name}: ${b.text}`}>
                          <Lock size={13} aria-hidden className="rdot-ico" />
                          <span className="rrow-n">{h.name}</span>
                          <span className="rrow-v">{b.text}</span>
                          <Tooltip text={profileHelp(p, tt)} label={tpl(tt.helpFor, { name: h.name })} place="left" />
                          <PkgGet pkgs={b.pkgs} />
                        </li>
                      );
                    })}
                  </ul>
                )}
              </div>
            )}
          </Pane>

          {CARDS.filter((k) => place[k] === 0).map((k) => <Fragment key={k}>{cards[k]}</Fragment>)}
        </div>
        <div className="col">
          {/* ---------- em uso ---------- */}
          <Pane className="a-use" label={tt.inUse} hint={meta.length > 0 && <span className="th-meta">{meta.map((m) => <span key={m}>{m}</span>)}</span>}>
            {!kit || !profiles ? (
              <><Skeleton h={22} w="40%" /><div className="th-tiles">{[0, 1, 2].map((i) => <Skeleton key={i} h={64} />)}</div></>
            ) : (
              <article aria-label={tt.current}>
                <div className="th-name">{activeName ?? tt.noProfile}</div>
                {active && <div className="th-line">{human(active, tt).line}</div>}
                {isOptiProfile(active) && (
                  <button type="button" className="opt-link th-opti-tut" onClick={() => setOptiTut(true)}>{tt.optiTut.open}</button>
                )}
                {notes.map((n) => (
                  <div key={`${n.kind}-${n.text}`} className={n.tone === "warn" ? "warn small" : "muted small"} role={n.tone === "warn" ? "alert" : undefined}>
                    {n.tone === "warn" ? <TriangleAlert size={12} aria-hidden /> : n.tone === "ok" ? <Check size={12} aria-hidden /> : null} {n.text}
                  </div>
                ))}
                {fgTight && (
                  <div className="warn small" role="note">
                    <TriangleAlert size={12} aria-hidden /> {tt.fgSmallCard}
                  </div>
                )}
                <div className="th-tiles">
                  {tiles.map(({ k, s, help }) => (
                    <div key={k} className={`th-tile${s.label ? " on" : ""}${s.intel ? " intel" : ""}`}>
                      <span className="th-kh"><span className="th-k">{k}</span><Tooltip text={help} label={tpl(tt.helpFor, { name: k })} place="left" /></span>
                      <span className="th-v">{s.label ?? tt.off}</span>
                      <span className="th-s"><i aria-hidden />{s.label ? (s.unlocker ? `${tt.on}, ${tt.viaUnlocker}` : s.opti ? `${tt.on}, ${tt.viaOpti}` : tt.on) : tt.off}</span>
                    </div>
                  ))}
                </div>
              </article>
            )}
          </Pane>

          {CARDS.filter((k) => place[k] === 1).map((k) => <Fragment key={k}>{cards[k]}</Fragment>)}
        </div>
      </div>
      {/* ---------- avancado: linha inteira embaixo ---------- */}
      <Pane className="a-adv">
        <div className="th-disc">
          <button type="button" className="disc-btn" aria-expanded={adv} aria-controls="th-adv" onClick={() => setAdv(!adv)}>
            <Cpu size={13} aria-hidden />{tt.advanced}
            <ChevronDown size={14} aria-hidden className="disc-chev" />
          </button>
          {adv && (
            <div id="th-adv" className="th-adv">
              {kit && (
                <>
                  <FRow label={tt.nativeSha}><span className="fval">{kit.native_sha256 ? <code title={kit.native_sha256}>{kit.native_sha256.slice(0, 8)}</code> : tt.metaOfficial}</span></FRow>
                  <FRow label={tt.menu}><span className="fval">{tpl(tt.menuUnlocker, { v: kit.menu.mfg_unlocker ?? "-" })}<span className="muted">, {tpl(tt.menuBackend, { v: kit.menu.fg_backend ?? "-" })}</span></span></FRow>
                  <FRow label={tt.lod}><span className="fval">{iniText(kit.settings.object_detail_distance, tt, false)}</span></FRow>
                </>
              )}
              {lodLow && <div className="warn small"><TriangleAlert size={12} aria-hidden /> {tt.lodLow}</div>}
              {game.running && <div className="warn small"><TriangleAlert size={12} aria-hidden /> {t.common.gameOpenBlocked}</div>}
            </div>
          )}
        </div>
      </Pane>

      {optiTut && <OptiTutorial onClose={() => setOptiTut(false)} />}
      {confirm && <ProfileConfirm profile={confirm} active={active} offer={offer} onClose={() => setConfirm(null)} />}
      {heapAsk && (
        <Modal title={tt.heapConfirm} onClose={() => setHeapAsk(null)} onConfirm={() => void setHeap(heapAsk)} busy={busy}>
          <p className="sub">{tpl(tt.heapLead, { from: heapShown ?? "?", to: heapAsk })}</p>
          <p className="sub small">{tt.heapNote}</p>
        </Modal>
      )}
    </div>
  );
}
