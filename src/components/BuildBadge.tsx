import { Fingerprint } from "lucide-react";
import type { BuildIdentity } from "../api/types";
import { tpl, useI18n, type Dict } from "../i18n";
import { Tooltip } from "./Tooltip";

type B = Dict["build"];

/** "Oficial v1.3.0" / "ShieldSix 0.4.0" (a build do ShieldSix: etapa e lotes so nos docs internos) /
 *  "Personalizada (hash ABCD1234)". */
export function buildText(b: BuildIdentity, t: B): string {
  const v = b.version ?? "?";
  switch (b.kind) {
    case "official": return tpl(t.official, { v });
    case "native": return tpl(b.features ? t.native : t.nativePlain, { app: __APP_VERSION__ }).trim();
    case "unknown": return tpl(t.custom, { short: b.short ?? "?" });
    default: return t.missing;
  }
}

/** O "?" ao lado: de onde vem a identificacao. */
export function buildTip(b: BuildIdentity, t: B): string {
  const v = b.version ?? "?";
  switch (b.kind) {
    case "official": return tpl(t.tipOfficial, { v });
    case "native": return tpl(b.accepted ? t.tipNativeAccepted : t.tipNative, { stage: b.stage ?? "?", v });
    case "unknown": return tpl(t.tipCustom, { short: b.short ?? "?", txt: b.build_txt ?? t.noTxt });
    default: return t.tipMissing;
  }
}

/** A versao instalada para mostrar: a da build pelo hash; na personalizada, "desconhecida (BUILD.txt diz vX)". */
export function buildVersion(b: BuildIdentity | null | undefined, fallback: string | null, t: B): string | null {
  if (b?.kind === "unknown") return b.build_txt ? tpl(t.versionUnknown, { v: b.build_txt }) : t.versionUnknownNoTxt;
  return b?.version ?? fallback;
}

/** A build gravada numa sessao, ou "build nao registrada" (sessao antiga ou importada). */
export function sessionBuildText(b: BuildIdentity | null | undefined, t: B): string {
  return b ? buildText(b, t) : t.sessionNone;
}

/** Sessoes com builds diferentes (pelo SHA-256; so as que tem a build registrada contam). */
export function buildsDiffer(builds: (BuildIdentity | null | undefined)[]): boolean {
  const shas = new Set(builds.map((b) => b?.sha256?.toUpperCase()).filter((s): s is string => !!s));
  return shas.size > 1;
}

/** Selo "Build: ..." com o "?" explicando como foi identificada. */
export function BuildBadge({ build, compact }: { build: BuildIdentity | null | undefined; compact?: boolean }) {
  const { t } = useI18n();
  if (!build) return null;
  const text = buildText(build, t.build);
  return (
    <span className={`build-badge ${build.kind}${compact ? " compact" : ""}`} title={build.sha256 ?? undefined}>
      <Fingerprint size={12} aria-hidden />
      <span>{build.kind === "native" ? <>{t.build.prefix} <b>{text}</b></> : <>{t.build.prefix}: <b>{text}</b></>}</span>
      <Tooltip text={buildTip(build, t.build)} />
    </span>
  );
}
