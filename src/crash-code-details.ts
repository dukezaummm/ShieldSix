export type CrashCodeDetails = Readonly<Record<string, string>> & { unknown: string };

/** Localized context for a known code, with a neutral fallback for unknown codes. */
export function crashCodeExplanation(
  code: string | null,
  details: CrashCodeDetails,
  summaries: Readonly<Record<string, string>>,
): string | null {
  if (!code) return null;
  const normalized = code.toLowerCase();
  return details[normalized] ?? (summaries[normalized] ? null : details.unknown);
}
