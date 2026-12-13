import { useState, type ReactNode } from "react";
import { TriangleAlert, Loader2 } from "lucide-react";
import { api, type KitStatus, type NativeOffer, type Profile } from "../api";
import { tpl, useI18n, type Dict } from "../i18n";
import { isNvidia, stackFor } from "../lib/gpu";
import { foreignInBin, sizeText } from "../lib/optiscaler";
import { outcomeOf, resultToast } from "../lib/result";
import {
  currentStack, isOptiProfile, nativeGate, profileNum, profileShortName, profileStack, type Slot, type Stack,
} from "../lib/tech";
import { useStore } from "../state/store";
import { Modal } from "./Modal";
import { OptiTutorial } from "./OptiTutorial";
import { NativeDetails, useNativeInstall } from "./NativeOffer";

type T = Dict["tech"];

/** Frase curta do perfil (t.tech.names pN d); senao a primeira frase das notas do kit. */
export function profileLine(p: Profile, t: T): string {
  const n = profileNum(p.id);
  return (n && (t.names as Record<string, string>)[`p${n}d`]) || (p.notes.split(/(?<=\.)\s/)[0] ?? "");
}

/** Ajuda "?" do perfil: o texto unico (t.tech.help pN, o mesmo do assistente); senao as notas do kit. */
export function profileHelp(p: Profile, t: T): string {
  const n = profileNum(p.id);
  return (n && (t.help as Record<string, string>)[`p${n}`]) || p.notes;
}

const unlockerOn = (v: string | null | undefined) => !!v && /^(1|true|on|yes)$/i.test(v.trim());

/** O que muda alem do settings.ini, em frases simples: exe nativo, OptiScaler, MFG Unlocker. */
export function profileChanges(p: Profile, kit: KitStatus | null, active: Profile | null, native: boolean, t: T): string[] {
  const out: string[] = [];
  if (native) out.push(t.chNative);
  const optiNow = !!kit?.optiscaler?.active;
  if (isOptiProfile(p) && !optiNow) out.push(t.chOptiOn);
  if (!isOptiProfile(p) && optiNow) out.push(t.chOptiOff);
  const unlNow = kit?.menu?.mfg_unlocker != null ? unlockerOn(kit.menu.mfg_unlocker) : !!active?.requires.includes("mfg_unlocker");
  if (p.requires.includes("mfg_unlocker") && !unlNow) out.push(t.chUnlockerOn);
  // so os perfis do XeSS-FG nativo e do OptiScaler desligam o unlocker de proposito (menu mfg_unlocker = 0)
  if (!p.requires.includes("mfg_unlocker") && unlNow && (p.requires.includes("xefg_native") || isOptiProfile(p))) out.push(t.chUnlockerOff);
  out.push(t.chSettings);
  return out;
}

const slotText = (s: Slot, t: T) => s.label ?? t.off;

/** Chips de agora e depois, lado a lado por tecnologia. */
function DiffTable({ now, next, t }: { now: Stack; next: Stack; t: T }) {
  const rows = [
    { k: t.upscaler, from: slotText(now.up, t), to: slotText(next.up, t) },
    { k: t.fg, from: slotText(now.fg, t), to: slotText(next.fg, t) },
    { k: t.latency, from: slotText(now.lat, t), to: slotText(next.lat, t) },
  ];
  return (
    <table className="diff" aria-label={t.nowNew}>
      <tbody>
        {rows.map((c) => (
          <tr key={c.k} className={c.from === c.to ? "same" : ""}>
            <th>{c.k}</th>
            <td>{c.from}</td>
            <td aria-hidden>{"→"}</td>
            <td><b>{c.from === c.to ? t.same : c.to}</b></td>
          </tr>
        ))}
      </tbody>
    </table>
  );
}

/**
 * A confirmacao unica de troca de perfil na tela Tecnologias: nada muda antes do "Trocar perfil".
 * Mostra agora e depois, o que muda em frases simples, que vale na proxima abertura e que o jogo
 * precisa estar fechado. Os fluxos especiais entram como secoes do mesmo modal (nunca dois seguidos):
 * build nativa num clique (perfis 6, 7, 8 sem a build) e OptiScaler do perfil 9 (com a escolha do
 * OptiScaler do usuario). Enter confirma, Esc cancela.
 */
export function ProfileConfirm({ profile, active, offer, onClose, extra, onApplied, title }: {
  profile: Profile;
  active: Profile | null;
  offer: NativeOffer | null;
  onClose: () => void;
  /** secao a mais no mesmo modal (a linha Intel XeSS 2x: como desfazer) */
  extra?: ReactNode;
  /** o perfil entrou (ok ou com pendencia) */
  onApplied?: () => void;
  /** titulo no lugar do "Trocar para ..." */
  title?: string;
}) {
  const { t, f: fmt } = useI18n();
  const tt = t.tech;
  const { kit, info, game, kitBusy, track, toast, refreshKit, refreshProfiles } = useStore();
  const [busy, setBusy] = useState(false);
  // perfil OptiScaler ligado: em vez de fechar, mostra como ligar a geração de quadros no menu dele
  const [tutorial, setTutorial] = useState(false);
  // perfil 9 com um OptiScaler do usuario em bin: usar o do kit (o dele vai para o backup) ou manter o dele
  const [optiChoice, setOptiChoice] = useState<"kit" | "keep" | null>(null);
  const ni = useNativeInstall(profile);

  const nvidia = isNvidia(info, kit);
  const now = stackFor(currentStack(kit, active), nvidia);
  const next = stackFor(profileStack(profile, kit), nvidia);
  const name = profileShortName(profile, tt.names);
  const native = !profile.available && nativeGate(profile, kit, offer) === "offer" && !!offer;
  const opti = isOptiProfile(profile);
  const optiPkg = kit?.optiscaler ?? null;
  const optiFiles = optiPkg?.files ?? [];
  const foreign = opti ? foreignInBin(kit) : [];
  const keep = foreign.length > 0 && optiChoice === "keep";
  // qualquer perfil numa pasta compativel sem a build do ShieldSix: ela entra junto (uma vez so), e a tela diz
  const changes = keep ? [] : profileChanges(profile, kit, active, native || !!offer?.ok, tt);
  const working = busy || ni.busy;

  const go = async () => {
    if (working) return;
    if (keep) {
      // "Manter o seu": nada muda; o perfil 9 so entra com a escolha explicita de usar o do kit
      toast(tt.opti.keptToast, "info");
      onClose();
      return;
    }
    if (native) {
      if (await ni.go()) { onApplied?.(); onClose(); }
      return;
    }
    // ocupado ate fechar: entre o fim da acao e o fim da releitura o "Aplicar" (e o Enter) nao aplicam de novo
    setBusy(true);
    const r = await track(() => api.applyProfile(profile.id, opti && optiChoice === "kit"));
    if (r) {
      const m = resultToast(r, t, name);
      toast(m.text, m.kind);
      const ok = outcomeOf(r) !== "fail";
      if (ok) onApplied?.();
      await Promise.all([refreshKit(), refreshProfiles()]);
      setBusy(false);
      if (ok && opti) { setTutorial(true); return; }
    } else setBusy(false);
    onClose();
  };

  if (tutorial) return <OptiTutorial onClose={onClose} />;

  const blocked = working || kitBusy || game.running || (foreign.length > 0 && optiChoice === null);

  return (
    <Modal
      title={title ?? tpl(tt.confirmTitle, { name })}
      onClose={() => { if (!working) onClose(); }} onConfirm={() => void go()}
      confirmLabel={keep ? t.common.close : tt.switchApply}
      tone={opti ? "warn" : "normal"} busy={blocked} loading={working} loadingLabel={tt.applying} enterConfirms
    >
      <p className="sub">{profileLine(profile, tt)}</p>
      <DiffTable now={now} next={next} t={tt} />

      {changes.length > 0 && (
        <div className="pc-changes">
          <p className="sub small"><b>{tt.changes}</b></p>
          <ul>{changes.map((c) => <li key={c}>{c}</li>)}</ul>
        </div>
      )}

      {native && offer && <NativeDetails offer={offer} busy={ni.busy} fail={ni.fail} out={ni.out} />}

      {opti && (
        <div className="stack-s">
          <p className="sub small">{tpl(tt.opti.confirmLead, { v: optiPkg?.version ?? "0.9.5" })}</p>
          {optiFiles.length > 0 && (
            <>
              <p className="sub small"><b>{tt.opti.files}</b></p>
              <ul className="pc-files">
                {optiFiles.map((f) => <li key={f.path}><code>{f.path}</code><span>{sizeText(f.bytes, fmt.num)}</span></li>)}
              </ul>
              <p className="sub small">{tpl(tt.opti.total, { size: sizeText(optiFiles.reduce((a, x) => a + x.bytes, 0), fmt.num) })}</p>
            </>
          )}
          <p className="sub small">{tt.opti.license}</p>
          <p className="sub small">{tt.opti.menuKey} {tt.opti.removal}</p>
          <p className="sub small">{tt.opti.measure}</p>
          {foreign.length > 0 && (
            <div role="radiogroup" aria-label={tpl(tt.opti.foreignAsk, { list: foreign.map((f) => f.name).join(", ") })}>
              <p className="warn small"><TriangleAlert size={12} aria-hidden /> {tpl(tt.opti.foreignAsk, { list: foreign.map((f) => `${f.name}${f.version ? ` v${f.version.replace(/^v/i, "")}` : ""}`).join(", ") })}</p>
              {(["kit", "keep"] as const).map((c) => (
                <button key={c} type="button" role="radio" aria-checked={optiChoice === c} className={`rrow${optiChoice === c ? " on" : ""}`} onClick={() => setOptiChoice(c)}>
                  <span className="rdot" aria-hidden />
                  <span className="rrow-n">{c === "kit" ? tt.opti.useKit : tt.opti.keepMine}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      )}

      {extra}
      <p className="sub small pc-when">{tt.whenNext}</p>
      {game.running && !native && <p className="warn small" role="alert"><TriangleAlert size={12} aria-hidden /> {tt.gameOpen}</p>}
      {working && <p className="sub small pc-wait" role="status" aria-live="polite"><Loader2 size={13} className="spinning" aria-hidden />{tt.applyingLong}</p>}
    </Modal>
  );
}
