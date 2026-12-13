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
  return (
    <Modal
      title={tpl(t.lup.newTitle, { from: launcher.current.replace(/^v/, ""), to: rel.version.replace(/^v/, "") })}
      confirmLabel={t.lup.now} cancelLabel={t.lup.later} busy={game.running}
      onClose={dismissPrompt}
      onConfirm={() => { dismissPrompt(); setTab("updates"); void installLauncher(); }}
    >
      <p className="sub">{t.lup.newLead}</p>
      <div className="lup-notes">
        {rel.notes ? <Markdown text={rel.notes} onOpen={(u) => void run(() => api.openUrl(u))} /> : <p className="sub small">{t.lup.noNotes}</p>}
      </div>
      {game.running && <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /> {t.lup.gameOpen}</div>}
    </Modal>
  );
}
