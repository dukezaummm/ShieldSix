import { useEffect, useState } from "react";
import { ArchiveRestore, ChevronRight, FolderOpen, RefreshCw, TriangleAlert, Vault as VaultIcon } from "lucide-react";
import { api, type HeapMb, type RestoreReport, type SettingDiff, type StepStatus, type VaultStatus } from "../api";
import { tpl, useI18n } from "../i18n";
import { useLive, useStore } from "../state/store";
import { kitSay, resultToast } from "../lib/result";
import { Badge, type BadgeKind } from "./Badge";
import { LogBox } from "./LogBox";
import { Modal } from "./Modal";
import { Label } from "./Panel";
import { Skeleton, Spinner } from "./Skeleton";
import { Tooltip } from "./Tooltip";

const STEP: Record<StepStatus, BadgeKind> = { ok: "ok", warn: "warn", fail: "bad", skip: "muted" };

/** Seção Cofre da página Kit: estado, sincronizar, restaurar na build deste ShieldSix. */
export function VaultSection() {
  const { t, f } = useI18n();
  const { game, run, track, setHeapPending, toast, savePrefs, prefs, refreshInfo, refreshKit, refreshProfiles, refreshRebuild, refreshPrefs } = useStore();
  const { kitLog } = useLive();
  const [st, setSt] = useState<VaultStatus | null>(null);
  const [busy, setBusy] = useState<"sync" | "restore" | "settings" | "heap" | null>(null);
  const [confirm, setConfirm] = useState(false);
  const [report, setReport] = useState<RestoreReport | null>(null);
  const [diff, setDiff] = useState<SettingDiff[] | null>(null);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const [showOut, setShowOut] = useState(false);

  const load = async () => { const v = await run(api.vaultStatus); if (v) setSt(v); };
  useEffect(() => { void load(); }, []);

  const sync = async () => {
    setBusy("sync");
    setShowOut(true);
    const r = await run(api.vaultSync);
    setBusy(null);
    if (r) toast(tpl(t.vault.synced, { copied: r.copied, unchanged: r.unchanged, removed: r.removed }), "ok");
    await load();
  };

  // restaura so na build que veio com o launcher: o backend escolhe a pasta, a tela nao
  const restore = async () => {
    setConfirm(false);
    setBusy("restore");
    setShowOut(true);
    setReport(null);
    const r = await track(api.vaultRestore);
    setBusy(null);
    if (r) {
      setReport(r);
      toast(`${t.vault.restore}: ${r.ok ? t.common.done : t.common.failed}`, r.ok ? "ok" : "error");
      if (r.settings_diff.length) { setDiff(r.settings_diff); setPicked(new Set(r.settings_diff.map((d) => d.key))); }
    }
    await Promise.all([refreshPrefs(), refreshInfo(), refreshKit(), refreshProfiles(), refreshRebuild(), load()]);
  };

  const applySettings = async () => {
    if (!report || !diff) return;
    const keys = [...picked];
    setDiff(null);
    setBusy("settings");
    const r = await run(() => api.vaultApplySettings(keys));
    setBusy(null);
    if (r) { const m = resultToast(r, t); toast(m.text, m.kind); await refreshKit(); }
  };

  const setHeap = async (mb: number) => {
    if (mb !== 1024 && mb !== 2048) return;
    setBusy("heap");
    const r = await track(() => api.setHeap(mb as HeapMb));
    setBusy(null);
    if (r) {
      // o kit le o heap do play.log: ate a proxima abertura, a tela Tecnologias mostra o pedido
      if (r.ok) setHeapPending(mb);
      toast(r.ok ? `${t.common.done}: ${mb} MB, ${t.tech.heapPending}` : t.common.failed, r.ok ? "ok" : "error");
      await refreshKit();
    }
  };

  const changeDir = async () => {
    const d = await run(() => api.pickFolder(t.vault.pickDir));
    if (d) { await savePrefs({ vault_dir: d }); await load(); }
  };

  const source = st?.source === "prefs" ? t.vault.sourcePrefs : st?.source === "exe" ? t.vault.sourceExe : t.vault.sourceLocal;
  const snap = st?.snapshot ?? null;
  const out = kitLog.filter((e) => e.action === "vault" || (busy === "restore" && e.action !== "rebuild")).map((e) => e.line).join("\n");
  const heapSaved = report?.heap_saved ?? null;
  const heapDiff = report && heapSaved !== null && report.heap_current !== null && heapSaved !== report.heap_current && (heapSaved === 1024 || heapSaved === 2048);

  return (
    <div className="vault">
      <Label hint={busy && <span className="running-tag">{busy === "sync" ? t.vault.syncing : busy === "restore" ? t.vault.restoring : t.kit.running}</span>}><VaultIcon size={13} aria-hidden /> {t.vault.title}<Tooltip text={t.vault.explain} /></Label>
      <p className="help-p top">{t.vault.sub}</p>
      {!st ? <Skeleton h={48} /> : (
        <div className="vault-grid">
          <div className="wide"><span className="th-k">{t.vault.dir}</span><span className="vault-v">{st.dir.split(/[\\/]/).filter(Boolean).pop() ?? st.dir}</span><span className="vault-s">{source}</span></div>
          <div><span className="th-k">{t.vault.lastSync}</span><span className="vault-v">{st.last_sync ? f.datetime(st.last_sync) : t.vault.never}</span></div>
          <div><span className="th-k">{t.vault.files}</span><span className="vault-v">{f.num(st.files)}</span></div>
          <div><span className="th-k">{t.vault.size}</span><span className="vault-v">{f.bytes(st.bytes)}</span></div>
        </div>
      )}
      {st?.error && <div className="warn small"><TriangleAlert size={12} aria-hidden /> {kitSay(st.error, t)}</div>}
      {st && !st.last_sync && <p className="sub small">{t.vault.empty}</p>}
      {snap && (
        <div className="chips vault-snap" aria-label={t.vault.snapshot}>
          <span className="chip">{t.vault.profile}: {snap.profile ?? "-"}</span>
          <span className="chip">{t.vault.version}: {snap.larp_version ?? "-"}</span>
          <span className="chip">{t.vault.heap}: {snap.heap_mb ? `${snap.heap_mb} MB` : "-"}</span>
        </div>
      )}
      <div className="flex wrap vault-act">
        <button type="button" className="btn cyan" disabled={busy !== null || !st?.writable} onClick={() => void sync()}>
          {busy === "sync" ? <Spinner /> : <RefreshCw size={14} aria-hidden />}{t.vault.sync}
        </button>
        <button type="button" className="btn warnsub" disabled={busy !== null || game.running || !st?.last_sync} onClick={() => setConfirm(true)}>
          {busy === "restore" ? <Spinner /> : <ArchiveRestore size={14} aria-hidden />}{t.vault.restore}
        </button>
      </div>
      {/* pasta do cofre: mexe-se pouco, fica recolhida */}
      <details className="kit-adv">
        <summary><ChevronRight size={13} aria-hidden />{t.kitv.advanced}</summary>
        <div className="flex wrap vault-act">
          <button type="button" className="btn sub sm" disabled={busy !== null} onClick={() => void changeDir()}>
            <FolderOpen size={13} aria-hidden />{t.vault.changeDir}
          </button>
          {prefs?.vault_dir && (
            <button type="button" className="btn sub sm" disabled={busy !== null} onClick={() => void savePrefs({ vault_dir: null }).then(load)}>{t.vault.resetDir}</button>
          )}
        </div>
      </details>
      {game.running && <div className="warn small"><TriangleAlert size={12} aria-hidden /> {t.common.gameOpenBlocked}</div>}

      {report && (
        <div className="vault-report">
          <div className="sub" style={{ fontWeight: 700 }}>{t.vault.checklist}</div>
          <ul className="checks">
            {report.steps.map((s, i) => (
              <li key={i}><Badge kind={STEP[s.status] ?? "muted"}>{t.common[s.status]}</Badge><span>{kitSay(s.text, t)}</span></li>
            ))}
          </ul>
          {heapDiff && (
            <div className="flex wrap" style={{ alignItems: "center", marginTop: 8 }}>
              <span className="sub">{tpl(t.vault.heapOffer, { cur: report.heap_current ?? "?", saved: heapSaved ?? "?" })}</span>
              <button type="button" className="btn sub" disabled={busy !== null || game.running} onClick={() => void setHeap(heapSaved ?? 0)}>
                {tpl(t.vault.heapBtn, { mb: heapSaved ?? "?" })}
              </button>
            </div>
          )}
        </div>
      )}
      {showOut && <LogBox text={out} empty="..." height={180} label={t.kit.output} />}

      {confirm && (
        <Modal title={t.vault.restoreTitle} tone="warn" confirmLabel={t.vault.restore} onClose={() => setConfirm(false)} onConfirm={() => void restore()}>
          <p className="sub">{t.vault.restoreLead}</p>
          <ol className="list">
            {[t.vault.s1, t.vault.s2, t.vault.s3].map((s, i) => <li key={i}>{s}</li>)}
          </ol>
          <div className="rec warnbox"><TriangleAlert size={14} aria-hidden /> {t.vault.restoreNote}</div>
        </Modal>
      )}
      {diff && (
        <Modal title={t.vault.diffTitle} tone="warn" confirmLabel={t.vault.applySel} busy={picked.size === 0} onClose={() => setDiff(null)} onConfirm={() => void applySettings()}>
          <p className="sub">{t.vault.diffLead}</p>
          <table className="diff-t">
            <thead><tr><th /><th>{t.vault.key}</th><th>{t.vault.current}</th><th>{t.vault.saved}</th></tr></thead>
            <tbody>
              {diff.map((d) => (
                <tr key={d.key}>
                  <td>
                    <input type="checkbox" aria-label={d.key} checked={picked.has(d.key)} onChange={(e) => {
                      const n = new Set(picked);
                      if (e.target.checked) n.add(d.key); else n.delete(d.key);
                      setPicked(n);
                    }} />
                  </td>
                  <td className="mono">{d.key}</td><td>{d.current ?? "-"}</td><td><b>{d.saved}</b></td>
                </tr>
              ))}
            </tbody>
          </table>
        </Modal>
      )}
    </div>
  );
}
