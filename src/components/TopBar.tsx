import appIcon from "../assets/app-icon.png";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";
import { CoffeePill } from "./Coffee";
import { FeedbackButton } from "./Feedback";
import { LangMenu } from "./LangMenu";

export function TopBar() {
  const { t } = useI18n();
  const { lang, setLang, game } = useStore();
  return (
    <header className="topbar">
      <div className="topbar-brand">
        <img className="topbar-logo" src={appIcon} alt="" />
        <b className="topbar-name">Shield</b>
        <CoffeePill />
      </div>
      <div className="topbar-right">
        {game.running && <span className="fnbadge"><span className="live-dot" aria-hidden />{t.home.running}</span>}
        <FeedbackButton />
        <LangMenu label={t.lang.label} value={lang} onChange={setLang} />
      </div>
    </header>
  );
}
