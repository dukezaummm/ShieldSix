import { useEffect, useRef, useState } from "react";
import { TriangleAlert } from "lucide-react";
import { api, type ActionResult, type KitOutputEvent, type NativeOffer, type Profile } from "../api";
import { tpl, useI18n } from "../i18n";
import { resultToast } from "../lib/result";
import { onKitFilesChanged } from "../lib/kitEvents";
import { sizeText } from "../lib/optiscaler";
import { recText } from "../lib/recText";
import { profileShortName } from "../lib/tech";
import { useLive, useStore } from "../state/store";
import { LogBox } from "./LogBox";
import { Modal } from "./Modal";
import { FRow } from "./Panel";

// native_available faz o SHA-256 do executavel inteiro: uma leitura so, compartilhada por todas as telas
// e reaproveitada enquanto o executavel e a build registrada pelo kit forem os mesmos (e o kit nao mudar:
// uma atualizacao do kit pode trazer outra build sem mudar nenhum desses campos)
let offerCache: { key: string; p: Promise<NativeOffer | null> } | null = null;
let offerGen = 0;
onKitFilesChanged(() => {
  offerGen++;
  offerCache = null;
});
function loadOffer(key: string): Promise<NativeOffer | null> {
  if (offerCache?.key !== key) {
    // sem oferta (erro): o perfil fica bloqueado como antes; o proximo pedido tenta de novo
    const p = api.nativeAvailable().catch(() => { if (offerCache?.p === p) offerCache = null; return null; });
    offerCache = { key, p };
  }
  return offerCache.p;
}

/** A build nativa pronta do kit para este LARP (native_available), relida so quando o executavel muda. */
export function useNativeOffer(): NativeOffer | null {
  const { kit, info } = useStore();
  const [offer, setOffer] = useState<NativeOffer | null>(null);
  const [gen, setGen] = useState(offerGen);
  useEffect(() => onKitFilesChanged(() => setGen(offerGen)), []);
  const found = !!info?.kit_found;
  const key = kit ? `${gen}|${info?.larp_dir ?? ""}|${kit.native_sha256 ?? ""}|${kit.native_stage ?? ""}|${kit.installed_build ?? ""}|${kit.official_kept}` : null;
  useEffect(() => {
    if (!found || key === null) { if (!found) setOffer(null); return; }
    let dead = false;
    void loadOffer(key).then((o) => { if (!dead) setOffer(o); });
    return () => { dead = true; };
  }, [key, found]);
  return offer;
}

/** O clique unico: instala a build nativa do kit e aplica o perfil (um so lock, jogo fechado).
 *  Falhou: o backend desfaz a troca do exe; a saida fica na tela. go() devolve true quando deu certo. */
export function useNativeInstall(profile: Profile) {
  const { t } = useI18n();
  const { track, toast, refreshKit, refreshProfiles, refreshInfo, refreshRebuild } = useStore();
  const { kitLog } = useLive();
  const [busy, setBusy] = useState(false);
  const [fail, setFail] = useState<ActionResult | null>(null);
  // a ultima linha que ja estava no log no clique (nao o tamanho: com o log no teto o tamanho nao cresce);
  // saiu do log (passou do teto): tudo que esta nele e da instalacao
  const from = useRef<KitOutputEvent | null>(null);
  const name = profileShortName(profile, t.tech.names);
  const out = (busy || fail)
    ? kitLog.slice(from.current ? kitLog.lastIndexOf(from.current) + 1 : 0).filter((e) => e.action === "native_install" || e.action === "profile" || e.action === "native_remove").map((e) => e.line).join("\n")
    : "";

  const go = async (): Promise<ActionResult | null> => {
    if (busy) return null;
    from.current = kitLog[kitLog.length - 1] ?? null;
    setFail(null);
    setBusy(true);
    const r = await track(() => api.nativeInstallApply(profile.id));
    setBusy(false);
    await Promise.all([refreshKit(), refreshProfiles(), refreshInfo(), refreshRebuild()]);
    if (!r) return null;
    const m = resultToast(r, t, name);
    toast(m.text, m.kind);
    if (r.outcome === "fail") { setFail(r); return null; }
    return r;
  };
  return { go, busy, fail, out };
}

/** O que a build nativa instala (arquivo, tamanho, hash, origem, licenca) e o andamento da instalacao. */
export function NativeDetails({ offer, busy, fail, out }: {
  offer: NativeOffer;
  busy: boolean;
  fail: ActionResult | null;
  out: string;
}) {
  const { t, f } = useI18n();
  const n = t.tech.native;
  const { game } = useStore();
  const rows: { k: string; v: string; code?: boolean; title?: string }[] = [
    { k: n.file, v: offer.file, code: true },
    ...(offer.bytes ? [{ k: n.size, v: sizeText(offer.bytes, f.num) }] : []),
    ...(offer.sha256 ? [{ k: n.hash, v: offer.sha256.slice(0, 16), code: true, title: offer.sha256 }] : []),
    { k: n.source, v: tpl(n.sourceVal, { folder: offer.folder ?? "?", stage: offer.stage ?? "?" }) },
  ];
  return (
    <>
      <p className="sub small">{tpl(n.lead, { v: offer.for_version ?? "v1.3.0" })}</p>
      <p className="sub small"><b>{n.what}</b></p>
      <div>
        {rows.map((r) => (
          <FRow key={r.k} label={r.k}>
            <span className="fval" title={r.title}>{r.code ? <code>{r.v}</code> : r.v}</span>
          </FRow>
        ))}
      </div>
      <NativeDlls offer={offer} />
      {offer.source && <p className="sub small">{n.license}</p>}
      {game.running && <p className="warn small" role="alert"><TriangleAlert size={12} aria-hidden /> {n.gameOpen}</p>}
      {busy && <p className="sub small" role="status">{n.running}</p>}
      {fail && <p className="warn small" role="alert"><TriangleAlert size={12} aria-hidden /> {n.failed}{fail.note ? ` ${fail.note}` : ""}</p>}
      {(busy || fail) && <LogBox text={out || (fail?.output ?? "")} empty="..." height={140} label={t.kit.output} />}
    </>
  );
}

/** As DLLs da Intel que a build nativa carrega, como o XeSS\MANIFEST.json do kit registra (versao, tamanho, SHA-256, assinatura). */
export function NativeDlls({ offer }: { offer: NativeOffer }) {
  const { lang, f } = useI18n();
  const x = recText(lang).x;
  const dlls = offer.dlls ?? [];
  if (!offer.dlls) return null;
  if (!dlls.length) return <p className="sub small">{x.noDlls}</p>;
  return (
    <div className="xr-dlls">
      <p className="sub small"><b>{x.dllTitle}</b></p>
      <ul className="pc-files">
        {dlls.map((d) => (
          <li key={d.name} title={[d.component, d.sha256, d.signer ? tpl(x.dllSigner, { s: d.signer }) : null].filter(Boolean).join("\n")}>
            <code>{d.name}</code>
            <span>{[d.version ? `v${d.version}` : null, d.bytes ? sizeText(d.bytes, f.num) : null, d.sha256 ? `SHA-256 ${d.sha256.slice(0, 8)}` : null].filter(Boolean).join(" · ")}</span>
          </li>
        ))}
      </ul>
      {offer.dll_origin && <p className="sub small">{tpl(x.dllOrigin, { o: offer.dll_origin })}{dlls[0]?.signer ? `, ${tpl(x.dllSigner, { s: dlls[0].signer })}` : ""}</p>}
    </div>
  );
}

/** Confirmacao do clique unico (assistente de configuracao). A tela Tecnologias usa a ProfileConfirm. */
export function NativeConfirm({ profile, offer, onClose, onDone }: {
  profile: Profile;
  offer: NativeOffer;
  onClose: () => void;
  onDone?: (r: ActionResult) => void;
}) {
  const { t } = useI18n();
  const n = t.tech.native;
  const { game, kitBusy } = useStore();
  const ni = useNativeInstall(profile);
  const name = profileShortName(profile, t.tech.names);

  const go = async () => {
    const r = await ni.go();
    if (!r) return;
    onDone?.(r);
    onClose();
  };

  return (
    <Modal
      title={tpl(n.title, { name })} onClose={() => { if (!ni.busy) onClose(); }} onConfirm={() => void go()}
      confirmLabel={n.apply} busy={ni.busy || kitBusy || game.running}
    >
      <NativeDetails offer={offer} busy={ni.busy} fail={ni.fail} out={ni.out} />
    </Modal>
  );
}

/** Texto do bloqueio pela pasta: outra versao do LARP (ou outro pacote da mesma), ou pasta incompleta.
 *  Com a mesma versao em outro pacote, o nome inteiro do BUILD.txt diz a diferenca. */
export function nativeVersionText(offer: NativeOffer | null, text: string, incomplete?: string): string {
  const files = offer?.missing_files ?? [];
  if (incomplete && offer?.compatible === false && files.length && offer.for_version && offer.for_version === offer.installed_version) {
    return tpl(incomplete, { files: files.join(", ") });
  }
  const same = !!offer?.for_version && offer.for_version === offer.installed_version;
  const v = (same ? offer?.build_line?.replace(/\s*\((FULL|UPDATE)\)\s*$/, "") : null) ?? offer?.installed_version ?? offer?.build_line ?? "?";
  return tpl(text, { for: offer?.for_version ?? "?", v });
}

/** Texto do bloqueio de um perfil que precisa da build do ShieldSix: "version" (pasta) ou "removed" (voltou ao oficial). */
export function nativeGateText(gate: "version" | "removed", offer: NativeOffer | null, n: { version: string; incomplete: string; removed: string }): string {
  return gate === "removed" ? n.removed : nativeVersionText(offer, n.version, n.incomplete);
}
