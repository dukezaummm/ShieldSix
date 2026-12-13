// Botao "Baixar" de uma tecnologia indisponivel so por falta de um arquivo do fabricante (XeSS da Intel,
// MFG Unlocker, NVIDIA Streamline): o mesmo downloader do onboarding (SHA-256 e assinatura conferidas).
import { useState } from "react";
import { Download, Loader2 } from "lucide-react";
import { api } from "../api";
import { tpl, useI18n } from "../i18n";
import { useStore } from "../state/store";
import { pkgFailText } from "./PkgPane";

export function PkgGet({ pkgs }: { pkgs: string[] }) {
  const { t, lang } = useI18n();
  const { track, game, kitBusy, toast, refreshKit, refreshProfiles } = useStore();
  const [busy, setBusy] = useState(false);
  if (!pkgs.length) return null;
  const get = async () => {
    setBusy(true);
    try {
      const r = await track(() => api.pkgInstall(pkgs));
      const bad = (r ?? []).filter((x) => !x.ok);
      if (bad.length) toast(tpl(t.tech.pkgGetFail, { why: [...new Set(bad.map((x) => pkgFailText(x.code, lang)))].join(" ") }), "warn");
      await Promise.all([refreshKit(), refreshProfiles()]);
    } finally {
      setBusy(false);
    }
  };
  return (
    <button type="button" className="btn primary sm" disabled={busy || kitBusy || game.running} title={game.running ? t.common.gameOpenBlocked : undefined} onClick={() => void get()}>
      {busy ? <Loader2 size={13} aria-hidden className="spinning" /> : <Download size={13} aria-hidden />}
      {busy ? t.tech.pkgGetting : t.tech.pkgGet}
    </button>
  );
}
