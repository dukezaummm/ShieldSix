import { createContext, useContext, useMemo, type ReactNode } from "react";
import type { Lang } from "../api/types";
import { en } from "./en";
import { pt, type Dict } from "./pt";

export type { Dict };
export const DICTS: Record<Lang, Dict> = { pt, en };

const MINUS = "−";
const nfCache = new Map<string, Intl.NumberFormat>();
function nf(lang: Lang, digits: number): Intl.NumberFormat {
  const key = `${lang}|${digits}`;
  let f = nfCache.get(key);
  if (!f) {
    f = new Intl.NumberFormat(lang === "pt" ? "pt-BR" : "en-US", { minimumFractionDigits: digits, maximumFractionDigits: digits });
    nfCache.set(key, f);
  }
  return f;
}
const dtCache = new Map<string, Intl.DateTimeFormat>();
function dtf(lang: Lang, kind: "date" | "datetime" | "time"): Intl.DateTimeFormat {
  const key = `${lang}|${kind}`;
  let f = dtCache.get(key);
  if (!f) {
    const opts: Intl.DateTimeFormatOptions = kind === "date" ? { day: "2-digit", month: "short", year: "numeric" }
      : kind === "time" ? { hour: "2-digit", minute: "2-digit" }
      : { day: "2-digit", month: "short", hour: "2-digit", minute: "2-digit" };
    f = new Intl.DateTimeFormat(lang === "pt" ? "pt-BR" : "en-US", opts);
    dtCache.set(key, f);
  }
  return f;
}

export type Fmt = {
  num: (v: number | null | undefined, digits?: number) => string;
  signed: (v: number, digits?: number) => string;
  pct: (v: number, digits?: number) => string;
  bytes: (b: number) => string;
  mb: (mb: number) => string;
  dur: (s: number) => string;
  /** tempo longo, em horas e minutos: 47 min, 1 h 12 min (abaixo de 1 min, em segundos) */
  hm: (s: number) => string;
  clock: (s: number) => string;
  date: (iso: string) => string;
  datetime: (iso: string) => string;
};

function makeFmt(lang: Lang): Fmt {
  const num = (v: number | null | undefined, digits = 0) => {
    if (v === null || v === undefined || !Number.isFinite(v)) return "-";
    const s = nf(lang, digits).format(Math.abs(v));
    return v < 0 && s.replace(/[0.,]/g, "") !== "" ? MINUS + s : s;
  };
  return {
    num,
    signed: (v, digits = 1) => (v > 0 ? "+" : "") + num(v, digits),
    pct: (v, digits = 1) => `${v > 0 ? "+" : ""}${num(v, digits)}%`,
    bytes: (b) => (b >= 1024 ** 3 ? `${num(b / 1024 ** 3, 2)} GB` : `${num(b / 1024 ** 2, 0)} MB`),
    mb: (mb) => (mb >= 1024 ? `${num(mb / 1024, 2)} GB` : `${num(mb, 0)} MB`),
    dur: (s) => {
      // arredonda o total antes: 119,6 s = 2 min 00 s (nunca "1 min 60 s")
      const tot = Math.max(0, Math.round(s));
      const m = Math.floor(tot / 60);
      const r = tot % 60;
      return m > 0 ? `${m} min ${String(r).padStart(2, "0")} s` : `${r} s`;
    },
    hm: (s) => {
      const tot = Math.max(0, Math.round(s));
      if (tot < 60) return `${tot} s`;
      const mins = Math.round(tot / 60);
      const h = Math.floor(mins / 60);
      const m = mins % 60;
      return h > 0 ? `${h} h ${String(m).padStart(2, "0")} min` : `${m} min`;
    },
    clock: (s) => {
      const m = Math.floor(s / 60);
      const r = Math.floor(s % 60);
      return `${m}:${String(r).padStart(2, "0")}`;
    },
    date: (iso) => { const d = new Date(iso); return Number.isNaN(d.getTime()) ? iso : dtf(lang, "date").format(d); },
    datetime: (iso) => { const d = new Date(iso); return Number.isNaN(d.getTime()) ? iso : dtf(lang, "datetime").format(d); },
  };
}

/** Troca {chave} pelos valores. */
export function tpl(s: string, vars: Record<string, string | number>): string {
  return s.replace(/\{(\w+)\}/g, (_, k: string) => (k in vars ? String(vars[k]) : `{${k}}`));
}

type I18n = { lang: Lang; t: Dict; f: Fmt };
const Ctx = createContext<I18n>({ lang: "pt", t: pt, f: makeFmt("pt") });

export function I18nProvider({ lang, children }: { lang: Lang; children: ReactNode }) {
  const value = useMemo<I18n>(() => ({ lang, t: DICTS[lang], f: makeFmt(lang) }), [lang]);
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export const useI18n = () => useContext(Ctx);
