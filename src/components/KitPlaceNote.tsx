import { ShieldAlert, TriangleAlert } from "lucide-react";
import type { DistStatus } from "../api/types";
import { tpl, useI18n } from "../i18n";
import { kitSay } from "../lib/result";

/** O kit faltando depois que o launcher abriu (dist_status.kit_place): copia que falhou, com o motivo,
 *  ou arquivos que sumiram logo depois (antivirus), com o caminho para restaurar. */
export function KitPlaceNote({ place }: { place: DistStatus["kit_place"] }) {
  const { t } = useI18n();
  const c = t.common;
  if (!place) return null;
  if (place.code === "vanished") {
    return (
      <div className="warn small kit-place" role="alert">
        <ShieldAlert size={13} aria-hidden /> <span><b>{c.kitPlaceVanished}</b> {c.kitPlaceVanishedHow}</span>
      </div>
    );
  }
  const text = place.code === "failed" ? (place.note ? tpl(c.kitPlaceFailed, { why: kitSay(place.note, t) }) : c.kitPlaceFailedNoWhy) : c.kitPlaceMissing;
  return <p className="warn small kit-place" role="alert"><TriangleAlert size={12} aria-hidden /> {text}</p>;
}
