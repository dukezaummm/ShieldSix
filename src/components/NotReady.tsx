// Estado vazio calmo para telas que dependem da build do ShieldSix no lugar (Tecnologias, Mods, Opcoes):
// sem pasta ou sem dados e um estado normal da primeira abertura, nunca um toast vermelho nem esqueleto eterno.
import { ArrowRight, PackageOpen } from "lucide-react";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";

export function NotReady() {
  const { t } = useI18n();
  const { setTab } = useStore();
  return (
    <div className="empty" role="status">
      <PackageOpen size={28} aria-hidden />
      <span className="empty-h">{t.common.notReady}</span>
      <span className="sub">{t.common.notReadyD}</span>
      <button type="button" className="btn sub" onClick={() => setTab("updates")}>{t.nav.updates}<ArrowRight size={13} aria-hidden /></button>
    </div>
  );
}
