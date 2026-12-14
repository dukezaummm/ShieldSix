import { useState } from "react";
import { Coffee, Users, X } from "lucide-react";
import { api } from "../api";
import { Row } from "./Panel";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";

/** Link de apoio do projeto (Buy Me a Coffee). Vazio esconde a box no Sobre e no Inicio: trocar so esta linha. */
export const COFFEE_URL = "https://buymeacoffee.com/dukezaum";

// fechada no Inicio: vale ate o launcher fechar (trocar de aba nao traz de volta, reabrir o launcher traz)
let closedOnHome = false;

/** Box "Apoie o projeto" no padrao do "Minimizar ao jogar". onHome: X pequeno na lateral que fecha a box. */
export function CoffeeBox({ onHome }: { onHome?: boolean }) {
  const { t } = useI18n();
  const { run } = useStore();
  const [closed, setClosed] = useState(onHome ? closedOnHome : false);
  if (!COFFEE_URL || closed) return null;
  const c = t.coffee;
  return (
    <div className={`coffee${onHome ? " on-home" : ""}`}>
      <Row title={<span className="coffee-t"><Coffee size={14} aria-hidden />{c.title}</span>} desc={c.desc}>
        <button type="button" className="btn sub sm" onClick={() => void run(() => api.openUrl(COFFEE_URL))}>
          <Coffee size={13} aria-hidden />{c.go}
        </button>
      </Row>
      {onHome && (
        <button type="button" className="coffee-x" aria-label={c.close} title={c.close}
          onClick={() => { closedOnHome = true; setClosed(true); }}>
          <X size={12} aria-hidden />
        </button>
      )}
    </div>
  );
}

/** Link da comunidade (Fluxer). Vazio esconde a box no Sobre e no Inicio: trocar so esta linha. */
export const COMMUNITY_URL = "https://fluxer.gg/lXQyinB9";

// fechada no Inicio: vale ate o launcher fechar, como a do apoio
let communityClosedOnHome = false;

/** Box "Entre na comunidade", no mesmo padrao da "Apoie o projeto". onHome: X pequeno que fecha a box. */
export function CommunityBox({ onHome }: { onHome?: boolean }) {
  const { t } = useI18n();
  const { run } = useStore();
  const [closed, setClosed] = useState(onHome ? communityClosedOnHome : false);
  if (!COMMUNITY_URL || closed) return null;
  const c = t.community;
  return (
    <div className={`coffee community${onHome ? " on-home" : ""}`}>
      <Row title={<span className="coffee-t"><Users size={14} aria-hidden />{c.title}</span>} desc={c.desc}>
        <button type="button" className="btn join sm" onClick={() => void run(() => api.openUrl(COMMUNITY_URL))}>
          <Users size={13} aria-hidden />{c.go}
        </button>
      </Row>
      {onHome && (
        <button type="button" className="coffee-x" aria-label={c.close} title={c.close}
          onClick={() => { communityClosedOnHome = true; setClosed(true); }}>
          <X size={12} aria-hidden />
        </button>
      )}
    </div>
  );
}
