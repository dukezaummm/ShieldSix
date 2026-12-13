import { useState } from "react";
import { Lock } from "lucide-react";
import type { Profile } from "../api";
import { tpl, useI18n } from "../i18n";
import { blockText } from "../lib/block";
import { profileRec, xessState, fallbackProfile, isXessFg, type XessState } from "../lib/recommend";
import { recText } from "../lib/recText";
import { activeProfile, profileShortName } from "../lib/tech";
import { useLocal } from "../lib/useLocal";
import { useStore } from "../state/store";
import { nativeGateText, useNativeOffer } from "./NativeOffer";
import { PkgGet } from "./PkgGet";
import { ProfileConfirm } from "./ProfileConfirm";
import { RecBadge } from "./RecBadge";
import "../styles/rec.css";

/** Perfil de antes do XeSS 2x (o que Desativar devolve), por pasta do LARP. */
type Prev = { dir: string; id: string };
const isPrev = (v: unknown): v is Prev | null => v === null || (!!v && typeof (v as Prev).id === "string" && typeof (v as Prev).dir === "string");

/** Estado e acoes da linha Intel XeSS 2x (Tecnologias e Inicio usam o mesmo). */
function useXess() {
  const { lang, t } = useI18n();
  const r = recText(lang);
  const { kit, profiles, info, game, kitBusy, prefs } = useStore();
  const offer = useNativeOffer();
  const active = activeProfile(profiles, kit);
  const st: XessState = xessState(profiles, kit, info, offer, active);
  const rec = profileRec(profiles, kit, info, offer, r);
  const dir = prefs?.larp_dir ?? "";
  const [prev, setPrev] = useLocal<Prev | null>("shieldsix.xess.prev", null, isPrev);
  const names = t.tech.names as Record<string, string>;
  const nm = (p: Profile | null) => (p ? profileShortName(p, names) : r.a.noProfile);
  // para onde Desativar volta: o registrado ao ativar por aqui (desta pasta, ainda disponivel); senao a ordem do kit sem a nativa
  const recorded = prev && prev.dir === dir ? (profiles ?? []).find((p) => p.id === prev.id && p.available && !isXessFg(p)) ?? null : null;
  const back = recorded ?? fallbackProfile(profiles, kit, info);
  const locked = game.running || kitBusy;

  let text = "";
  let reason = "";
  let pkgs: string[] = [];
  if (st.kind === "active") text = tpl(r.x.stActive, { name: nm(st.target) });
  else if (st.kind === "activate") text = tpl(r.x.stInstalled, { cur: nm(active) });
  else if (st.kind === "install") text = tpl(r.x.stNotInstalled, { name: nm(st.target) });
  else if (st.kind === "firstrun") text = r.x.stFirstRun;
  else if (st.kind === "version") { reason = nativeGateText(offer?.opted_out && offer.compatible !== false ? "removed" : "version", offer, t.tech.native); text = reason; }
  else if (st.kind === "unsupported") {
    const b = st.target ? blockText(st.target, kit, t.tech, t.kitText) : null;
    reason = b ? b.text : t.tech.needOther;
    pkgs = b?.pkgs ?? [];
    text = tpl(r.x.stUnsupported, { reason });
  }
  const alt = (st.kind === "unsupported" || st.kind === "version") && rec.p && !isXessFg(rec.p) ? tpl(r.x.altHint, { name: nm(rec.p) }) : "";
  const isRec = (st.kind === "install" || st.kind === "activate" || st.kind === "active") && rec.p?.id === st.target.id;
  return { r, st, text, alt, pkgs, offer, active, back, recorded, locked, nm, isRec, recWhy: rec.why, record: () => { if (active && !isXessFg(active)) setPrev({ dir, id: active.id }); } };
}

type X = ReturnType<typeof useXess>;

/** O modal unico: ativar (instala a nativa quando falta) ou desativar (volta ao perfil de antes). */
function XessModals({ x, ask, onClose }: { x: X; ask: "on" | "off" | null; onClose: () => void }) {
  const { r, st, offer, active, back, recorded, nm } = x;
  if (ask === "on" && (st.kind === "install" || st.kind === "activate")) {
    const undoTo = active && !isXessFg(active) ? active : back;
    return (
      <ProfileConfirm
        profile={st.target} active={active} offer={offer} onClose={onClose} onApplied={x.record}
        title={`${st.kind === "install" ? r.x.install : r.x.activate}: ${r.x.name} (${nm(st.target)})`}
        extra={(
          <div className="xr-undo">
            <p className="sub small"><b>{r.x.undoTitle}</b></p>
            <ul>
              {undoTo && <li>{tpl(r.x.undoBack, { name: nm(undoTo) })}</li>}
              <li>{r.x.undoKit}</li>
            </ul>
          </div>
        )}
      />
    );
  }
  if (ask === "off" && st.kind === "active" && back) {
    return (
      <ProfileConfirm
        profile={back} active={active} offer={offer} onClose={onClose} title={r.x.offTitle}
        extra={(
          <div className="xr-undo">
            <p className="sub small">{recorded ? tpl(r.x.offLead, { name: nm(back) }) : tpl(r.x.offFallback, { name: nm(back) })}</p>
            <p className="sub small">{r.x.undoExe}</p>
          </div>
        )}
      />
    );
  }
  return null;
}

/** Linha compacta no topo de Tecnologias: bolinha, nome, selo, estado e um botao. */
export function XessRow() {
  const x = useXess();
  const { t } = useI18n();
  const [ask, setAsk] = useState<"on" | "off" | null>(null);
  const { r, st } = x;
  if (st.kind === "loading") return <div className="xr xr-sk" aria-hidden />;
  const tone = st.kind === "active" ? "on" : st.kind === "install" || st.kind === "activate" ? "can" : st.kind === "firstrun" ? "wait" : "no";
  const greyed = tone === "no";
  const disabledWhy = x.locked ? (t.common.gameOpenBlocked) : "";
  return (
    <>
      <section className={`xr xr-${tone}`} aria-label={r.x.title}>
        <span className="xr-dot" aria-hidden />
        <span className="xr-n">{r.x.name}</span>
        {x.isRec && <RecBadge why={x.recWhy} />}
        <span className="xr-s" title={[x.text, x.alt].filter(Boolean).join(" ")}>
          {greyed && <Lock size={12} aria-hidden />}{x.text}{x.alt && <span className="xr-alt"> {x.alt}</span>}
        </span>
        <span className="xr-act">
          {st.kind === "active" && (
            <>
              <span className="xr-use">{r.x.inUse}</span>
              <button type="button" className="btn sub sm" disabled={x.locked || !x.back} title={disabledWhy || undefined} onClick={() => setAsk("off")}>{r.x.turnOff}</button>
            </>
          )}
          {(st.kind === "install" || st.kind === "activate") && (
            <button type="button" className="btn primary sm" disabled={x.locked} title={disabledWhy || undefined} onClick={() => setAsk("on")}>
              {st.kind === "install" ? r.x.install : r.x.activate}
            </button>
          )}
          {st.kind === "unsupported" && <PkgGet pkgs={x.pkgs} />}
        </span>
      </section>
      <XessModals x={x} ask={ask} onClose={() => setAsk(null)} />
    </>
  );
}

/** Sugestao de uma linha no Inicio quando o XeSS 2x nao esta em uso e a placa roda: leva ao mesmo modal. */
export function XessHomeLine() {
  const x = useXess();
  const [ask, setAsk] = useState<"on" | "off" | null>(null);
  const { r, st } = x;
  if (st.kind !== "install" && st.kind !== "activate") return null;
  const state = st.kind === "install" ? r.x.install : r.x.activate;
  return (
    <>
      <button type="button" className="play-status play-in link xr-home" disabled={x.locked} onClick={() => setAsk("on")}>
        {tpl(r.x.homeLine, { state: `${state} (${x.nm(st.target)})` })}
        {x.isRec && <RecBadge why={x.recWhy} />}
      </button>
      <XessModals x={x} ask={ask} onClose={() => setAsk(null)} />
    </>
  );
}
