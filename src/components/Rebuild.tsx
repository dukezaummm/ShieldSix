import { useState } from "react";
import { ChevronRight, Hammer, Info, TriangleAlert } from "lucide-react";
import "../styles/kit.css";
import { tpl, useI18n } from "../i18n";
import { useLive, useStore } from "../state/store";
import { failWhy } from "../lib/result";
import { Badge } from "./Badge";
import { LogBox } from "./LogBox";
import { Modal } from "./Modal";
import { Spinner } from "./Skeleton";

/** Confirmação da reconstrução (tom de aviso: demora e usa o processador). */
function RebuildConfirm({ onClose, onGo }: { onClose: () => void; onGo: () => void }) {
  const { t } = useI18n();
  const { rebuild } = useStore();
  return (
    <Modal title={tpl(t.rebuild.confirm, { tag: rebuild?.tag ?? "?" })} tone="warn" confirmLabel={t.rebuild.bannerCta} onClose={onClose} onConfirm={onGo}>
      <p className="sub">{t.rebuild.lead}</p>
    </Modal>
  );
}

const WINGET = [
  'winget install --id Git.Git -e',
  'winget install --id Rustlang.Rustup -e',
  'winget install --id Microsoft.VisualStudio.2022.BuildTools -e --override "--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended"',
].join("\n");

/** Cartão calmo (não é erro): reconstruir pede ferramentas de desenvolvedor que este PC não tem. */
function DevToolsCard({ missing }: { missing: string[] }) {
  const { t } = useI18n();
  return (
    <div className="rec" role="note" style={{ marginTop: 10 }}>
      <p className="sub" style={{ margin: 0 }}><Info size={13} aria-hidden /> {t.rebuild.devOnly}</p>
      {missing.length > 0 && <p className="sub small" style={{ margin: "6px 0 0" }}>{tpl(t.rebuild.devMissing, { tools: missing.join(", ") })}</p>}
      <details className="kit-adv">
        <summary><ChevronRight size={13} aria-hidden />{t.rebuild.devHow}</summary>
        <pre className="small" style={{ whiteSpace: "pre-wrap", userSelect: "text" }}>{WINGET}</pre>
        <p className="sub small" style={{ margin: 0 }}>{t.rebuild.devAfter}</p>
      </details>
    </div>
  );
}

/** Faixa no Início e em Atualizações quando uma versão nova trocou o larp.exe. */
export function RebuildBanner() {
  const { t } = useI18n();
  const { rebuild, rebuilding, runRebuild, setTab, game, kit } = useStore();
  const [ask, setAsk] = useState(false);
  // a build do ShieldSix (dist) nao se reconstroi: nada de faixa para o usuario
  if (!kit || kit.dist) return null;
  if (!rebuild || (!rebuild.needed && !rebuilding)) return null;
  return (
    <div className="rb-banner" role="status">
      <TriangleAlert size={14} aria-hidden />
      <span>{rebuilding ? t.rebuild.running : t.rebuild.banner}</span>
      {rebuilding ? <Spinner /> : rebuild.available && rebuild.missing_tools.length > 0 ? (
        <span className="small">{t.rebuild.devShort}</span>
      ) : rebuild.available ? (
        <button type="button" className="btn warnsub" disabled={game.running} onClick={() => setAsk(true)}>
          <Hammer size={14} aria-hidden />{t.rebuild.bannerCta}
        </button>
      ) : <span className="small">{t.rebuild.missing}</span>}
      {ask && <RebuildConfirm onClose={() => setAsk(false)} onGo={() => { setAsk(false); setTab("kit"); void runRebuild(); }} />}
    </div>
  );
}

/** Bloco da página Kit: estado, botão, resultado e saída da reconstrução. */
export function RebuildPanel() {
  const { t } = useI18n();
  const { rebuild, rebuilding, rebuildResult, runRebuild, game, kitBusy, kit } = useStore();
  const { kitLog } = useLive();
  const [ask, setAsk] = useState(false);
  // instalar a build refeita fica no cartao Build nativa da pagina Kit (com confirmacao); aqui so reconstruir
  const out = kitLog.filter((e) => e.action === "rebuild").map((e) => e.line).join("\n");
  const r = rebuildResult;

  if (!rebuild || !kit || kit.dist) return null;
  const state = rebuild.native_in_place ? t.rebuild.inPlace : rebuild.ready ? t.rebuild.ready : rebuild.needed ? t.rebuild.needed : null;
  return (
    <div className="rb-panel">
      <div className="flex wrap" style={{ alignItems: "center", gap: 10 }}>
        {rebuild.tag && <Badge kind="muted" icon={false}>{rebuild.tag}</Badge>}
        {state && <span className="sub">{state}</span>}
      </div>
      {!rebuild.available ? <p className="sub small">{t.rebuild.missing}</p>
        : rebuild.missing_tools.length > 0 && !rebuilding ? <DevToolsCard missing={rebuild.missing_tools} /> : (
        <div className="flex wrap" style={{ marginTop: 8 }}>
          <button type="button" className={`btn ${rebuild.needed ? "warnbtn" : "sub"}`} disabled={rebuilding || kitBusy || game.running} onClick={() => setAsk(true)}>
            {rebuilding ? <Spinner /> : <Hammer size={14} aria-hidden />}{t.kit.rebuild}
          </button>
        </div>
      )}
      {rebuilding && <div className="warn small"><TriangleAlert size={12} aria-hidden /> {t.rebuild.running}</div>}
      {r && !rebuilding && r.exit_code === 3 && rebuild.missing_tools.length === 0 && <DevToolsCard missing={[]} />}
      {r && !rebuilding && r.exit_code !== 3 && (
        <div className={`rec ${r.ok ? "" : "warnbox"}`} style={{ marginTop: 10 }}>
          {r.exit_code === 0 ? tpl(t.rebuild.ok, { tag: r.tag ?? "?" })
            : `${t.rebuild.failed} ${failWhy(r, t)}`}
        </div>
      )}
      {r?.conflicts && (
        <>
          <div className="sub small" style={{ marginTop: 8 }}>{tpl(t.rebuild.conflicts, { dir: r.work_dir?.split(/[\\/]/).filter(Boolean).pop() ?? "?" })}</div>
          <LogBox text={r.conflicts} empty="" height={160} label={tpl(t.rebuild.conflicts, { dir: r.work_dir?.split(/[\\/]/).filter(Boolean).pop() ?? "?" })} />
        </>
      )}
      {(rebuilding || out) && <LogBox text={out} empty="..." height={200} label={t.kit.output} />}
      {ask && <RebuildConfirm onClose={() => setAsk(false)} onGo={() => { setAsk(false); void runRebuild(); }} />}
    </div>
  );
}
