import { Suspense, lazy } from "react";
import { Skeleton } from "../components/Skeleton";

// A pagina carrega o catalogo das opcoes (src-tauri/data/larp-opcoes-ui.json, ~500 KB) so quando aberta.
const Page = lazy(() => import("./Options").then((m) => ({ default: m.LarpOptions })));

export function LarpOptions() {
  return (
    <Suspense fallback={<Skeleton h={300} />}>
      <Page />
    </Suspense>
  );
}

/** So o topo "Essenciais" de Opcoes (resolucao, janela, upscaler, qualidade, FPS), para o topo de Tecnologias. */
export function OptionsEssentials() {
  return (
    <Suspense fallback={<Skeleton h={120} />}>
      <Page essentialsOnly />
    </Suspense>
  );
}
