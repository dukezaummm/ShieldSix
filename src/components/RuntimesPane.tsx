import { useCallback, useEffect, useState } from "react";
import { Download, RefreshCw } from "lucide-react";
import { api, type Lang, type RuntimeId, type RuntimeItem, type RuntimeState, type RuntimesStatus } from "../api";
import { Badge, type BadgeKind } from "./Badge";
import { Modal } from "./Modal";
import { Pane } from "./Panel";
import { Skeleton, Spinner } from "./Skeleton";
import { Tooltip } from "./Tooltip";
import { tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";

// Runtimes (dentro do PC Setup): so os runtimes do Windows que o LARP 1.3.0, o kit e o launcher
// precisam de verdade (cada entrada diz quem carrega e por que). Detectar so le registro e
// versao de arquivo. Instalar so no clique, com confirmacao que diz a origem (URL oficial da
// Microsoft), a conferencia da assinatura e que o Windows pede administrador.

type RowTxt = { title: string; help: string };
type Txt = {
  label: string; hint: string; allOk: string; installAll: string; install: string; update: string; check: string; checking: string;
  installing: string; required: string; optional: string; by: Record<RuntimeItem["needed_by"], string>;
  status: Record<RuntimeState, string>; row: Record<RuntimeId, RowTxt>;
  lineOk: string; lineMin: string; lineAnyMin: string; lineBundled: string; lineBundledOld: string; lineOld: string; lineMissing: Record<RuntimeId, string>;
  askOne: string; askAll: string; askSource: string; askCheck: string; askRun: string; askTemp: string; askBundled: string; askConfirm: string;
  gameOpen: string; kitBusy: string; results: Record<string, string>; lineHome: string;
};

const PT: Txt = {
  label: "Runtimes",
  hint: "Só o que o jogo (1.3.0), o kit e o launcher usam de verdade. Os arquivos do pacote (DLSS, FSR, XeSS, D3D12) ficam em Componentes.",
  allOk: "Tudo instalado. Nada a fazer aqui.",
  installAll: "Instalar todos os que faltam", install: "Instalar", update: "Atualizar", check: "Verificar", checking: "Verificando",
  installing: "Baixando e instalando", required: "obrigatório", optional: "opcional",
  by: { larp: "jogo e kit", launcher: "launcher" },
  status: { ok: "instalado", bundled: "no pacote", old: "antigo", missing: "falta" },
  row: {
    vcredist: {
      title: "Microsoft Visual C++ 2015-2022 (x64)",
      help: "Bibliotecas da Microsoft (MSVCP140, VCRUNTIME140 e VCRUNTIME140_1) que o executável do jogo e os arquivos do pacote e do kit (FSR, Streamline, XeSS, XeLL, OptiScaler) carregam. Sem elas o jogo não abre. O pacote FULL traz cópias na pasta do jogo, que o Windows usa primeiro; instalado no Windows, o PC fica coberto mesmo se essas cópias sumirem. Mínimo {min}: o executável do jogo foi compilado com essa versão.",
    },
    webview2: {
      title: "Microsoft Edge WebView2 Runtime",
      help: "O motor que desenha a janela deste launcher. Já vem no Windows 11 e se atualiza sozinho. O jogo não usa.",
    },
  },
  lineOk: "Instalado: {installed}.", lineMin: " Mínimo {min}.", lineAnyMin: " Se atualiza sozinho.",
  lineBundled: "Não instalado no Windows. O jogo usa as cópias da pasta do jogo ({bundled}), então o jogo abre. Instalar no Windows é opcional.",
  lineBundledOld: "No Windows: {installed}, mais antigo que {min}. O jogo usa as cópias da pasta do jogo ({bundled}), então o jogo abre. Atualizar é opcional.",
  lineOld: "Instalado: {installed}, mais antigo que o mínimo {min}.",
  lineMissing: { vcredist: "Não instalado e sem cópias na pasta do jogo: o jogo não abre.", webview2: "Não instalado." },
  askOne: "Instalar {name}", askAll: "Instalar os runtimes que faltam",
  askSource: "O launcher baixa o instalador oficial da Microsoft, só deste endereço:",
  askCheck: "Antes de rodar, confere o tamanho do arquivo e a assinatura digital: precisa ser válida e de \"{pub}\". Se não for, nada roda.",
  askRun: "Roda em modo silencioso ({args}). O Windows vai pedir permissão de administrador.",
  askTemp: "O arquivo fica na pasta de dados do launcher (runtimes) só durante a instalação e é apagado depois. Nada é gravado na pasta do jogo.",
  askBundled: "O jogo já abre com as cópias da pasta do jogo; isto instala no Windows também.",
  askConfirm: "Baixar e instalar",
  gameOpen: "Feche o jogo antes de instalar.", kitBusy: "Uma ação do kit está rodando. Espere ela terminar.",
  results: {
    done: "Instalado.", reboot: "Instalado. Reinicie o Windows para terminar.", already: "Já estava instalado (mesma versão ou mais nova).",
    cancelled: "Cancelado: o Windows não deu permissão de administrador.",
    in_progress: "Outra instalação do Windows está rodando. Espere ela terminar e tente de novo.",
    unsupported_os: "Este Windows não atende o que o instalador pede.", failed: "Não deu certo",
    download_failed: "Não deu para baixar. Se a internet funciona no navegador, troque o DNS do Windows (1.1.1.1 ou 8.8.8.8) ou tente outra rede", bad_size: "O arquivo baixado tem um tamanho estranho; nada foi rodado.",
    bad_signature: "A assinatura do arquivo não é válida ou não é da Microsoft; nada foi rodado.",
    bad_hash: "O arquivo baixado não é o esperado (SHA-256 diferente); nada foi trocado.",
    game_running: "Feche o jogo antes.", busy: "Outra ação está rodando. Espere ela terminar.", unknown: "Runtime desconhecido.",
  },
  lineHome: "Falta um runtime obrigatório: {names}",
};

const EN: Txt = {
  label: "Runtimes",
  hint: "Only what the game (1.3.0), the kit and the launcher really use. The package files (DLSS, FSR, XeSS, D3D12) are in Components.",
  allOk: "Everything installed. Nothing to do here.",
  installAll: "Install all missing", install: "Install", update: "Update", check: "Check", checking: "Checking",
  installing: "Downloading and installing", required: "required", optional: "optional",
  by: { larp: "game and kit", launcher: "launcher" },
  status: { ok: "installed", bundled: "in package", old: "old", missing: "missing" },
  row: {
    vcredist: {
      title: "Microsoft Visual C++ 2015-2022 (x64)",
      help: "Microsoft libraries (MSVCP140, VCRUNTIME140 and VCRUNTIME140_1) that the game executable and the package and kit files (FSR, Streamline, XeSS, XeLL, OptiScaler) load. Without them the game does not start. The FULL package ships copies in the game folder, which Windows uses first; installed in Windows, the PC stays covered even if those copies go missing. Minimum {min}: the game executable was built with that version.",
    },
    webview2: {
      title: "Microsoft Edge WebView2 Runtime",
      help: "The engine that draws this launcher's window. It comes with Windows 11 and updates itself. The game does not use it.",
    },
  },
  lineOk: "Installed: {installed}.", lineMin: " Minimum {min}.", lineAnyMin: " Updates itself.",
  lineBundled: "Not installed in Windows. The game uses the copies in the game folder ({bundled}), so the game starts. Installing in Windows is optional.",
  lineBundledOld: "In Windows: {installed}, older than {min}. The game uses the copies in the game folder ({bundled}), so the game starts. Updating is optional.",
  lineOld: "Installed: {installed}, older than the minimum {min}.",
  lineMissing: { vcredist: "Not installed and no copies in the game folder: the game does not start.", webview2: "Not installed." },
  askOne: "Install {name}", askAll: "Install the missing runtimes",
  askSource: "The launcher downloads Microsoft's official installer, only from this address:",
  askCheck: "Before running it, it checks the file size and the digital signature: it must be valid and from \"{pub}\". If not, nothing runs.",
  askRun: "It runs in quiet mode ({args}). Windows will ask for administrator permission.",
  askTemp: "The file stays in the launcher's data folder (runtimes) only during the install and is deleted afterwards. Nothing is written to the game folder.",
  askBundled: "The game already starts with the copies in the game folder; this installs it in Windows too.",
  askConfirm: "Download and install",
  gameOpen: "Close the game before installing.", kitBusy: "A kit action is running. Wait for it to finish.",
  results: {
    done: "Installed.", reboot: "Installed. Restart Windows to finish.", already: "Already installed (same version or newer).",
    cancelled: "Cancelled: Windows did not give administrator permission.",
    in_progress: "Another Windows install is running. Wait for it to finish and try again.",
    unsupported_os: "This Windows does not meet what the installer needs.", failed: "It did not work",
    download_failed: "Could not download. If the internet works in the browser, switch the Windows DNS (1.1.1.1 or 8.8.8.8) or try another network", bad_size: "The downloaded file has an odd size; nothing was run.",
    bad_signature: "The file's signature is not valid or not Microsoft's; nothing was run.",
    bad_hash: "The downloaded file is not the expected one (different SHA-256); nothing was replaced.",
    game_running: "Close the game first.", busy: "Another action is running. Wait for it to finish.", unknown: "Unknown runtime.",
  },
  lineHome: "A required runtime is missing: {names}",
};

export const RT_TXT: Record<Lang, Txt> = { pt: PT, en: EN };
const BADGE: Record<RuntimeState, BadgeKind> = { ok: "ok", bundled: "cyan", old: "warn", missing: "bad" };
const TONE: Record<RuntimeState, string> = { ok: "ok", bundled: "ok", old: "warn", missing: "error" };
const ARGS: Record<RuntimeId, string> = { vcredist: "/install /quiet /norestart", webview2: "/silent /install" };

/** Texto da linha de um runtime (versoes; nunca caminho). */
export function runtimeLine(i: RuntimeItem, lang: Lang): string {
  const tx = RT_TXT[lang];
  const v = { installed: i.installed ?? "?", min: i.min ?? "?", bundled: i.bundled ?? "?" };
  switch (i.status) {
    case "ok": return tpl(tx.lineOk, v) + (i.min ? tpl(tx.lineMin, v) : tx.lineAnyMin);
    case "bundled": return tpl(i.installed ? tx.lineBundledOld : tx.lineBundled, v);
    case "old": return tpl(tx.lineOld, v);
    default: return tx.lineMissing[i.id] ?? tx.status.missing;
  }
}

/** Leitura compartilhada (Inicio e PC Setup): uma por vez, guardada 60 s. */
let cached: { at: number; data: RuntimesStatus } | null = null;
let inflight: Promise<RuntimesStatus> | null = null;
async function loadRt(force: boolean): Promise<RuntimesStatus> {
  if (!force && cached && Date.now() - cached.at < 60_000) return cached.data;
  if (force && inflight) await inflight.catch(() => undefined);
  if (!inflight) {
    inflight = api.runtimesStatus().then((data) => { cached = { at: Date.now(), data }; return data; }).finally(() => { inflight = null; });
  }
  return inflight;
}
function keep(data: RuntimesStatus) { cached = { at: Date.now(), data }; }

/** Uma linha no Inicio, so quando falta um runtime OBRIGATORIO (nada nos outros casos). */
export function RuntimesLine() {
  const { lang } = useI18n();
  const { setTab } = useStore();
  const [data, setData] = useState<RuntimesStatus | null>(null);
  useEffect(() => {
    let live = true;
    loadRt(false).then((d) => { if (live) setData(d); }).catch(() => { /* erro ja foi para o toast */ });
    return () => { live = false; };
  }, []);
  if (!data?.missing_required) return null;
  const names = data.items.filter((i) => i.required && (i.status === "missing" || i.status === "old")).map((i) => RT_TXT[lang].row[i.id]?.title ?? i.id).join(", ");
  return (
    <button type="button" className="play-status play-in link warn" onClick={() => setTab("pcsetup")}>
      {tpl(RT_TXT[lang].lineHome, { names })}
    </button>
  );
}

export function RuntimesPane() {
  const { lang } = useI18n();
  const { game, kitBusy, toast, track } = useStore();
  const tx = RT_TXT[lang];
  const [data, setData] = useState<RuntimesStatus | null>(null);
  const [loading, setLoading] = useState(false);
  const [busy, setBusy] = useState(false);
  // o que o modal vai instalar: um id, ou "all" (todos os que faltam)
  const [ask, setAsk] = useState<RuntimeId | "all" | null>(null);

  const load = useCallback(async (force: boolean) => {
    setLoading(true);
    try { setData(await loadRt(force)); } catch { /* toast */ }
    setLoading(false);
  }, []);
  useEffect(() => { void load(false); }, [load]);

  const missing = (data?.items ?? []).filter((i) => i.status === "missing" || i.status === "old");
  const blocked = game.running || kitBusy || busy || !!data?.busy;
  const allOk = !!data && data.items.every((i) => i.status === "ok" || i.status === "bundled");

  const run = async (target: RuntimeId | "all") => {
    setBusy(true);
    const r = await track(() => api.runtimesInstall(target === "all" ? [] : [target]));
    setBusy(false);
    setAsk(null);
    if (!r) return;
    keep(r.status);
    setData(r.status);
    for (const o of r.results) {
      const name = tx.row[o.id as RuntimeId]?.title ?? o.id;
      const msg = tx.results[o.code] ?? tx.results.failed;
      toast(`${name}: ${msg}`, o.ok ? (o.reboot ? "warn" : "ok") : o.code === "cancelled" ? "warn" : "error");
    }
  };

  const askItems = ask === "all" ? missing : (data?.items ?? []).filter((i) => i.id === ask);
  return (
    <Pane label={tx.label} hint={tx.hint} actions={<>
      {missing.length > 1 && (
        <button type="button" className="btn sm" disabled={blocked} onClick={() => setAsk("all")}>
          <Download size={14} aria-hidden /> {tx.installAll}
        </button>
      )}
      <button type="button" className="btn sub sm" disabled={loading || busy} onClick={() => void load(true)}>
        {loading ? <Spinner /> : <RefreshCw size={14} aria-hidden />} {loading ? tx.checking : tx.check}
      </button>
    </>}>
      {!data ? (
        <div className="pcs-list">{[0, 1].map((i) => <Skeleton key={i} h={44} />)}</div>
      ) : (
        <>
          {allOk && <p className="rt-calm" role="status">{tx.allOk}</p>}
          <ul className="pcs-list rt-list" aria-busy={loading || busy}>
            {data.items.map((i) => {
              const rt = tx.row[i.id];
              return (
                <li key={i.id} className={`pcs-row pcs-${TONE[i.status]}`}>
                  <Badge kind={BADGE[i.status]}>{tx.status[i.status]}</Badge>
                  <div className="pcs-t">
                    <b>
                      {rt?.title ?? i.id}
                      {rt && <Tooltip text={tpl(rt.help, { min: i.min ?? "" })} />}
                      <span className="rt-tag">{i.required ? tx.required : tx.optional} · {tx.by[i.needed_by]}</span>
                    </b>
                    <span>{runtimeLine(i, lang)}</span>
                  </div>
                  <div className="pcs-act">
                    <div className="pcs-btns">
                      {i.can_install && (
                        <button type="button" className={`btn sm${i.status === "bundled" ? " sub" : ""}`} disabled={blocked} onClick={() => setAsk(i.id)}>
                          {busy && (ask === i.id || ask === "all") ? <Spinner /> : <Download size={13} aria-hidden />} {i.installed ? tx.update : tx.install}
                        </button>
                      )}
                    </div>
                  </div>
                </li>
              );
            })}
          </ul>
          {(game.running || kitBusy) && missing.length > 0 && <p className="sub small">{game.running ? tx.gameOpen : tx.kitBusy}</p>}
        </>
      )}
      {ask && askItems.length > 0 && (
        <Modal title={ask === "all" ? tx.askAll : tpl(tx.askOne, { name: tx.row[ask]?.title ?? ask })} tone="warn"
          onClose={() => { if (!busy) setAsk(null); }} onConfirm={() => void run(ask)} busy={busy}
          confirmLabel={busy ? tx.installing : tx.askConfirm}>
          <p className="sub">{tx.askSource}</p>
          <dl className="pcs-chg">
            {askItems.map((i) => (
              <div key={i.id} className="rt-src">
                <dt>{tx.row[i.id]?.title ?? i.id}</dt>
                <dd>{i.source_url}</dd>
              </div>
            ))}
          </dl>
          <p className="sub small">{tpl(tx.askCheck, { pub: askItems[0].publisher })}</p>
          <p className="sub small">{tpl(tx.askRun, { args: askItems.map((i) => ARGS[i.id]).join("; ") })}</p>
          <p className="sub small">{tx.askTemp}</p>
          {askItems.some((i) => i.status === "bundled") && <p className="sub small">{tx.askBundled}</p>}
          {game.running && <p className="warn small">{tx.gameOpen}</p>}
        </Modal>
      )}
    </Pane>
  );
}
