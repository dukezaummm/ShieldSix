import { useState } from "react";
import { Coffee, X } from "lucide-react";
import { api } from "../api";
import { Row } from "./Panel";
import { useI18n } from "../i18n";
import { useStore } from "../state/store";

/** Link de apoio do projeto (Buy Me a Coffee). Vazio esconde a box no Sobre e no Inicio: trocar so esta linha. */
export const COFFEE_URL = "";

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
