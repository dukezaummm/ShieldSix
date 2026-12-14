import { TriangleAlert } from "lucide-react";
import { api } from "../api";
import { tpl, useI18n } from "../i18n";
import { Markdown } from "../lib/Markdown";
import { useLauncher } from "../state/launcher";
import { useStore } from "../state/store";
import { Modal } from "./Modal";

/** Aviso de versao nova do launcher. "Depois" some com ele ate a proxima abertura; "Atualizar agora" leva a Atualizacoes e instala. */
export function LauncherPrompt() {
  const { t } = useI18n();
  const { game, setTab, run } = useStore();
  const { launcher, prompt, dismissPrompt, installLauncher } = useLauncher();
  const rel = launcher?.available;
  if (!prompt || !launcher || !rel) return null;
  // copia portatil (zip): o botao abre a pagina de download, o jogo aberto nao atrapalha
  const portable = !!launcher.portable;
  return (
    <Modal
      title={tpl(t.lup.newTitle, { from: launcher.current.replace(/^v/, ""), to: rel.version.replace(/^v/, "") })}
      confirmLabel={portable ? t.lup.download : t.lup.now} cancelLabel={t.lup.later} busy={game.running && !portable}
      onClose={dismissPrompt}
      onConfirm={() => { dismissPrompt(); setTab("updates"); void installLauncher(); }}
    >
      <p className="sub">{portable ? t.lup.portableLead : t.lup.newLead}</p>
      <div className="lup-notes">
        {rel.notes ? <Markdown text={rel.notes} onOpen={(u) => void run(() => api.openUrl(u))} /> : <p className="sub small">{t.lup.noNotes}</p>}
      </div>
      {game.running && !portable && <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /> {t.lup.gameOpen}</div>}
    </Modal>
  );
}
