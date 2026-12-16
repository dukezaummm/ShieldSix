import { Loader2 } from "lucide-react";
import { useEffect, useId, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { useI18n } from "../i18n";
import { isTopModal, pushModal } from "../lib/modalStack";

/** Modal com foco preso, Esc fecha, clique fora fecha. tone=warn pinta o botao de confirmar em amarelo,
 *  tone=danger em vermelho (acao destrutiva).
 *  enterConfirms: o foco comeca no botao de confirmar e Enter confirma (fora de outro botao ou campo). */
export function Modal({ title, children, onClose, onConfirm, confirmLabel, cancelLabel, tone = "normal", busy, loading, loadingLabel, enterConfirms, extra }: {
  title: string;
  children: ReactNode;
  onClose: () => void;
  onConfirm?: () => void;
  confirmLabel?: string;
  /** Rotulo do botao de fechar (padrao: Cancelar / Fechar). */
  cancelLabel?: string;
  tone?: "normal" | "warn" | "danger";
  busy?: boolean;
  /** trabalhando de verdade (não só bloqueado): spinner no botão e nada fecha o modal */
  loading?: boolean;
  /** texto do botão enquanto carrega (padrão: Aguarde) */
  loadingLabel?: string;
  enterConfirms?: boolean;
  /** Botao a mais entre o fechar e o confirmar (uma terceira escolha que nao e o Esc). */
  extra?: ReactNode;
}) {
  const { t } = useI18n();
  const id = useId();
  const box = useRef<HTMLDivElement>(null);
  const prevFocus = useRef<Element | null>(null);
  // onClose muda a cada render do pai (seta inline): o efeito roda so ao abrir, sem roubar o foco depois
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  const okRef = useRef<{ go?: () => void; busy?: boolean }>({});
  okRef.current = { go: onConfirm, busy };
  const enterRef = useRef(enterConfirms);

  useEffect(() => {
    const onClose = () => closeRef.current();
    const me = Symbol("modal");
    const pop = pushModal(me);
    prevFocus.current = document.activeElement;
    const ok = enterRef.current ? box.current?.querySelector<HTMLButtonElement>(".modal-actions .modal-ok:not([disabled])") : null;
    const first = ok ?? box.current?.querySelector<HTMLElement>("button, [href], input, textarea, [tabindex]:not([tabindex='-1'])");
    first?.focus();
    const onKey = (e: KeyboardEvent) => {
      // outro dialogo por cima: as teclas sao dele
      if (!isTopModal(me)) return;
      if (e.key === "Escape") { e.preventDefault(); onClose(); }
      if (e.key === "Enter" && enterRef.current && !e.repeat) {
        // num botao, link ou campo o Enter e dele (Cancelar cancela); fora disso confirma
        const el = e.target as HTMLElement | null;
        if (el?.closest("button, a, input, select, textarea, [role=radio], [role=button]")) return;
        const { go, busy } = okRef.current;
        if (go && !busy) { e.preventDefault(); go(); }
      }
      if (e.key === "Tab" && box.current) {
        const els = Array.from(box.current.querySelectorAll<HTMLElement>("button:not([disabled]), [href], input:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex='-1'])"));
        if (els.length === 0) return;
        const a = els[0];
        const z = els[els.length - 1];
        if (e.shiftKey && document.activeElement === a) { e.preventDefault(); z.focus(); }
        else if (!e.shiftKey && document.activeElement === z) { e.preventDefault(); a.focus(); }
      }
    };
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("keydown", onKey);
      pop();
      if (prevFocus.current instanceof HTMLElement) prevFocus.current.focus();
    };
  }, []);

  // fora da .content (que e um contexto de empilhamento abaixo do dock): direto na .app, acima do dock
  return createPortal(
    <div className="modal-bg" onMouseDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div className="modal" role="dialog" aria-modal="true" aria-labelledby={id} ref={box}>
        <h2 id={id}>{title}</h2>
        <div className="modal-body">{children}</div>
        <div className="modal-actions">
          <button type="button" className="btn sub" onClick={onClose} disabled={loading}>{cancelLabel ?? (onConfirm ? t.common.cancel : t.common.close)}</button>
          {extra}
          {onConfirm && (
            <button type="button" className={`btn modal-ok ${tone === "warn" ? "warnbtn" : tone === "danger" ? "danger" : "primary"}`} onClick={onConfirm} disabled={busy || loading} aria-busy={loading || undefined}>
              {loading && <Loader2 size={14} className="spinning" aria-hidden />}
              {loading ? (loadingLabel ?? t.common.wait) : (confirmLabel ?? t.common.confirm)}
            </button>
          )}
        </div>
      </div>
    </div>,
    modalHost(),
  );
}

/** Onde os modais entram: a .app (variaveis do tema e o modo jogo aberto valem), senao o body. */
export function modalHost(): HTMLElement {
  return document.querySelector<HTMLElement>(".app") ?? document.body;
}
