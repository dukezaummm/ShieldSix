import { CircleCheck, Clock, Copy, FileText, FolderOpen, TriangleAlert, X } from "lucide-react";
import { api, type CrashBrief } from "../api";
import { tpl, useI18n, type Dict } from "../i18n";
import { useStore } from "../state/store";
import "../styles/saves.css";

/** O motivo curto, na lingua da tela: o codigo da excecao conhecido, o codigo de saida, ou o generico. */
export function crashReason(c: CrashBrief, t: Dict): string {
  const r = t.crash.codes as Record<string, string>;
  if (c.kind === "headless") return t.crash.headless;
  if (c.code && r[c.code]) return r[c.code];
  if (c.code) return tpl(t.crash.exception, { code: c.code });
  if (c.kind === "exit" && c.exit_code !== null) return tpl(t.crash.exitCode, { code: c.exit_code });
  return t.crash.unknown;
}

/** Inicio: depois que o jogo fechou com erro (ou ficou sem janela), um cartao calmo com o motivo curto,
 *  "Abrir relatorio" e "Copiar". Nada em saida limpa; nunca impede o Jogar; o X esconde. */
export function CrashCard() {
  const { t, f } = useI18n();
  const { crash, dismissCrash, crashReport, run, toast } = useStore();
  if (!crash) return null;
  // o relatorio vai ao time sozinho: "enviado" ou "guardado" (sem internet) quando o backend contar
  const report = crashReport && crashReport.id === crash.id ? crashReport.state : null;
  const where = crash.location ? tpl(t.crash.where, { at: crash.location }) : null;
  const line = [crash.head ?? crashReason(crash, t), where, f.datetime(crash.at)].filter(Boolean).join(" · ");
  const copy = async () => {
    const text = await run(() => api.crashReportText(crash.id));
    if (text === undefined) return;
    void navigator.clipboard?.writeText(text).then(() => toast(t.crash.copied, "ok"), () => toast(t.crash.copyFail, "warn"));
  };
  return (
    <div className="crash-card play-in" role="status">
      <div className="crash-card-t">
        <strong>{crash.kind === "headless" ? t.crash.titleHeadless : t.crash.title}</strong>
        <span className="muted" title={line}>{line}</span>
        {crash.hint && <span className="small">{t.crash.hints[crash.hint]}</span>}
        {report && (
          <span className="small crash-card-sent" role="status">
            {report === "sent" ? <CircleCheck size={13} aria-hidden /> : <Clock size={13} aria-hidden />}
            {report === "sent" ? t.crash.sent : t.crash.queued}
          </span>
        )}
      </div>
      <div className="crash-card-act">
        <button type="button" className="btn sub sm" onClick={() => void run(() => api.crashReportOpen(crash.id))}><FileText size={13} aria-hidden />{t.crash.open}</button>
        <button type="button" className="btn sub sm" onClick={() => void copy()}><Copy size={13} aria-hidden />{t.crash.copy}</button>
        <button type="button" className="mem-line-x" aria-label={t.common.close} title={t.common.close} onClick={dismissCrash}><X size={12} aria-hidden /></button>
      </div>
    </div>
  );
}

/** Inicio: aviso fixo da pasta do jogo recusada no Jogar ("Escolher a pasta do jogo") ou do jogo que fechou
 *  ao abrir (com o motivo). O X esconde; some sozinho no proximo Jogar ou com a pasta trocada. */
export function NoticeCard() {
  const { t } = useI18n();
  const { notice, dismissNotice, pickGameDir, game } = useStore();
  if (!notice) return null;
  const isDir = notice.kind === "game_dir";
  return (
    <div className="crash-card play-in" role="alert">
      <div className="crash-card-t">
        <strong><TriangleAlert size={14} aria-hidden /> {isDir ? t.toast.gameDirTitle : t.toast.earlyTitle}</strong>
        <span className="small">{notice.text}</span>
      </div>
      <div className="crash-card-act">
        {notice.pick && (
          <button type="button" className="btn sub sm" disabled={game.running} onClick={() => void pickGameDir()}><FolderOpen size={13} aria-hidden />{t.toast.pickGameDir}</button>
        )}
        <button type="button" className="mem-line-x" aria-label={t.common.close} title={t.common.close} onClick={dismissNotice}><X size={12} aria-hidden /></button>
      </div>
    </div>
  );
}
