import { Suspense, lazy } from "react";
import { ArrowRight, ScanLine } from "lucide-react";
import { Skeleton } from "../components/Skeleton";
import { useI18n } from "../i18n";
import { openOptionsAt } from "../lib/optsNav";
import { useStore } from "../state/store";

// A pagina carrega o catalogo das opcoes (src-tauri/data/larp-opcoes-ui.json, ~500 KB) so quando aberta.
const Page = lazy(() => import("./Options").then((m) => ({ default: m.LarpOptions })));

export function LarpOptions() {
  return (
    <Suspense fallback={<Skeleton h={300} />}>
      <Page />
    </Suspense>
  );
}

/** Atalho de Tecnologias para a aba Upscaling e quadros das Opcoes (sem controles repetidos aqui). */
export function OptionsEssentials() {
  const { setTab } = useStore();
  const { lang } = useI18n();
  return (
    <button type="button" className="btn sub sm opts-shortcut" onClick={() => openOptionsAt(setTab, "upscale")}>
      <ScanLine size={14} aria-hidden />{lang === "pt" ? "Abrir opções de upscaling e quadros" : "Open upscaling and frame options"}<ArrowRight size={13} aria-hidden />
    </button>
  );
}
