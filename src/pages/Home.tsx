import { useEffect, useMemo, useState } from "react";
import { Check, Cpu, TriangleAlert, Wrench } from "lucide-react";
import { api } from "../api";
import { hideWarn, isHidden, machineOf, warnCode, warnFix } from "../lib/kitWarn";
import { Modal } from "../components/Modal";
import { Row } from "../components/Panel";
import { Switch } from "../components/Switch";
import { resultToast } from "../lib/result";
import { RebuildBanner } from "../components/Rebuild";
import { tpl, useI18n } from "../i18n";
import { activeProfile, profileShortName } from "../lib/tech";
import { optiNotes } from "../lib/optiscaler";
import { humanizeKit } from "../lib/kitText";
import { useStore } from "../state/store";
import { PcSetupLine } from "./PcSetup";
import { RuntimesLine } from "../components/RuntimesPane";
import { MemoryLine } from "../components/MemoryLine";
import { XessHomeLine } from "../components/XessRow";
import { CaptureCard, CrashCard, NoticeCard } from "../components/CrashCard";
import { ShaderPrepCard } from "../components/ShaderPrepCard";
import { ShaderAsk, shaderAskOff } from "../components/ShaderAsk";
import type { AutoPrepStatus } from "../api/types";
import { CommunityBox } from "../components/Coffee";
import { kitFilesChanged } from "../lib/kitEvents";

/** Escudo do ShieldSix sem o quadrado escuro: contorno branco, metade esquerda cheia. */
function ShieldMark() {
  return (
    <svg className="play-mark" viewBox="0 0 64 64" aria-hidden>
      <defs><clipPath id="pm-left"><rect x="0" y="0" width="32" height="64" /></clipPath></defs>
      <path d="M32 6 L52 13 V30 C52 44 43.5 53.5 32 58 C20.5 53.5 12 44 12 30 V13 Z" fill="none" stroke="#fff" strokeWidth="4.5" strokeLinejoin="round" />
      <path d="M32 6 L52 13 V30 C52 44 43.5 53.5 32 58 C20.5 53.5 12 44 12 30 V13 Z" fill="#fff" clipPath="url(#pm-left)" />
    </svg>
  );
}

/** Minutos desde `iso`, atualizado a cada 30 s (sem animacao em loop). */
function useMinutesSince(iso: string | null): number | null {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    if (!iso) return;
    const id = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(id);
  }, [iso]);
  if (!iso) return null;
  const t = Date.parse(iso);
  return Number.isFinite(t) ? Math.max(0, Math.floor((now - t) / 60_000)) : null;
}

export function Home() {
  const { t, f } = useI18n();
  const { info, kit, profiles, game, play, setTab, rebuilding, kitBusy, splash, track, toast, refreshKit, refreshProfiles, refreshInfo, prefs, savePrefs } = useStore();
  const prof = activeProfile(profiles, kit);
  const running = game.running || !!info?.game_running;
  const opening = !running && !!splash;
  // so a falta do LARP impede jogar; sem o kit o jogo abre puro (aviso ambar, leva a tela Kit)
  const blocker = info && !info.larp_found ? t.home.larpMissing : null;
  const noKit = !!info && info.larp_found && !info.kit_found;
  const disabled = !!blocker || !info || rebuilding || kitBusy;
  const mins = useMinutesSince(running ? game.started_at : null);
  const [ask, setAsk] = useState(false);
  // a pergunta S/N veio do "Abrir uma vez sem mods" do cartao de erro: o Jogar dela vai sem mods
  const [askNoMods, setAskNoMods] = useState(false);
  const [updBusy, setUpdBusy] = useState(false);

  // ---------- JOGAR: com falha na verificacao do kit pergunta antes (como o JOGAR.bat, S/N) ----------
  // texto do kit em linguagem da tela (sem chave crua, sem caminho, sem .cmd/.bat)
  const kt = (s: string) => humanizeKit(s, t.tech.caps as Record<string, string>, t.kitText);
  const fails = (kit?.checks ?? []).filter((c) => c.level === "fail");
  // o kit pede ATUALIZAR.bat (registro de build nativa que nao bate com o larp.exe, pasta movida)
  const needUpd = (kit?.checks ?? []).filter((c) => c.level !== "ok" && /ATUALIZAR\.bat|run update\b/i.test(c.text));
  const goPlay = (noMods: boolean) => {
    setAskNoMods(noMods);
    if (fails.length > 0 || needUpd.length > 0) setAsk(true);
    else void play({ kind: "normal" }, noMods || undefined);
  };
  // shaders desta versao ainda nao preparados: pergunta antes (Preparar agora / Jogar assim mesmo);
  // preparados, ou "Nao perguntar de novo", segue direto
  const [prepAsk, setPrepAsk] = useState<{ st: AutoPrepStatus; noMods: boolean } | null>(null);
  const onPlay = async (noMods = false) => {
    if (!shaderAskOff()) {
      const st = await api.autoprepStatus().catch(() => null);
      if (st?.pending) { setPrepAsk({ st, noMods }); return; }
    }
    goPlay(noMods);
  };
  const runKitUpdate = async () => {
    setUpdBusy(true);
    // a mesma chamada que o launcher faz depois de uma atualizacao: duke.ps1 update
    const r = await track(() => api.kitAction("update"));
    setUpdBusy(false);
    setAsk(false);
    if (r) {
      kitFilesChanged();
      const m = resultToast(r, t, t.home.kitUpdateDone);
      toast(m.text, m.kind);
      await Promise.all([refreshKit(), refreshProfiles(), refreshInfo()]);
    }
  };

  // ---------- titulo = estado ----------
  const title = !info ? " "
    : running ? (mins !== null && mins > 0 ? tpl(t.home.tInGame, { m: mins }) : t.home.tInGameNow)
    : opening ? t.home.tOpening
    : rebuilding ? t.home.tRebuilding
    : !info.larp_found ? t.home.tLarpMissing
    : kitBusy ? t.home.tBusy
    : t.home.tReady;

  // ---------- resumo: so perfil · placa (A14: o resto fica em Tecnologias) ----------
  const gpu = info?.gpu ? info.gpu.replace(/^(NVIDIA|AMD|Intel\(R\))\s+(GeForce\s+|Radeon\s+)?/i, "") : null;
  const summary = [
    prof ? profileShortName(prof, t.tech.names as Record<string, string>) : kit?.profile ?? null,
    gpu,
  ].filter(Boolean).join(" · ");

  // ---------- OptiScaler: o do kit ativo (perfil 9) ou um de fora em bin (aviso), so o mais importante ----------
  const opti = optiNotes(kit, prof, t.tech.opti).find((n) => n.kind !== "inert") ?? null;

  // ---------- avisos do pré-voo do kit: os dispensados nesta máquina ficam de fora ----------
  const [hidden, setHidden] = useState(0);
  const machine = machineOf(info, kit);
  const warns = useMemo(() => (kit?.warnings ?? [])
    .filter((w) => !/fps de base/i.test(w))
    .map((w) => { const code = warnCode(w); return { w, code, fix: warnFix(code) }; })
    .filter((x) => !isHidden(x.code, machine)),
  // eslint-disable-next-line react-hooks/exhaustive-deps
  [kit?.warnings, machine, hidden]);

  // ---------- linha de estado (uma so) ----------
  let status: { text: string; tone?: "warn"; go?: () => void };
  if (running) status = { text: game.started_at ? tpl(t.home.openedAt, { t: f.datetime(game.started_at) }) : t.home.runningMsg };
  else if (opening) status = { text: splash?.kind === "test" ? t.splash.test : t.splash.hint };
  else if (blocker) status = { text: blocker, tone: "warn", go: () => setTab("about") };
  else if (rebuilding) status = { text: t.home.rebuildingBlocked, tone: "warn" };
  else if (kitBusy) status = { text: t.home.kitBusyBlocked, tone: "warn" };
  else if (noKit) status = { text: t.home.kitMissingPlay, tone: "warn", go: () => setTab("kit") };
  else if (kit && kit.fail > 0) status = { text: tpl(t.home.kitFailLine, { n: kit.fail, fail: t.common.fail }), tone: "warn", go: () => setTab("kit") };
  else status = { text: " " };

  return (
    <div className="play">
      <div className="play-top"><RebuildBanner /></div>

      <div className="play-mid">
        <div className="play-scrim" aria-hidden />
        <div className="play-in"><ShieldMark /></div>
        <h2 className="play-title play-in" aria-live="polite">{title}</h2>
        <p className="play-sub play-in">{summary || " "}</p>

        <div className="play-in play-btn">
          {running ? (
            <div className="btn-wide prog full" role="status"><span className="btn-wide-fill" aria-hidden /><span className="btn-wide-t"><span className="live-dot" aria-hidden />{t.home.inGame}</span></div>
          ) : opening ? (
            <div className="btn-wide prog indet" role="status"><span className="btn-wide-fill" aria-hidden /><span className="btn-wide-t">{t.home.opening}</span></div>
          ) : !info ? (
            // primeira leitura do backend ainda nao chegou: nem JOGAR nem EM JOGO, so o estado neutro
            <div className="btn-wide prog indet" role="status"><span className="btn-wide-fill" aria-hidden /><span className="btn-wide-t">{t.home.loading}</span></div>
          ) : (
            <button type="button" className="btn-wide" disabled={disabled} onClick={() => void onPlay()}>
              <span className="btn-wide-t">{t.home.play}</span>
            </button>
          )}
        </div>

        {status.go ? (
          <button type="button" className={`play-status play-in link${status.tone ? ` ${status.tone}` : ""}`} onClick={status.go}>{status.text}</button>
        ) : (
          <p className={`play-status play-in${status.tone ? ` ${status.tone}` : ""}`} role="status">{status.text}</p>
        )}
        {/* minimizar ao jogar: o mesmo ajuste do Sobre, a mao embaixo do Jogar */}
        {prefs && !running && (
          <div className="play-in play-min">
            <Row title={t.about.pClose} desc={t.about.pCloseD}>
              <Switch on={prefs.close_on_play} label={t.about.pClose} onChange={(v) => void savePrefs({ close_on_play: v })} />
            </Row>
            <CommunityBox onHome />
          </div>
        )}
        {opti && (
          <button type="button" className={`play-status play-in link${opti.tone === "warn" ? " warn" : ""}`} onClick={() => setTab("tech")}>{opti.text}</button>
        )}
        {/* avisos do kit sobre o perfil em uso (HAGS, driver): ambar, levam a Tecnologias */}
        {/* o aviso de "fps de base abaixo de 40" nao entra no Inicio: o dono pediu (rodar a 40 nativo e dificil); segue so em Tecnologias */}
        {/* cada aviso: "Entendi, não mostrar de novo" (por máquina e assunto; volta se a placa mudar) e, quando o launcher corrige, a aba da correção */}
        {!running && warns.map(({ w, code, fix }) => (
          <div key={w} className="play-warn play-in" role="status">
            <TriangleAlert size={13} aria-hidden className="play-warn-ic" />
            <span className="play-warn-t">{kt(w)}</span>
            <span className="play-warn-acts">
              {fix && (
                <button type="button" className="btn sub sm" onClick={() => setTab(fix)}>
                  {fix === "pcsetup" ? <Wrench size={12} aria-hidden /> : <Cpu size={12} aria-hidden />}{fix === "pcsetup" ? t.home.warnFixSetup : t.home.warnFixTech}
                </button>
              )}
              <button type="button" className="btn sub sm" disabled={!machine} onClick={() => { hideWarn(code, machine); setHidden((h) => h + 1); }}>
                <Check size={12} aria-hidden />{t.home.warnHide}
              </button>
            </span>
          </div>
        ))}
        {/* o jogo fechou com erro: cartao calmo (nada em saida limpa) */}
        <NoticeCard />
        <CrashCard blocked={running || opening || disabled} onNoMods={() => void onPlay(true)} />
        {/* programas de captura abertos no Jogar: so aviso, o jogo abre igual */}
        <CaptureCard />
        {/* versao nova do jogo: prepara os shaders em segundo plano (Jogar interrompe e ela recomeca depois) */}
        <ShaderPrepCard blocked={running || opening || disabled} />
        {prepAsk && (
          <ShaderAsk first={prepAsk.st} onClose={() => setPrepAsk(null)}
            onPlay={() => { const nm = prepAsk.noMods; setPrepAsk(null); goPlay(nm); }} />
        )}
        {/* PC Setup: "N para olhar" leva a pagina (nada quando esta tudo certo) */}
        {!running && <PcSetupLine />}
        {/* Runtimes: uma linha so quando falta um runtime obrigatorio (leva ao PC Setup) */}
        {!running && <RuntimesLine />}
        {/* memoria agora (RAM livre, paginacao, VRAM): aviso ambar, nunca impede o Jogar */}
        <MemoryLine />
        {/* Intel XeSS 2x: sugestao de uma linha quando a placa roda e nao esta em uso (o mesmo modal de Tecnologias) */}
        {!running && !opening && <XessHomeLine />}
      </div>

      {ask && (
        <Modal title={t.home.playAskTitle} tone="warn" confirmLabel={t.home.playAnyway} busy={updBusy || disabled}
          onClose={() => { if (!updBusy) setAsk(false); }}
          onConfirm={() => { setAsk(false); void play({ kind: "normal" }, askNoMods || undefined); }}>
          {fails.length > 0 && (
            <>
              <p>{tpl(t.home.playAskFail, { n: fails.length, fail: t.common.fail })}</p>
              <ul className="checks">{fails.map((c, i) => <li key={`f${i}`}>{kt(c.text)}</li>)}</ul>
            </>
          )}
          {needUpd.length > 0 && (
            <>
              <p>{t.home.playAskUpdate}</p>
              <ul className="checks">{needUpd.filter((c) => c.level !== "fail").map((c, i) => <li key={`u${i}`}>{kt(c.text)}</li>)}</ul>
              <button type="button" className="btn primary" disabled={updBusy || kitBusy} onClick={() => void runKitUpdate()}>
                {t.home.runKitUpdate}
              </button>
            </>
          )}
        </Modal>
      )}
    </div>
  );
}
