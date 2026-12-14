import { createContext, useCallback, useContext, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, on, quietApi, type LauncherProgress, type LauncherUpdate } from "../api";
import { DICTS } from "../i18n";
import { useStore } from "./store";

/** Atualizacao do proprio launcher (tauri-plugin-updater). Separada do LARP (store.update). */
type LauncherStore = {
  launcher: LauncherUpdate | null;
  /** Versao nova disponivel (null quando em dia, sem canal ou sem checar ainda). */
  available: string | null;
  checking: boolean;
  installing: boolean;
  progress: LauncherProgress | null;
  checkLauncher: () => Promise<void>;
  installLauncher: () => Promise<void>;
  /** O aviso (modal) de versao nova esta aberto. */
  prompt: boolean;
  /** "Depois": nao avisa de novo desta versao ate a proxima abertura do launcher. */
  dismissPrompt: () => void;
};

const Ctx = createContext<LauncherStore | null>(null);
const SIX_HOURS = 6 * 3600 * 1000;
const FIRST_CHECK_MS = 5000;

export function LauncherProvider({ children }: { children: ReactNode }) {
  const { prefs, run, toast, game, onboardingOpen, lang } = useStore();
  const [launcher, setLauncher] = useState<LauncherUpdate | null>(null);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<LauncherProgress | null>(null);
  // so na memoria: o aviso volta na proxima abertura
  const [dismissed, setDismissed] = useState<string | null>(null);
  const busy = useRef(false);

  const checkLauncher = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    setChecking(true);
    const u = await run(quietApi.launcherUpdateCheck);
    if (u) setLauncher(u);
    setChecking(false);
    busy.current = false;
  }, [run]);

  const gameRef = useRef(game.running);
  gameRef.current = game.running;
  const installLauncher = useCallback(async () => {
    if (installing) return;
    // copia portatil: so abre a pagina de download (nada fecha, nada instala)
    if (launcher?.portable) { await run(api.launcherUpdateInstall); return; }
    if (gameRef.current) {
      toast(DICTS[lang].lup.gameOpen, "warn");
      return;
    }
    setInstalling(true);
    setProgress(null);
    // em sucesso o launcher fecha (Windows) e o instalador abre a versao nova; aqui so volta em erro
    await run(api.launcherUpdateInstall);
    setInstalling(false);
    setProgress(null);
  }, [installing, run, toast, lang, launcher?.portable]);

  // funcao nova a cada assinatura: o mock guarda os ouvintes num Set e o cancelamento atrasado do
  // StrictMode tiraria o mesmo setProgress que a segunda assinatura acabou de pôr
  useEffect(() => on("launcher-update-progress", (p) => setProgress(p)), []);

  // primeira checagem ~5 s depois de abrir, e a cada 6 h, quando "Procurar atualizacoes" esta ligado
  const enabled = !!prefs?.check_updates;
  useEffect(() => {
    if (!enabled) return;
    const first = window.setTimeout(() => void checkLauncher(), FIRST_CHECK_MS);
    const iv = window.setInterval(() => void checkLauncher(), SIX_HOURS);
    return () => { window.clearTimeout(first); window.clearInterval(iv); };
  }, [enabled, checkLauncher]);

  const available = launcher?.configured ? launcher.available?.version ?? null : null;
  const prompt = !!available && dismissed !== available && !installing && !onboardingOpen;
  const dismissPrompt = useCallback(() => setDismissed(available), [available]);

  const value = useMemo<LauncherStore>(() => ({
    launcher, available, checking, installing, progress, checkLauncher, installLauncher, prompt, dismissPrompt,
  }), [launcher, available, checking, installing, progress, checkLauncher, installLauncher, prompt, dismissPrompt]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useLauncher(): LauncherStore {
  const s = useContext(Ctx);
  if (!s) throw new Error("useLauncher fora do LauncherProvider");
  return s;
}

/** A busca de versao nova falhou (sem rede, servidor fora, resposta estranha): a tela fica neutra e nunca diz "em dia". */
export function launcherCheckFailed(u: LauncherUpdate | null): boolean {
  return !!u && (!!u.error_code || !!u.error);
}

/** Percentual do download (null sem tamanho conhecido). */
export function launcherPct(p: LauncherProgress | null): number | null {
  if (!p || p.total <= 0) return null;
  return Math.min(100, Math.round((p.bytes / p.total) * 100));
}
