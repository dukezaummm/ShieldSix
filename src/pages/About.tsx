import { useCallback, useEffect, useState } from "react";
import { ExternalLink, Folder, RotateCcw } from "lucide-react";
import { api, type GameDirStatus, type PathWhich, type Prefs } from "../api";
import { FRow, Label, PageHead, Pane, Row } from "../components/Panel";
import { Switch } from "../components/Switch";
import { SavesPane } from "../components/SavesPane";
import { tpl, useI18n } from "../i18n";
import { BANNERS, setBanner, useBanner } from "../lib/banners";
import { useLarpPick } from "../lib/useLarpPick";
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
  { name: "Lafy Music", key: "lafy", license: "author", url: "https://github.com/kunaiss/GTA-6-Custom-Radio-Station" },
];

export function About() {
  const { t, f } = useI18n();
  const { info, prefs, kit, run, savePrefs, toast, openOnboarding } = useStore();
  const { pick, picking } = useLarpPick();
  const banner = useBanner();
  const bannerName = (b: { id: string; label: string }) => (b.id === "classico" ? t.about.bannerClassic : b.label);
  const [gameSt, setGameSt] = useState<GameDirStatus | null>(null);
  const [pickingGame, setPickingGame] = useState(false);
  const loadGame = useCallback(async () => { setGameSt((await run(api.gameDirStatus)) ?? null); }, [run]);
  useEffect(() => { void loadGame(); }, [loadGame, info?.larp_dir]);
  const gameOk = !!gameSt?.saved_check?.valid;

  const pickGame = async () => {
    setPickingGame(true);
    const dir = await run(() => api.pickFolder(t.onboard.gamePickTitle));
    if (dir) {
      const c = await run(() => api.checkGameDir(dir));
      if (c?.valid) {
        const r = await run(() => api.setGameDir(c.dir));
        if (r) { setGameSt(r.status); toast(t.onboard.gameFound, "ok"); }
      } else if (c) toast(t.onboard.gameMissing, "warn");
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
            <div className="banner-hero" style={{ backgroundImage: `url(${banner.src})`, backgroundPosition: banner.position }} aria-hidden>
              <span className="banner-hero-l">{bannerName(banner)}</span>
            </div>
            <div className="banner-pick" role="radiogroup" aria-label={t.about.banner}>
              {BANNERS.map((b) => (
                <button
                  key={b.id} type="button" role="radio" aria-checked={banner.id === b.id} title={bannerName(b)}
                  className={`banner-opt${banner.id === b.id ? " on" : ""}`}
                  onClick={() => setBanner(b.id)}
                >
                  <span className="banner-thumb" style={{ backgroundImage: `url(${b.src})`, backgroundPosition: b.position }} aria-hidden />
                  <span className="banner-name">{bannerName(b)}</span>
                </button>
              ))}
            </div>
            <p className="help-p">{t.about.bannerD}</p>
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
            <FRow label={t.about.larpDir}>
              <div className="larp-st">
                <span className={`fstatus${info ? (info.larp_found ? " ok" : " bad") : ""}`}>
                  <i aria-hidden />
                  {!info ? "-" : !info.larp_dir ? t.about.notSet
                    : info.larp_found ? `${t.about.larp} ${t.about.larpFound}` : t.about.larpNotFound}
                </span>
                <div className="larp-st-act">
                  <button type="button" className="btn sub sm" disabled={!info?.larp_dir} onClick={() => void run(() => api.openPath("larp"))}>
                    <Folder size={13} aria-hidden />{t.about.openLarp}
                  </button>
                  <button type="button" className="btn sub sm" disabled={picking} onClick={() => void pick()}>{t.about.change}</button>
                </div>
              </div>
            </FRow>
            <FRow label={t.onboard.sGame}>
              <div className="larp-st">
                <span className={`fstatus${gameSt ? (gameOk ? " ok" : " bad") : ""}`}>
                  <i aria-hidden />{!gameSt ? "-" : gameOk ? t.onboard.gameFound : t.onboard.gameMissing}
                </span>
                <div className="larp-st-act">
                  <button type="button" className="btn sub sm" disabled={pickingGame || !info?.larp_found} onClick={() => void pickGame()}>{t.about.change}</button>
                </div>
              </div>
            </FRow>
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
