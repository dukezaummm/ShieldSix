import { useCallback, useEffect, useRef, useState, type ChangeEvent } from "react";
import { Bug, ImagePlus, Lightbulb, MessageCircle, MessageSquare, X } from "lucide-react";
import { errorText, quietApi, type FeedbackKind } from "../api";
import { tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";
import { Modal } from "./Modal";
import { Seg } from "./Seg";
import "../styles/feedback.css";

const DRAFT_KEY = "shieldsix.feedbackDraft";
const LAST_KEY = "shieldsix.feedbackLast";
/** Um envio a cada 30 s (o backend confere de novo). */
const GAP_MS = 30_000;
const IMAGES_MAX = 3;
/** Lado maior de uma imagem depois de reduzida, e o tamanho que ainda vai sem reduzir. */
const SIDE_MAX = 1920;
const KEEP_BYTES = 1_500_000;
const BYTES_MAX = 3 * 1024 * 1024;

type Draft = { kind: FeedbackKind; message: string; contact: string };
type Img = { id: number; data: string };

function loadDraft(): Draft {
  try {
    const d = JSON.parse(localStorage.getItem(DRAFT_KEY) ?? "null") as Partial<Draft> | null;
    if (d && typeof d.message === "string") {
      return { kind: d.kind === "idea" || d.kind === "other" ? d.kind : "bug", message: d.message, contact: typeof d.contact === "string" ? d.contact : "" };
    }
  } catch { /* rascunho ilegivel: comeca do zero */ }
  return { kind: "bug", message: "", contact: "" };
}

function lastSent(): number {
  const n = Number(localStorage.getItem(LAST_KEY) ?? 0);
  return Number.isFinite(n) ? n : 0;
}

function readUrl(b: Blob): Promise<string> {
  return new Promise((ok, bad) => {
    const r = new FileReader();
    r.onload = () => ok(String(r.result));
    r.onerror = () => bad(r.error);
    r.readAsDataURL(b);
  });
}

/** PNG/JPG como data URL; as grandes sao reduzidas (lado maior 1920 px) e, se ainda pesadas, viram JPG. */
export async function prepImage(file: Blob): Promise<string> {
  if (file.type !== "image/png" && file.type !== "image/jpeg") throw new Error("bad");
  const bmp = await createImageBitmap(file);
  const scale = Math.min(1, SIDE_MAX / Math.max(bmp.width, bmp.height));
  if (scale === 1 && file.size <= KEEP_BYTES) { bmp.close(); return readUrl(file); }
  const c = document.createElement("canvas");
  c.width = Math.max(1, Math.round(bmp.width * scale));
  c.height = Math.max(1, Math.round(bmp.height * scale));
  c.getContext("2d")?.drawImage(bmp, 0, 0, c.width, c.height);
  bmp.close();
  const out = (type: string, q?: number) => new Promise<Blob | null>((ok) => c.toBlob(ok, type, q));
  let blob = file.type === "image/png" ? await out("image/png") : null;
  if (!blob || blob.size > KEEP_BYTES) blob = await out("image/jpeg", 0.85);
  if (blob && blob.size > BYTES_MAX) blob = await out("image/jpeg", 0.7);
  if (!blob || blob.size > BYTES_MAX) throw new Error("big");
  return readUrl(blob);
}

/** Modal do feedback: tipo, mensagem obrigatoria, ate 3 imagens (Anexar ou Ctrl+V), logs, contato. */
export function FeedbackModal({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const x = t.fb;
  const { toast } = useStore();
  const [d, setD] = useState<Draft>(loadDraft);
  const [logs, setLogs] = useState(d.kind === "bug");
  const [imgs, setImgs] = useState<Img[]>([]);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<{ text: string; bad: boolean } | null>(null);
  const [now, setNow] = useState(Date.now());
  const seq = useRef(0);
  const file = useRef<HTMLInputElement>(null);
  // quantas imagens ja estao (ou entrando): o limite vale no meio de uma colagem de varias
  const count = useRef(0);
  useEffect(() => { count.current = imgs.length; }, [imgs]);

  // o rascunho fica guardado a cada letra: sem internet, fechar ou cair nao perde o texto
  useEffect(() => { try { localStorage.setItem(DRAFT_KEY, JSON.stringify(d)); } catch { /* sem localStorage */ } }, [d]);
  const wait = Math.max(0, Math.ceil((lastSent() + GAP_MS - now) / 1000));
  useEffect(() => {
    if (wait <= 0) return;
    const id = window.setInterval(() => setNow(Date.now()), 1000);
    return () => window.clearInterval(id);
  }, [wait]);

  const setKind = (k: FeedbackKind) => { setD((o) => ({ ...o, kind: k })); setLogs(k === "bug"); };

  const add = useCallback(async (files: Blob[]) => {
    setNote(null);
    for (const f of files) {
      if (f.type !== "image/png" && f.type !== "image/jpeg") { setNote({ text: x.imageBad, bad: true }); continue; }
      if (count.current >= IMAGES_MAX) { setNote({ text: x.imageMax, bad: true }); break; }
      count.current += 1;
      try {
        const data = await prepImage(f);
        setImgs((cur) => (cur.length >= IMAGES_MAX ? cur : [...cur, { id: ++seq.current, data }]));
      } catch {
        count.current -= 1;
        setNote({ text: x.imageFail, bad: true });
      }
    }
  }, [x]);

  // Ctrl+V com o modal aberto: imagens da area de transferencia entram como anexo
  useEffect(() => {
    const paste = (e: ClipboardEvent) => {
      const items = Array.from(e.clipboardData?.items ?? []).filter((i) => i.kind === "file" && i.type.startsWith("image/"));
      if (!items.length) return;
      e.preventDefault();
      void add(items.map((i) => i.getAsFile()).filter((f): f is File => !!f));
    };
    document.addEventListener("paste", paste);
    return () => document.removeEventListener("paste", paste);
  }, [add]);

  const pick = (e: ChangeEvent<HTMLInputElement>) => {
    const list = Array.from(e.target.files ?? []);
    e.target.value = "";
    void add(list);
  };

  const ready = d.message.trim().length >= 3;
  const send = async () => {
    if (!ready) { setNote({ text: x.required, bad: true }); return; }
    if (wait > 0) return;
    setBusy(true);
    setNote(null);
    try {
      const r = await quietApi.feedbackSend({
        kind: d.kind, message: d.message.trim(), contact: d.contact.trim() || null, include_logs: logs, images: imgs.map((i) => ({ data: i.data })),
      });
      try { localStorage.setItem(LAST_KEY, String(Date.now())); localStorage.removeItem(DRAFT_KEY); } catch { /* sem localStorage */ }
      toast(r.files ? x.sent : x.textOnly, "ok");
      onClose();
    } catch (e) {
      const code = errorText(e);
      const rate = /^feedback:rate:(\d+)/.exec(code);
      if (rate) {
        try { localStorage.setItem(LAST_KEY, String(Date.now() - GAP_MS + Number(rate[1]) * 1000)); } catch { /* sem localStorage */ }
        setNow(Date.now());
        setNote({ text: tpl(x.rate, { s: rate[1] }), bad: true });
      } else if (code === "feedback:offline") setNote({ text: x.offline, bad: true });
      else if (code === "feedback:refused") setNote({ text: x.refused, bad: true });
      else if (code === "feedback:empty") setNote({ text: x.required, bad: true });
      else if (code === "feedback:image") setNote({ text: x.imageBad, bad: true });
      else setNote({ text: x.failed, bad: true });
    } finally {
      setBusy(false);
    }
  };

  const ph = d.kind === "bug" ? x.phBug : d.kind === "idea" ? x.phIdea : x.phOther;
  return (
    <Modal
      title={x.title} onClose={onClose} onConfirm={() => void send()} confirmLabel={wait > 0 ? tpl(x.rate, { s: wait }) : x.send}
      busy={!ready || wait > 0} loading={busy} loadingLabel={x.sending}
    >
      <div className="fb">
        <Seg
          variant="pills" label={x.kind} value={d.kind} onChange={setKind}
          options={[
            { value: "bug", label: <><Bug size={14} aria-hidden />{x.bug}</> },
            { value: "idea", label: <><Lightbulb size={14} aria-hidden />{x.idea}</> },
            { value: "other", label: <><MessageSquare size={14} aria-hidden />{x.other}</> },
          ]}
        />
        <label className="fb-field">
          <span>{x.message}</span>
          <textarea
            value={d.message} placeholder={ph} maxLength={3500} rows={5} required aria-required
            onChange={(e) => setD((o) => ({ ...o, message: e.target.value }))}
          />
        </label>
        <div className="fb-field">
          <span>{x.images} <span className="fb-hint">{x.imagesD}</span></span>
          <div className="fb-imgs">
            {imgs.map((i) => (
              <div key={i.id} className="fb-thumb">
                <img src={i.data} alt="" />
                <button type="button" className="fb-thumb-x" aria-label={x.remove} title={x.remove} onClick={() => setImgs((c) => c.filter((o) => o.id !== i.id))}>
                  <X size={12} aria-hidden />
                </button>
              </div>
            ))}
            {imgs.length < IMAGES_MAX && (
              <button type="button" className="btn sub sm fb-attach" onClick={() => file.current?.click()}>
                <ImagePlus size={13} aria-hidden />{x.attach}
              </button>
            )}
            <input ref={file} type="file" accept="image/png,image/jpeg" multiple hidden onChange={pick} tabIndex={-1} />
          </div>
        </div>
        <label className="fb-check">
          <input type="checkbox" checked={logs} onChange={(e) => setLogs(e.target.checked)} />
          <span><b>{x.logs}</b><span className="fb-hint">{x.logsD}</span></span>
        </label>
        <label className="fb-field">
          <span>{x.contact}</span>
          <input type="text" value={d.contact} placeholder={x.contactPh} maxLength={120} onChange={(e) => setD((o) => ({ ...o, contact: e.target.value }))} />
        </label>
        {note && <p className={`fb-note${note.bad ? " bad" : ""}`} role="status">{note.text}</p>}
      </div>
    </Modal>
  );
}

/** Botao do TopBar ao lado do idioma; so existe quando a build tem o webhook. */
export function FeedbackButton() {
  const { t } = useI18n();
  const [avail, setAvail] = useState(false);
  const [open, setOpen] = useState(false);
  useEffect(() => { quietApi.reportInfo().then((r) => setAvail(r.available), () => setAvail(false)); }, []);
  if (!avail) return null;
  return (
    <>
      <button type="button" className="lm-btn fb-btn" aria-label={t.fb.button} title={t.fb.button} onClick={() => setOpen(true)}>
        <MessageCircle size={18} aria-hidden />
      </button>
      {open && <FeedbackModal onClose={() => setOpen(false)} />}
    </>
  );
}
