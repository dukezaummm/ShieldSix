import { useEffect, useState } from "react";
import { api, on } from "../api";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";
import { Modal } from "./Modal";

/** "Sair" da bandeja com o jogo aberto: a janela volta e pergunta antes de fechar o launcher. */
export function QuitAsk() {
  const { t } = useI18n();
  const { run } = useStore();
  const [open, setOpen] = useState(false);
  useEffect(() => on("quit-ask", () => setOpen(true)), []);
  if (!open) return null;
  const q = t.quitAsk;
  return (
    <Modal title={q.title} tone="warn" confirmLabel={q.quit} cancelLabel={q.stay}
      onClose={() => setOpen(false)}
      onConfirm={() => { setOpen(false); void run(() => api.quitApp()); }}>
      <p className="sub">{q.body}</p>
    </Modal>
  );
}
