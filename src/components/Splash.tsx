import { useBanner } from "../lib/banners";
import logo512 from "../assets/logo512.png";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";

export function Splash() {
  const { t } = useI18n();
  const { splash, hideSplash } = useStore();
  const banner = useBanner();
  if (!splash) return null;
  return (
    <div
      className="splash-bg" role="dialog" aria-modal="true" aria-label={t.splash.opening}
      style={{ backgroundImage: `linear-gradient(rgba(8,7,11,.55), rgba(8,7,11,.82)), url(${banner.src})`, backgroundPosition: banner.position }}
    >
      <img src={logo512} alt="" className="splash-logo" />
      <div className="splash-wordmark">{t.app.name}</div>
      <div className="splash-sub">{t.app.tagline}</div>
      <div className="splash-progress"><div className="pbar"><div className="pbar-fill" /></div></div>
      <div className="splash-hint">{t.splash.opening}</div>
      <div className="splash-hint2">{splash.kind === "test" ? t.splash.test : t.splash.hint}</div>
      <button type="button" className="btn sub" style={{ marginTop: 16 }} onClick={hideSplash}>{t.splash.hide}</button>
    </div>
  );
}
