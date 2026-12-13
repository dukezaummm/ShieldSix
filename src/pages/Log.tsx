import { useCallback, useEffect, useState } from "react";
import { Copy, Download, RefreshCw, Trash2 } from "lucide-react";
import { api, IS_TAURI, quietApi } from "../api";
import { defaultExportPath, rememberPdfDir, withExt } from "../lib/pdfExport";
import { LogBox } from "../components/LogBox";
import { Modal } from "../components/Modal";
import { PageHead, Pane } from "../components/Panel";
import { Seg } from "../components/Seg";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";

type N = 200 | 500 | 1000;

/** "Limpar log" so limpa a tela: guarda a ultima linha vista e, nas leituras seguintes, mostra so o que
 *  veio depois dela. Fica na memoria ate o launcher fechar (trocar de aba nao traz as linhas de volta). */
let clearMark: string | null = null;

/** As linhas depois da marca de limpeza. Sem marca, tudo; marca fora do texto (play.log reescrito por
 *  outra partida ou linhas novas demais para a janela de N) tambem mostra tudo, pois tudo e novo. */
function afterMark(text: string, mark: string | null): string {
  if (!mark) return text;
  const lines = text.split(/\r?\n/);
  const at = lines.lastIndexOf(mark);
  if (at < 0) return text;
  return lines.slice(at + 1).join("\n").replace(/^\s+$/, "");
}

/** A ultima linha com texto (a marca de limpeza). */
function lastLine(text: string): string | null {
  const lines = text.split(/\r?\n/);
  for (let i = lines.length - 1; i >= 0; i--) if (lines[i].trim()) return lines[i];
  return null;
}

export function Log() {
  const { t, f } = useI18n();
  const { run, game, toast } = useStore();
  const [saving, setSaving] = useState(false);
  const [n, setN] = useState<N>(200);
  const [text, setText] = useState("");
  const [loading, setLoading] = useState(false);
  const [asking, setAsking] = useState(false);
  const [mark, setMark] = useState<string | null>(clearMark);
  const load = useCallback(async () => {
    setLoading(true);
    // sem pasta ou sem play.log ainda e estado normal: a caixa mostra o texto de vazio, sem toast
    const s = await quietApi.readLog(n).catch(() => "");
    setLoading(false);
    setText(afterMark(s, clearMark));
  }, [n]);
  useEffect(() => { void load(); }, [load]);
  // com o jogo aberto, atualiza sozinho a cada 4 s
  useEffect(() => {
    if (!game.running) return;
    const iv = window.setInterval(() => { void load(); }, 4000);
    return () => window.clearInterval(iv);
  }, [game.running, load]);

  // copia o que está na tela (as últimas N linhas), texto puro
  const copy = () => {
    if (!text) return;
    void navigator.clipboard?.writeText(text).then(() => toast(t.log.copied, "ok"), () => toast(t.log.copyFail, "warn"));
  };
  // limpa so a tela: o play.log do jogo nao muda, as linhas novas continuam chegando
  const clear = () => {
    setAsking(false);
    const m = lastLine(text);
    if (m) { clearMark = m; setMark(m); }
    setText("");
    toast(t.log.cleared, "ok");
  };
  // exporta o play.log inteiro, como o LARP gravou, com o nome padrão play.log
  const exportLog = async () => {
    if (saving) return;
    setSaving(true);
    try {
      const picked = await run(async () => api.pickSave(t.log.exportTitle, await defaultExportPath("play", "log"), "log"));
      if (!picked) return;
      const path = withExt(picked, "log");
      rememberPdfDir(path);
      const r = await run(() => api.exportLog(path));
      if (r) toast(r.bytes > 0 ? `${t.log.exported} (${f.bytes(r.bytes)})` : t.log.exported, "ok",
        r.bytes > 0 && IS_TAURI ? { label: t.perf.exportOpen, run: () => void run(() => api.openFile(r.path)) } : undefined);
    } finally { setSaving(false); }
  };

  return (
    <div className="stack">
      <PageHead title={t.log.title} sub={t.log.sub} />
      <Pane label="play.log" hint={game.running ? <span className="running-tag"><span className="live-dot" aria-hidden /> 4 s</span> : undefined} actions={(
        <>
          <span className="lbl-k" id="log-n">{t.log.lines}</span>
          <Seg<N> variant="pills" label={t.log.lines} labelledBy="log-n" value={n} onChange={setN}
            options={[{ value: 200, label: "200" }, { value: 500, label: "500" }, { value: 1000, label: "1000" }]} />
          <button type="button" className="btn sub sm" disabled={loading} onClick={() => void load()}>
            <RefreshCw size={13} aria-hidden className={loading ? "spinning" : ""} />{t.common.refresh}
          </button>
          <button type="button" className="btn sub sm" disabled={!text} onClick={copy} title={t.log.copyHint}>
            <Copy size={13} aria-hidden />{t.log.copy}
          </button>
          <button type="button" className="btn sub sm" disabled={saving} onClick={() => void exportLog()} title={t.log.exportHint}>
            <Download size={13} aria-hidden />{t.log.export}
          </button>
          <button type="button" className="btn danger sm" disabled={!text} onClick={() => setAsking(true)} title={t.log.clearHint}>
            <Trash2 size={13} aria-hidden />{t.log.clear}
          </button>
        </>
      )}>
        <LogBox text={text} empty={mark ? t.log.clearedEmpty : t.log.empty} label={t.log.title} className="fill" />
      </Pane>
      {asking && (
        <Modal title={t.log.clearTitle} tone="danger" confirmLabel={t.log.clearOk} enterConfirms
          onClose={() => setAsking(false)} onConfirm={clear}>
          <p className="sub">{t.log.clearBody}</p>
        </Modal>
      )}
    </div>
  );
}
