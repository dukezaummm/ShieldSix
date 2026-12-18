import { useEffect, type ComponentType } from "react";
import { useBanner } from "./lib/banners";
import { selftestPath } from "./lib/pdfExport";
import { Dock } from "./components/Dock";
import { LauncherPrompt } from "./components/LauncherPrompt";
import { WallpaperNotice } from "./components/MyWallpapers";
import { QuitAsk } from "./components/QuitAsk";
import { Onboarding } from "./components/Onboarding";
import { Splash } from "./components/Splash";
import { Toasts } from "./components/Toast";
import { TopBar } from "./components/TopBar";
import { I18nProvider } from "./i18n";
import { About } from "./pages/About";
import { Components } from "./pages/Components";
import { Home } from "./pages/Home";
import { Kit } from "./pages/Kit";
import { Log } from "./pages/Log";
import { Mods } from "./pages/Mods";
import { LarpOptions } from "./pages/OptionsLazy";
import { PcSetup } from "./pages/PcSetup";
import { Perf } from "./pages/Perf";
import { Tech } from "./pages/Tech";
import { Tests } from "./pages/Tests";
import { Updates } from "./pages/Updates";
import { LauncherProvider } from "./state/launcher";
import { StoreProvider, useStore, type Tab } from "./state/store";
import "./App.css";
import "./styles/pages.css";
import "./styles/charts.css";

const PAGES: Record<Tab, ComponentType> = {
  home: Home, tech: Tech, perf: Perf, tests: Tests, kit: Kit, mods: Mods, updates: Updates, log: Log, about: About, pcsetup: PcSetup, comp: Components, opts: LarpOptions,
};

function Shell() {
  const { tab, setTab, lang, game, onboardingOpen } = useStore();
  // gancho de teste do PDF (SHIELDSIX_PDF_SELFTEST): abre o Desempenho, que exporta sozinho
  useEffect(() => { void selftestPath().then((p) => { if (p) setTab("perf"); }); }, [setTab]);
  const Page = PAGES[tab];
  const banner = useBanner();
  return (
    <I18nProvider lang={lang}>
      <div className={`app${game.running ? " game-on" : ""}${tab === "home" ? " on-home" : ""}`}>
        <div className="backdrop" style={{ backgroundImage: `url("${banner.src}")`, backgroundPosition: banner.position }} />
        {onboardingOpen ? <Onboarding /> : (
          <>
            <TopBar />
            {/* o Inicio e uma tela fixa (sem rolagem); as outras paginas rolam */}
            <main className={`content${tab === "home" ? " content-fixed" : ""}`} id="main">
              <Page key={tab} />
            </main>
            <Dock />
            <LauncherPrompt />
          </>
        )}
        <QuitAsk />
        <Toasts />
        <WallpaperNotice />
        <Splash />
      </div>
    </I18nProvider>
  );
}

export default function App() {
  return (
    <StoreProvider>
      <LauncherProvider>
        <Shell />
      </LauncherProvider>
    </StoreProvider>
  );
}
