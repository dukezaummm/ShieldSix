import { useState } from "react";

/** useState guardado no localStorage; valor invalido ou storage desligado cai no padrao. */
export function useLocal<T>(key: string, def: T, valid: (v: unknown) => v is T) {
  const [v, setV] = useState<T>(() => {
    try {
      const raw = localStorage.getItem(key);
      if (raw === null) return def;
      const parsed: unknown = JSON.parse(raw);
      return valid(parsed) ? parsed : def;
    } catch { return def; }
  });
  const set = (n: T) => {
    setV(n);
    try { localStorage.setItem(key, JSON.stringify(n)); } catch { /* storage off: vale so nesta execucao */ }
  };
  return [v, set] as const;
}

/** Tira do titulo da release o prefixo repetido ("LarpCity v1.3.1 - Windows NVIDIA"). */
export function shortTitle(title: string, tag: string): string {
  let s = title
    .replace(/[\s\-\u2013\u2014:|,(]*windows[\s,/\-]*nvidia\)?/gi, " ")
    .replace(/^\s*larp\s*city\s*/i, "")
    .replace(new RegExp(`^\\s*${tag.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\b`, "i"), "")
    .replace(/^\s*v?\d+(\.\d+)+(-[\w.]+)?\b/i, "");
  // Sobras como "(Windows NVIDIA, release candidate)" ou "[Test build]": vira texto limpo.
  s = s.replace(/[[\]()]/g, " ").replace(/\s*,\s*/g, ", ").replace(/\s{2,}/g, " ");
  s = s.replace(/^[\s\-\u2013\u2014:|·,]+|[\s\-\u2013\u2014:|·,]+$/g, "");
  return s ? s.charAt(0).toUpperCase() + s.slice(1) : s;
}

/** Primeira linha util das notas (para a linha do historico quando o titulo nao diz nada). */
export function notesSummary(md: string): string {
  for (const raw of md.split(/\r?\n/)) {
    const l = raw.trim();
    if (!l || l.startsWith("#") || /^(cache|sha-?256)\s*:/i.test(l) || /^[-*_]{3,}$/.test(l)) continue;
    return l.replace(/^[-*+]\s+|^\d+\.\s+/, "").replace(/[*_`]/g, "").replace(/\[([^\]]+)\]\([^)]*\)/g, "$1").trim();
  }
  return "";
}
