import { useCallback, useEffect, useState } from "react";
import { Folder, FolderInput, RotateCcw, Undo2 } from "lucide-react";
import { api, type ImportLast, type ImportPlan, type SaveBackup, type SavesStatus } from "../api";
import { Modal } from "./Modal";
import { Pane, Row } from "./Panel";
import { Switch } from "./Switch";
import { tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";
import "../styles/saves.css";

/** Sobre > Saves: liga/desliga o backup antes de jogar, lista os backups (Restaurar, Abrir pasta). */
export function SavesPane() {
  const { t, f } = useI18n();
  const s = t.saves;
  const { prefs, info, game, savePrefs, run, track, toast } = useStore();
  const running = game.running || !!info?.game_running;
  const [st, setSt] = useState<SavesStatus | null>(null);
  const [ask, setAsk] = useState<SaveBackup | null>(null);
  const [busy, setBusy] = useState(false);
  // copia de outra instalacao: a pasta escolhida, o plano (o que copia, o que renomeia) e a ultima copia (Desfazer)
  const [imp, setImp] = useState<{ path: string; plan: ImportPlan } | null>(null);
  const [last, setLast] = useState<ImportLast | null>(null);
  const [askUndo, setAskUndo] = useState(false);
  const load = useCallback(async () => {
    setSt((await run(api.savesStatus)) ?? null);
    setLast((await api.savesImportLast().catch(() => null)) ?? null);
  }, [run]);
  // de novo quando o jogo fecha (backup "depois de jogar") e quando a pasta do LARP muda
  useEffect(() => { void load(); }, [load, running, info?.larp_dir]);

  const size = (b: number) => (b < 1024 * 1024 ? `${f.num(Math.max(1, Math.round(b / 1024)), 0)} KB` : f.bytes(b));
  const reason = (r: string) => (r === "after" ? s.rAfter : r === "restore" ? s.rRestore : r === "import" ? s.rImport : s.rPlay);
  const enabled = prefs ? prefs.save_backup !== false : true;

  const restore = async (b: SaveBackup) => {
    setBusy(true);
    const r = await track(() => api.savesRestore(b.id));
    setBusy(false);
    setAsk(null);
    if (r !== undefined) toast(tpl(s.restored, { when: f.datetime(b.created) }), "ok");
    await load();
  };

  const pickImport = async () => {
    const dir = await run(() => api.pickFolder(s.importPick));
    if (!dir) return;
    const plan = await run(() => api.savesImportPlan(dir));
    if (plan) setImp({ path: dir, plan });
  };
  const doImport = async () => {
    if (!imp) return;
    setBusy(true);
    const r = await track(() => api.savesImportApply(imp.path));
    setBusy(false);
    setImp(null);
    if (r) toast(r.kept.length > 0 ? tpl(s.importDone, { n: r.copied, k: r.kept.length }) : tpl(s.importDoneNew, { n: r.copied }), "ok");
    await load();
  };
  const doUndo = async () => {
    setBusy(true);
    const r = await track(() => api.savesImportUndo());
    setBusy(false);
    setAskUndo(false);
    if (r) toast(s.undone, "ok");
    await load();
  };

  return (
    <>
    <Pane label={s.title} className="saves-pane" hint={st?.source_short ?? undefined}
      actions={<button type="button" className="btn sub sm" onClick={() => void run(() => api.savesOpen(null))}><Folder size={13} aria-hidden />{s.openAll}</button>}>
      {prefs && (
        <Row title={s.toggle} desc={s.toggleD}>
          <Switch on={enabled} label={s.toggle} onChange={(v) => void savePrefs({ save_backup: v })} />
        </Row>
      )}
      {st && !st.found && <p className="help-p">{s.noSaves}</p>}
      {st?.pending && <p className="help-p warn">{s.pending}</p>}
      {st && st.found && st.backups.length === 0 && <p className="help-p">{s.empty}</p>}
      {st && st.backups.length > 0 && (
        <ul className="saves-list">
          {st.backups.map((b) => (
            <li key={b.id}>
              <span className="saves-when">{f.datetime(b.created)}</span>
              <span className="saves-meta muted" title={`${reason(b.reason)} · ${tpl(s.files, { n: b.files })} · ${size(b.bytes)}`}>{reason(b.reason)} · {tpl(s.files, { n: b.files })} · {size(b.bytes)}</span>
              <span className="saves-act">
                <button type="button" className="btn sub sm" disabled={running || busy} title={running ? s.closeGame : undefined} onClick={() => setAsk(b)}>
                  <RotateCcw size={13} aria-hidden />{s.restore}
                </button>
                <button type="button" className="btn sub sm" aria-label={`${s.open} ${f.datetime(b.created)}`} title={s.open} onClick={() => void run(() => api.savesOpen(b.id))}>
                  <Folder size={13} aria-hidden />
                </button>
              </span>
            </li>
          ))}
        </ul>
      )}
      {running && st && st.backups.length > 0 && <p className="help-p">{s.closeGame}</p>}
      <Row title={s.importTitle} desc={s.importD}>
        <button type="button" className="btn sub sm" disabled={running || busy} title={running ? s.importClose : undefined} onClick={() => void pickImport()}>
          <FolderInput size={13} aria-hidden />{s.importBtn}
        </button>
      </Row>
      {last && !last.undone && (
        <Row title={s.undoTitle} desc={tpl(s.undoD, { when: f.datetime(last.at), src: last.source_short, n: last.items })}>
          <button type="button" className="btn sub sm" disabled={running || busy} title={running ? s.importClose : undefined} onClick={() => setAskUndo(true)}>
            <Undo2 size={13} aria-hidden />{s.undo}
          </button>
        </Row>
      )}
    </Pane>
    {/* fora do Pane: o painel tem filtro e prenderia o modal (position fixed) dentro dele */}
    {ask && (
        <Modal title={s.askTitle} tone="warn" confirmLabel={s.restore} busy={busy || running}
          onClose={() => { if (!busy) setAsk(null); }} onConfirm={() => void restore(ask)}>
          <p>{tpl(s.askBody, { when: f.datetime(ask.created) })}</p>
          <p className="muted">{s.askSafe}</p>
        </Modal>
      )}
    {imp && (
        <Modal title={s.importAskTitle} tone="warn" confirmLabel={s.importConfirm} busy={busy || running}
          onClose={() => { if (!busy) setImp(null); }} onConfirm={() => void doImport()}>
          <p>{tpl(s.importFrom, { src: imp.plan.source_short })}</p>
          <ul className="import-list">
            {imp.plan.items.map((i) => (
              <li key={i.rel}>
                <code>{i.rel}</code>
                <span className={i.keep_as ? "import-keep" : "muted"}>
                  {i.keep_as ? tpl(s.importKeep, { name: i.keep_as }) : s.importNew}{i.dir ? ` · ${tpl(s.files, { n: i.files })} · ${size(i.bytes)}` : ""}
                </span>
              </li>
            ))}
          </ul>
          <p className="muted">{imp.plan.renames > 0 ? tpl(s.importSafe, { n: imp.plan.renames }) : s.importSafeNew}</p>
        </Modal>
      )}
    {askUndo && last && (
        <Modal title={s.undoAskTitle} tone="warn" confirmLabel={s.undo} busy={busy || running}
          onClose={() => { if (!busy) setAskUndo(false); }} onConfirm={() => void doUndo()}>
          <p>{tpl(s.undoAskBody, { when: f.datetime(last.at), src: last.source_short })}</p>
          <p className="muted">{s.undoAskSafe}</p>
        </Modal>
      )}
    </>
  );
}
