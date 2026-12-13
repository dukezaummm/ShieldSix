import { useI18n } from "../i18n";
import { recText } from "../lib/recText";
import "../styles/rec.css";

/**
 * O selo unico "Recomendado" do app (Tecnologias, linha XeSS, Console, memoria de streaming, PC Setup,
 * assistente). Sempre calculado para este PC por quem chama (lib/recommend.ts); o porque vai no title
 * e para o leitor de tela. Nunca so cor: o texto diz.
 */
export function RecBadge({ why, className }: { why: string; className?: string }) {
  const { lang } = useI18n();
  const r = recText(lang);
  return (
    <span className={`recb${className ? ` ${className}` : ""}`} title={why || undefined}>
      {r.badge}
      {why && <span className="sr-only">. {why}</span>}
    </span>
  );
}
