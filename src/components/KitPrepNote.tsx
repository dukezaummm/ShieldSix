import { useEffect, useState } from "react";
import { Info } from "lucide-react";
import { quietApi } from "../api";
import { tpl, useI18n } from "../i18n";
import { humanizeKit } from "../lib/kitText";
import { useStore } from "../state/store";

/** Linha discreta quando o kit nao conseguiu se preparar sozinho na pasta (dist_status.kit_error).
 *  Nao e erro: o proximo perfil, opcao ou ajuste tenta de novo. err = o valor ja lido (Atualizacoes);
 *  sem err, le o dist_status em silencio e de novo a cada leitura do kit. */
export function KitPrepNote({ err }: { err?: string | null }) {
  const { t } = useI18n();
  const { kit } = useStore();
  const [read, setRead] = useState<string | null>(null);
  const own = err === undefined;
  useEffect(() => {
    if (!own) return;
    let live = true;
    quietApi.distStatus().then((d) => { if (live) setRead(d.kit_error ?? null); }, () => {});
    return () => { live = false; };
  }, [own, kit]);
  const why = own ? read : err;
  if (!why) return null;
  return (
    <p className="sub small" role="status">
      {/* motivo que a tela nao conhece (saida crua do kit): a frase geral de preparacao, nunca o aviso "sem traducao" */}
      <Info size={12} aria-hidden /> {tpl(t.common.kitPrep, { why: humanizeKit(why, t.tech.caps as Record<string, string>, t.kitText, t.kitText.say.prepFail) })}
    </p>
  );
}
