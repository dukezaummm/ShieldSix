import { useState } from "react";
import shot from "../assets/optiscaler-tutorial.webp";
import { useI18n } from "../i18n";
import { Modal } from "./Modal";

/** Depois de ligar o perfil OptiScaler: a geração de quadros (XeFG) já começa ativa pelo ini do kit; como conferir o Active e ver o FPS no menu dele. */
export function OptiTutorial({ onClose }: { onClose: () => void }) {
  const { t } = useI18n();
  const x = t.tech.optiTut;
  const [big, setBig] = useState(false);
  return (
    <Modal title={x.title} onClose={onClose} cancelLabel={x.ok}>
      <div className="ot-grid">
        <div className="ot-text">
          <p className="sub">{x.lead}</p>
          <ol className="ot-steps">
            {x.steps.map((s, i) => <li key={i}>{s}</li>)}
          </ol>
          <p className="sub small">{x.note}</p>
        </div>
        <button type="button" className="ot-shot" onClick={() => setBig(true)} title={x.bigger} aria-label={x.bigger}>
          <img src={shot} alt={x.alt} />
        </button>
      </div>
      {big && (
        <button type="button" className="ot-full" onClick={() => setBig(false)} title={x.smaller} aria-label={x.smaller}>
          <img src={shot} alt={x.alt} />
        </button>
      )}
    </Modal>
  );
}
