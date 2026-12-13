import { useState } from "react";
import { api } from "../api";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";

/** Trocar a pasta do jogo (Sobre e Inicio): o dialogo de pasta, o backend acha a instalacao em volta
 *  (a propria pasta, ate duas pastas dentro dela ou a de cima) e grava a pasta resolvida. */
export function useLarpPick() {
  const { t } = useI18n();
  const { run, toast, afterLarpChanged } = useStore();
  const [picking, setPicking] = useState(false);
  const pick = async () => {
    setPicking(true);
    try {
      const dir = await run(() => api.pickFolder(t.about.pickTitle));
      if (!dir) return;
      const i = await run(() => api.setLarpDir(dir));
      if (i) {
        toast(t.about.larpChanged, "ok");
        // prefs (larp_dir), versao instalada, sessoes e build mudam com a pasta
        await afterLarpChanged();
      }
    } finally {
      setPicking(false);
    }
  };
  return { pick, picking };
}
