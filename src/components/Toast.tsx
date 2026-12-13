import { X } from "lucide-react";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";

export function Toasts() {
  const { toasts, dismissToast } = useStore();
  const { t } = useI18n();
  return (
    <div className="toasts" role="status" aria-live="polite">
      {toasts.map((x) => (
        <div key={x.id} className={`toast ${x.kind}`}>
          <span>{x.text}</span>
          {x.action && (
            <button type="button" className="toast-act" onClick={() => { x.action?.run(); dismissToast(x.id); }}>{x.action.label}</button>
          )}
          <button type="button" className="toast-x" aria-label={t.common.close} onClick={() => dismissToast(x.id)}><X size={13} aria-hidden /></button>
        </div>
      ))}
    </div>
  );
}
