import { BellOff, CircleCheck, Clock, Copy, FileText, FolderOpen, MemoryStick, PackageX, Play, TriangleAlert, Video, Wrench, X } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type CrashBrief } from "../api";
import type { Outsider } from "../api/saves";
import { tpl, useI18n, type Dict } from "../i18n";
import { crashCodeExplanation } from "../crash-code-details";
import { useStore } from "../state/store";
import { Modal } from "./Modal";
import "../styles/saves.css";

/** O motivo curto, na lingua da tela: o codigo da excecao conhecido, o codigo de saida, ou o generico. */
export function crashReason(c: CrashBrief, t: Dict): string {
  const r = t.crash.codes as Record<string, string>;
  if (c.kind === "headless") return t.crash.headless;
  if (c.kind === "unfinished") return t.crash.unfinished;
  if (c.code && r[c.code]) return r[c.code];
  if (c.code) return tpl(t.crash.exception, { code: c.code });
  if (c.kind === "exit" && c.exit_code !== null) return tpl(t.crash.exitCode, { code: c.exit_code });
  return t.crash.unknown;
}

/** O nome do programa de fora na lingua da tela; um mod leva o arquivo. */
function outsideName(o: Outsider, t: Dict): string {
  return tpl(t.crash.outside[o.id].name, { file: o.module });
}

/** Programas de fora dentro do jogo na hora do erro: quem estava com o erro (nao o ShieldSix) e o proximo passo
 *  de cada um no caminho do erro (cada mod na sua linha). Os que so estavam ligados ao jogo vao numa linha leve,
 *  sem pedir para tirar. */
export function OutsideLines({ outs }: { outs: Outsider[] }) {
  const { t } = useI18n();
  if (outs.length === 0) return null;
  const stack = outs.filter((o) => o.in_stack);
  const loaded = outs.filter((o) => !o.in_stack);
  // um programa conhecido numa linha so; cada mod na sua
  const lines = new Map<string, Outsider>();
  for (const o of stack) {
    const key = o.id === "mod" ? `mod:${o.module.toLowerCase()}` : o.id;
    if (!lines.has(key)) lines.set(key, o);
  }
  const fault = stack.find((o) => o.at_fault);
  const lead = fault ? tpl(t.crash.outsideFault, { name: outsideName(fault, t) })
    : stack.length > 0 ? t.crash.outsideStack : t.crash.outsideLoaded;
  const names = [...new Set(loaded.map((o) => outsideName(o, t)))].join(", ");
  return (
    <span className="small crash-card-out">
      {stack.length > 0 ? <strong><TriangleAlert size={13} aria-hidden /> {lead}</strong> : <span>{lead}</span>}
      {[...lines].map(([key, o]) => (
        <span key={key}>{outsideName(o, t)}: {t.crash.outside[o.id].fix}</span>
      ))}
      {loaded.length > 0 && <span className="muted">{tpl(t.crash.outsideAlso, { names })}</span>}
    </span>
  );
}

/** Inicio: depois que o jogo fechou com erro (ou ficou sem janela), um cartao calmo com o motivo curto,
 *  "Abrir relatorio" e "Copiar". Nada em saida limpa; nunca impede o Jogar; o X esconde.
 *  "Abrir uma vez sem mods" vai pelo mesmo caminho do Jogar da Inicio (`onNoMods`, com a pergunta quando a
 *  verificacao do kit falha) e fica desligado quando o Jogar estaria (`blocked`). */
export function CrashCard({ blocked, onNoMods, onPlay }: { blocked: boolean; onNoMods: () => void; onPlay: () => void }) {
  const { t, f } = useI18n();
  const { crash, dismissCrash, crashReport, run, toast } = useStore();
  const [outsideModalOpen, setOutsideModalOpen] = useState(false);
  const [repairing, setRepairing] = useState(false);
  const outsideCount = crash?.outside?.length ?? 0;
  const crashId = crash?.id;
  const hasOutsidePrograms = outsideCount > 0;
  useEffect(() => {
    setOutsideModalOpen(Boolean(crashId && hasOutsidePrograms));
  }, [crashId, hasOutsidePrograms]);
  if (!crash) return null;
  // o relatorio vai ao time sozinho: "enviado" ou "guardado" (sem internet) quando o backend contar
  const report = crashReport && crashReport.id === crash.id ? crashReport.state : null;
  const where = crash.location ? tpl(t.crash.where, { at: crash.location }) : null;
  const codeExplanation = crashCodeExplanation(crash.code, t.crash.codeDetails, t.crash.codes);
  const line = [crash.head ?? crashReason(crash, t), where, f.datetime(crash.at)].filter(Boolean).join(" · ");
  const copy = async () => {
    const text = await run(() => api.crashReportText(crash.id));
    if (text === undefined) return;
    void navigator.clipboard?.writeText(text).then(() => toast(t.crash.copied, "ok"), () => toast(t.crash.copyFail, "warn"));
  };
  // "Reparar": so no clique, com o jogo fechado; o que foi feito volta em linhas
  const repair = async () => {
    setRepairing(true);
    const lines = await run(api.crashRepair);
    setRepairing(false);
    if (lines === undefined) return;
    toast(lines.length > 0 ? lines.join("\n") : t.crash.repairNothing, "ok");
  };
  const title = crash.kind === "headless" ? t.crash.titleHeadless : crash.kind === "unfinished" ? t.crash.titleUnfinished : t.crash.title;
  return (
    <>
      {outsideModalOpen && outsideCount > 0 && (
        <Modal title={t.crash.outsideModalTitle} onClose={() => setOutsideModalOpen(false)} cancelLabel={t.crash.outsideModalClose}>
          <p className="small">{line}</p>
          {codeExplanation && <p className="small">{codeExplanation}</p>}
          <OutsideLines outs={crash.outside ?? []} />
          <p className="small muted">{t.crash.outsideCaveat}</p>
        </Modal>
      )}
      <div className="crash-card play-in" role="status">
        <div className="crash-card-t">
          <strong>{title}</strong>
          <span className="muted" title={line}>{line}</span>
          {crash.hint && crash.hint !== "outside_program" && <span className="small">{t.crash.hints[crash.hint]}</span>}
          {crash.kind === "unfinished" && <span className="small">{t.crash.unfinishedHint}</span>}
          {codeExplanation && <span className="small">{codeExplanation}</span>}
          {crash.kind !== "headless" && crash.code === "0xc0000409" && !crash.hint && (
            <span className="small">{t.crash.failFast}</span>
          )}
          {crash.commit_full != null && <span className="small crash-card-mem"><MemoryStick size={13} aria-hidden /> {tpl(t.crash.commitFull, { pct: crash.commit_full })}</span>}
          <OutsideLines outs={crash.outside ?? []} />
          {crash.no_mods && <span className="small muted">{t.crash.noModsHint}</span>}
          {report && (
            <span className="small crash-card-sent" role="status">
              {report === "sent" ? <CircleCheck size={13} aria-hidden /> : <Clock size={13} aria-hidden />}
              {report === "sent" ? t.crash.sent : t.crash.queued}
            </span>
          )}
        </div>
        <div className="crash-card-act">
          {crash.no_mods && (
            <button type="button" className="btn sub sm" disabled={blocked} title={t.crash.noModsHint} onClick={onNoMods}><PackageX size={13} aria-hidden />{t.crash.noMods}</button>
          )}
          {crash.kind !== "headless" && (
            <button type="button" className="btn sub sm" disabled={blocked} onClick={onPlay}><Play size={13} aria-hidden />{t.crash.relaunch}</button>
          )}
          {crash.kind !== "headless" && (
            <button type="button" className="btn sub sm" disabled={blocked || repairing} title={t.crash.repairHint} onClick={() => void repair()}><Wrench size={13} aria-hidden />{t.crash.repair}</button>
          )}
          <button type="button" className="btn sub sm" onClick={() => void run(() => api.crashReportOpen(crash.id))}><FileText size={13} aria-hidden />{t.crash.open}</button>
          <button type="button" className="btn sub sm" onClick={() => void copy()}><Copy size={13} aria-hidden />{t.crash.copy}</button>
          <button type="button" className="mem-line-x" aria-label={t.common.close} title={t.common.close} onClick={dismissCrash}><X size={12} aria-hidden /></button>
        </div>
      </div>
    </>
  );
}

/** Inicio: depois do Jogar, programas de captura ou sobreposicao abertos (OBS, RivaTuner, TikTok LIVE Studio,
 *  Medal). So aviso: o jogo ja esta abrindo. Cada programa tem o passo para evitar e "Nao avisar de novo". */
export function CaptureCard() {
  const { t } = useI18n();
  const { capture, dismissCapture, quietCapture } = useStore();
  if (capture.length === 0) return null;
  return (
    <div className="crash-card play-in" role="status">
      <div className="crash-card-t">
        <strong><Video size={14} aria-hidden /> {t.capture.title}</strong>
        <span className="small">{t.capture.lead}</span>
        <span className="small crash-card-out">
          {capture.map((id) => (
            <span key={id} className="capture-line">
              <span>{t.capture.names[id]}: {t.crash.outside[id].fix}</span>
              <button type="button" className="btn sub sm" onClick={() => void quietCapture(id)}><BellOff size={12} aria-hidden />{t.capture.quiet}</button>
            </span>
          ))}
        </span>
      </div>
      <div className="crash-card-act">
        <button type="button" className="mem-line-x" aria-label={t.common.close} title={t.common.close} onClick={dismissCapture}><X size={12} aria-hidden /></button>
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
