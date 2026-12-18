import { useCallback, useEffect, useState } from "react";
import { CircleCheck, CircleAlert, ExternalLink, Folder, FolderOpen, RotateCcw } from "lucide-react";
import { api, quietApi, type GameDirStatus, type PathWhich, type Prefs } from "../api";
import { FRow, Label, PageHead, Pane, Row } from "../components/Panel";
import { Switch } from "../components/Switch";
import { SavesPane } from "../components/SavesPane";
import { CommunityBox } from "../components/Coffee";
import { tpl, useI18n } from "../i18n";
import { BANNERS, chosenId, setBanner, useBanner } from "../lib/banners";
import { MyWallpapers } from "../components/MyWallpapers";
import { useLarpPick } from "../lib/useLarpPick";
import { gameProblemText } from "../lib/gameProblem";
import { useStore } from "../state/store";

// creditos: cada projeto de origem com link, uma linha e a licenca (conferidas no repositorio de cada um)
const CREDITS: { name: string; key: string; license: string; url?: string }[] = [
  { name: "LarpCity", key: "larpcity", license: "GPL-3.0", url: "https://github.com/larpcity/larp" },
  { name: "VODKA", key: "vodka", license: "GPL-3.0", url: "https://github.com/skuza-oss/vodka" },
  { name: "Clancy", key: "clancy", license: "GPL-3.0", url: "https://github.com/ka1qux/clancy-larp" },
  { name: "larp-amd", key: "larpAmd", license: "GPL-3.0", url: "https://github.com/iceboerg00/larp-amd" },
  { name: "Intel XeSS", key: "xess", license: "Intel", url: "https://github.com/intel/xess" },
  { name: "NVIDIA DLSS", key: "dlss", license: "NVIDIA", url: "https://github.com/NVIDIA/DLSS" },
  { name: "NVIDIA Streamline", key: "streamline", license: "NVIDIA", url: "https://github.com/NVIDIA-RTX/Streamline" },
  { name: "AMD FidelityFX", key: "fsr", license: "MIT", url: "https://github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK" },
  { name: "MFG Unlocker", key: "mfg", license: "MIT", url: "https://github.com/dashdogy/MFG-Unlocker" },
  { name: "SDL", key: "sdl", license: "Zlib", url: "https://github.com/libsdl-org/SDL" },
  { name: "DirectX Agility SDK", key: "agility", license: "Microsoft", url: "https://www.nuget.org/packages/Microsoft.Direct3D.D3D12" },
  { name: "Kerosene", key: "kerosene", license: "MIT", url: "https://github.com/ACDevkit/Kerosene" },
  { name: "ViceHook", key: "vicehook", license: "MIT", url: "https://github.com/ACDevkit/vicehook" },
  // Lafy Music: credito sem link (o endereco do repositorio leva o nome de uma conta pessoal, que nao
  // fica no programa); o launcher le os releases pelo id numerico do repositorio (lafy.rs)
  { name: "Lafy Music", key: "lafy", license: "author" },
];

/** Uma pasta do Sobre: nome, para que serve, o caminho, o estado real e as acoes Abrir pasta e Trocar. */
function DirRow({ title, desc, tip, path, loading, ok, state, openLabel, changeLabel, canOpen, onOpen, canChange, onChange }: {
  title: string; desc: string; tip?: string; path: string | null; loading: boolean; ok: boolean; state: string;
  openLabel: string; changeLabel: string; canOpen: boolean; onOpen: () => void; canChange: boolean; onChange: () => void;
}) {
  const bad = !loading && !ok;
  return (
    <div className="dir-row">
      <div className="dir-row-h">
        <b>{title}</b>
        <span className="dir-row-d">{desc}{tip && <> {tip}</>}</span>
      </div>
      {path && <code className="dir-row-p" title={path}>{path}</code>}
      <div className="dir-row-f">
        <span className={`dir-row-s${loading ? "" : ok ? " ok" : " bad"}`} role="status">
          {!loading && (ok ? <CircleCheck size={14} aria-hidden /> : bad ? <CircleAlert size={14} aria-hidden /> : null)}
          <span>{state}</span>
        </span>
        <div className="larp-st-act">
          <button type="button" className="btn sub sm" disabled={!canOpen} onClick={onOpen}><FolderOpen size={13} aria-hidden />{openLabel}</button>
          <button type="button" className="btn sub sm" disabled={!canChange} onClick={onChange}>{changeLabel}</button>
        </div>
      </div>
    </div>
  );
}

export function About() {
  const { t, f } = useI18n();
  const { info, prefs, kit, run, savePrefs, toast, openOnboarding, dismissNotice } = useStore();
  const { pick, picking } = useLarpPick();
  const banner = useBanner();
  const sel = chosenId();
  const bannerName = (b: { id: string; label: string; custom?: boolean }) => (b.custom ? t.about.wall.mine : b.id === "classico" ? t.about.bannerClassic : b.label);
  const [gameSt, setGameSt] = useState<GameDirStatus | null>(null);
  const [pickingGame, setPickingGame] = useState(false);
  const loadGame = useCallback(async () => { setGameSt((await run(api.gameDirStatus)) ?? null); }, [run]);
  useEffect(() => { void loadGame(); }, [loadGame, info?.larp_dir]);
  const gameOk = !!gameSt?.saved_check?.valid;
  // relatorios de crash: so com o webhook na build (sem ele a linha nem aparece)
  const [reports, setReports] = useState(false);
  useEffect(() => { quietApi.reportInfo().then((r) => setReports(r.available), () => setReports(false)); }, []);

  const pickGame = async () => {
    setPickingGame(true);
    const dir = await run(() => api.pickFolder(t.onboard.gamePickTitle));
    if (dir) {
      const c = await run(() => api.checkGameDir(dir));
      if (c?.valid) {
        const r = await run(() => api.setGameDir(c.dir));
        if (r) { setGameSt(r.status); dismissNotice(); toast(t.about.gameDirSaved, "ok"); }
      } else if (c) toast(gameProblemText(c.problem ?? "other", c.missing, t), "warn");
    }
    setPickingGame(false);
  };

  const folders: { which: PathWhich; label: string }[] = [
    { which: "kit", label: t.about.fKit }, { which: "logs", label: t.about.fLogs },
    { which: "sessions", label: t.about.fSessions }, { which: "docs", label: t.about.fDocs },
  ];
  const toggles: { key: keyof Pick<Prefs, "close_on_play" | "live_monitor" | "check_updates">; title: string; desc: string }[] = [
    { key: "close_on_play", title: t.about.pClose, desc: t.about.pCloseD },
    { key: "live_monitor", title: t.about.pLive, desc: t.about.pLiveD },
    { key: "check_updates", title: t.about.pCheck, desc: t.about.pCheckD },
  ];

  return (
    <div className="stack">
      <PageHead title={t.about.title} sub={t.about.sub} />
      <div className="panes about-grid">
        {/* ---------- visual: previa grande do banner, miniaturas iguais embaixo, configuracao inicial no rodape ---------- */}
        <div className="col">
          <Pane className="look-pane" label={t.about.look} hint={bannerName(banner)}>
            <div className="banner-hero" style={{ backgroundImage: `url("${banner.src}")`, backgroundPosition: banner.position }} aria-hidden>
              <span className="banner-hero-l">{bannerName(banner)}</span>
            </div>
            <div className="banner-pick" role="radiogroup" aria-label={t.about.banner}>
              {BANNERS.map((b) => (
                <button
                  key={b.id} type="button" role="radio" aria-checked={sel === b.id} title={bannerName(b)}
                  className={`banner-opt${sel === b.id ? " on" : ""}`}
                  onClick={() => setBanner(b.id)}
                >
                  <span className="banner-thumb" style={{ backgroundImage: `url(${b.src})`, backgroundPosition: b.position }} aria-hidden />
                  <span className="banner-name">{bannerName(b)}</span>
                </button>
              ))}
            </div>
            <p className="help-p">{t.about.bannerD}</p>
            <MyWallpapers />
            <div className="pane-end">
              <Row title={t.onboard.aboutRow} desc={t.onboard.aboutRowD}>
                <button type="button" className="btn sub sm" onClick={() => openOnboarding()}>
                  <RotateCcw size={13} aria-hidden />{t.onboard.aboutRun}
                </button>
              </Row>
            </div>
          </Pane>
        </div>

        {/* ---------- pastas + preferencias ---------- */}
        <div className="col">
          <Pane label={t.about.folders} labelId="ab-files">
            {/* 1a linha: a copia do jogo do jogador (caminho, estado da checagem funda, abrir e trocar) */}
            <DirRow
              title={t.about.gameDir} desc={t.about.gameDirD} tip={t.about.gameDirTip}
              path={gameSt?.saved ?? null} loading={!gameSt} ok={gameOk}
              state={!gameSt ? "-" : !gameSt.saved ? t.about.notSet : gameOk ? t.about.gameDirOk
                : gameProblemText(gameSt.saved_check?.problem ?? "other", gameSt.saved_check?.missing ?? null, t)}
              openLabel={t.about.openLarp} changeLabel={t.about.change}
              canOpen={!!gameSt?.saved} onOpen={() => void run(() => api.openPath("game"))}
              canChange={!pickingGame && !!info?.larp_found} onChange={() => void pickGame()}
            />
            {/* 2a linha: a pasta do ShieldSix (build, kit e logs) */}
            <DirRow
              title={t.about.ssDir} desc={t.about.ssDirD}
              path={info?.larp_dir ?? null} loading={!info} ok={!!info?.larp_found}
              state={!info ? "-" : !info.larp_dir ? t.about.notSet : info.larp_found ? t.about.ssDirOk : t.about.larpNotFound}
              openLabel={t.about.openLarp} changeLabel={t.about.change}
              canOpen={!!info?.larp_dir} onOpen={() => void run(() => api.openPath("larp"))}
              canChange={!picking} onChange={() => void pick()}
            />
            <FRow label={t.about.openFolder}>
              <div className="pills">
                {folders.map((x) => (
                  <button key={x.which} type="button" className="pill" onClick={() => void run(() => api.openPath(x.which))}>
                    <Folder size={13} aria-hidden />{x.label}
                  </button>
                ))}
              </div>
            </FRow>
          </Pane>

          <Pane label={t.about.prefs} className="prefs-pane">
            {prefs && toggles.map((x) => (
              <Row key={x.key} title={x.title} desc={x.desc}>
                <Switch on={prefs[x.key]} label={x.title} onChange={(v) => void savePrefs({ [x.key]: v })} />
              </Row>
            ))}
            {prefs && (
              <Row title={t.about.pDxcache} desc={t.about.pDxcacheD}>
                <Switch on={prefs.dxcache_tidy !== false} label={t.about.pDxcache} onChange={(v) => void savePrefs({ dxcache_tidy: v })} />
              </Row>
            )}
            {prefs && (
              <Row title={t.about.pPrio} desc={t.about.pPrioD}>
                <Switch on={prefs.game_priority === true} label={t.about.pPrio} onChange={(v) => void savePrefs({ game_priority: v })} />
              </Row>
            )}
            {prefs && reports && (
              <Row title={t.about.pCrash} desc={t.about.pCrashD}>
                <Switch on={prefs.crash_reports !== false} label={t.about.pCrash} onChange={(v) => void savePrefs({ crash_reports: v })} />
              </Row>
            )}
            <CommunityBox />
          </Pane>

          <SavesPane />
        </div>

        {/* ---------- sistema: versoes e maquina lado a lado, links no rodape ---------- */}
        <Pane className="span">
          <div className="about-sys">
            <div>
              <Label>{t.about.versions}</Label>
              <FRow label={t.about.launcher}><span className="fval">{info?.version ?? "-"}</span></FRow>
              <FRow label={t.about.larp}><span className="fval">{`ShieldSix ${__APP_VERSION__}`}</span></FRow>
              <FRow label={t.about.kit}><span className="fval">{kit ? (kit.native_stage ? tpl(t.upd.nativeStage, { s: __APP_VERSION__ }) : t.common.ok) : "-"}</span></FRow>
            </div>
            <div>
              <Label>{t.about.machine}</Label>
              {info && (
                <>
                  <FRow label={t.about.gpu}><span className="fval">{info.gpu}</span></FRow>
                  <FRow label={t.about.cpu}><span className="fval">{info.cpu} <span className="muted">· {info.threads} {t.about.threads}</span></span></FRow>
                  <FRow label={t.about.memory}><span className="fval">{f.num(info.ram_gb)} {t.units.gb} RAM{info.vram_gb ? <span className="muted"> · {f.num(info.vram_gb)} {t.units.gb} VRAM</span> : null}</span></FRow>
                </>
              )}
            </div>
          </div>
          <div className="about-links">
            <Label>{t.about.credits}</Label>
            <p className="help-p">{t.about.creditsLead}</p>
            <div className="credits">
              {CREDITS.map((c) => (
                <div key={c.key} className="trow">
                  <div className="trow-t"><b>{c.name}</b><span>{t.about.cr[c.key]} · {c.license === "-" ? t.about.noLicense : c.license === "author" ? t.about.authorOk : c.license}</span></div>
                  {c.url && (
                    <div className="trow-c">
                      {/* o texto visivel do link nunca mostra o endereco: o repositorio da radio tem o nome do jogo */}
                      <button type="button" className="btn sub sm" aria-label={c.key === "lafy" ? t.about.lafyLink : c.name} onClick={() => void run(() => api.openUrl(c.url!))}>
                        <ExternalLink size={13} aria-hidden />{c.key === "lafy" ? t.about.lafyLink : t.about.site}
                      </button>
                    </div>
                  )}
                </div>
              ))}
            </div>
            <p className="help-p">{t.about.legal}</p>
          </div>
        </Pane>
      </div>
    </div>
  );
}
