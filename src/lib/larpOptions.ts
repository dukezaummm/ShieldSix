// Catalogo das opcoes do LARP 1.3.0 para a tela "Opcoes do LARP": o mesmo src-tauri/data/larp-opcoes-ui.json que o
// backend (options.rs) embute para validar. Gerado por src-tauri/data/larp-opcoes-ui.py a partir do catalogo
// verificado (src-tauri/data/larp-opcoes.json) com textos PT e EN.
import raw from "../../src-tauri/data/larp-opcoes-ui.json";
import type { Lang } from "../api/types";
import { quietApi, type OptionsStatus } from "../api";

// options_status: as telas que abrem juntas (Tecnologias: Essenciais e RECOMENDADAS) dividem a mesma
// leitura em andamento; terminada, a proxima chamada le de novo. Sem pasta ou sem dados e estado normal:
// leitura quieta (sem toast), a tela mostra o vazio.
// Depois de qualquer escrita (opcao, perfil, console, RECOMENDADAS, acao do kit) a leitura em andamento
// ja nao serve: ela leu os arquivos antigos. invalidateOptions() faz o proximo pedido ler de novo.
let optsInflight: { gen: number; p: Promise<OptionsStatus> } | null = null;
let optsGen = 0;
export function invalidateOptions(): void {
  optsGen++;
}
export function readOptions(): Promise<OptionsStatus> {
  if (!optsInflight || optsInflight.gen !== optsGen) {
    const p = quietApi.optionsStatus().finally(() => { if (optsInflight?.p === p) optsInflight = null; });
    optsInflight = { gen: optsGen, p };
  }
  return optsInflight.p;
}

export type T2 = { pt: string; en: string };
export type OptRule = {
  values?: string[]; num?: "int" | "float"; min?: number; max?: number; path?: "dir" | "dll"; keys?: boolean;
  /** Rotulos que o arquivo pode ter no lugar do numero (gamma da build Z: "2.40" = passo 15): rotulo -> numero. */
  labels?: Record<string, string>;
  /** Valores da lista lidos so por algumas builds (rc4, Z...): options.rs Rule::value_fits. */
  only?: Record<string, string[]>;
};
export type OptAccess = "write" | "profile" | "kit" | "fixed" | "info" | "dev";
export type OptLink = "tweak" | "stream" | "console" | "heap";
export type OptDef = {
  id: string; g: number; src: string; key: string; env: string | null;
  label: T2; desc: T2; def: T2; ui: "select" | "toggle" | "segmented" | "number" | "path" | "slider";
  apply: T2 | null; gpu: T2 | null; f10: T2 | null; prec: T2 | null;
  impact: { quality: T2 | null; performance: T2 | null; latency: T2 | null };
  conf?: T2; risk?: T2; note?: T2;
  restart: boolean; nvidia: boolean; latency: boolean; lowers: boolean;
  section: "main" | "experimental" | "dev"; access: OptAccess; link?: OptLink;
  rule?: OptRule; store?: "settings" | "menu" | "controls" | "options" | "env" | "intro"; envName?: string;
  /** So na build nativa do kit (XeSS), nao no LARP 1.3.0: a tela so mostra com ela instalada. */
  native?: boolean;
  /** So placas AMD (Anti-Lag 2): "so AMD" nas outras. */
  amd?: boolean;
  /** Observacao que so vale com a build nativa do kit (mostrada so com ela). */
  nativeNote?: T2;
  /** Lida so por estas builds (rc4 = LARP v1.3.1-rc.4; D / E = nativa do kit nessa etapa ou acima): a tela so mostra com uma delas. */
  builds?: string[];
  /** Builds que NAO leem a opcao, mesmo sobre uma de `builds` (etapa V: base nova do motor). */
  notBuilds?: string[];
  /** Melhoria ligada por padrao no motor 0.4.7: a escolha "padrao" (sem a variavel) com rotulo proprio e
   *  cada valor da regra com o seu ("0" = Desligado, gravado como o motor le, nunca a linha tirada). */
  pick?: { def: T2; v: Record<string, T2> };
};

type Raw = { groups: T2[]; keyNames: string[]; options: OptDef[] };
const data = raw as unknown as Raw;
export const OPT_GROUPS: T2[] = data.groups;
export const OPTS: OptDef[] = data.options;
export const OPT_BY_ID: Map<string, OptDef> = new Map(OPTS.map((o) => [o.id, o]));
/** Troca o id interno de uma opcao ("settings:upscaler_mode") pelo rotulo da tela num texto do backend:
 *  o jogador nunca ve o id. Ids desconhecidos ficam como estao. */
export function optLabelsIn(s: string, lang: Lang): string {
  return s.replace(/\b(?:settings|menu|controls|options|env|intro|launch|cli):[A-Za-z0-9_:-]*[A-Za-z0-9_]/g, (id) => {
    const o = OPT_BY_ID.get(id);
    return o ? `"${o.label[lang]}"` : id;
  }).replace(/\bLARP_[A-Z0-9_]+\b/g, (name) => {
    // a variavel de abertura sozinha (sem o prefixo env:) tambem vira o rotulo
    const o = OPT_BY_ENV.get(name);
    return o ? `"${o.label[lang]}"` : name;
  });
}
const OPT_BY_ENV: Map<string, OptDef> = new Map(OPTS.filter((o) => o.store === "env" || o.src === "env").map((o) => [o.envName ?? (o.key.startsWith("LARP_") ? o.key : (o.env ?? "").split(" ")[0]), o]));
/** Nomes de tecla que o controls.ini do LARP aceita (mouse.rs parse_vk), alem de letra/digito e 0xNN. */
export const KEY_NAMES: string[] = data.keyNames;
const KEY_SET = new Set(KEY_NAMES);

/** Uma tecla como o LARP le (maiusculas), ou null. O mesmo que options.rs key_token. */
export function keyToken(t: string): string | null {
  const u = t.toUpperCase();
  if (u.length === 1 && /^[A-Z0-9]$/.test(u)) return u;
  if (u.startsWith("0X")) {
    const h = u.slice(2);
    return /^[0-9A-F]{1,4}$/.test(h) && parseInt(h, 16) <= 255 ? `0x${h}` : null;
  }
  return KEY_SET.has(u) ? u : null;
}

/** Sugestoes para o campo de teclas: o que ja foi digitado antes da ultima virgula + nomes que comecam
 *  pelo pedaco atual (letras e digitos primeiro sao obvios; a lista mostra os nomes do LARP). */
export function keySuggestions(draft: string, max = 40): string[] {
  const at = draft.lastIndexOf(",");
  const head = at >= 0 ? `${draft.slice(0, at + 1).trim()} ` : "";
  const part = (at >= 0 ? draft.slice(at + 1) : draft).trim().toUpperCase();
  const pool = head ? KEY_NAMES : ["none", ...KEY_NAMES];
  return pool.filter((n) => n.toUpperCase().startsWith(part)).slice(0, max).map((n) => `${head}${n}`);
}

export const tx = (t: T2 | null | undefined, lang: Lang) => (t ? t[lang] : "");

/** Escolha do kit que a tela grava quando o kit nao a segura (options.rs kit_free): a do tweak, com regra e arquivo. */
export function kitFree(o: OptDef): boolean {
  return o.access === "kit" && o.link === "tweak" && !!o.rule && !!o.store;
}

/** A tela grava esta opcao agora: as de escrita sempre; a do tweak so com o tweak desligado (options.rs apply). */
export function canWrite(o: OptDef, s: { tweak_on: boolean } | null | undefined): boolean {
  return o.access === "write" || (kitFree(o) && !!s && !s.tweak_on);
}

/** Os modos que o LARP 1.3.0 usa com o upscaler do settings.ini (options.rs upscaler_modes): os seis com
 *  DLSS, FSR, DittoSR ou XeSS (padrao: DLSS ou FSR da camada); nenhum com o do titulo (off). */
export function upscalerModes(o: OptDef, upscaler: string | null | undefined): string[] {
  return upscaler?.trim().toLowerCase() === "off" ? [] : (o.rule?.values ?? []);
}

/** O numero de um rotulo que o arquivo tem (gamma da build Z grava "2.40" = passo 15); o resto como esta. */
export function unlabel(o: Pick<OptDef, "rule">, v: string | null): string | null {
  const l = o.rule?.labels;
  return v !== null && l && Object.prototype.hasOwnProperty.call(l, v) ? l[v] : v;
}

/** O rotulo de um numero (o inverso de unlabel), para mostrar ao lado do passo. */
export function labelOf(o: Pick<OptDef, "rule">, v: string | null): string | null {
  const l = o.rule?.labels;
  if (!l || v === null) return null;
  return Object.keys(l).find((k) => l[k] === v) ?? null;
}

/** A opcao com a lista que o larp.exe instalado le: sem os valores de outras builds (rule.only) e, no
 *  Series S, sem upscaler_mode native (options.rs upscaler_modes_for, V20-01). O valor ja gravado
 *  continua aparecendo (o controle mostra um valor fora da lista como esta). */
export function offered(o: OptDef, s: { builds?: string[]; series_s?: boolean } | null | undefined): OptDef {
  const r = o.rule;
  if (!r?.values?.length) return o;
  const have = s?.builds ?? [];
  let vals = r.values.filter((v) => !r.only?.[v] || r.only[v].some((b) => have.includes(b)));
  if (o.key === "upscaler_mode" && s?.series_s) vals = vals.filter((v) => v !== "native");
  return vals.length === r.values.length ? o : { ...o, rule: { ...r, values: vals } };
}

/** As builds cujo settings le os rotulos de rule.labels (gamma "2.40" da build Z, options.rs LABEL_BUILDS). */
export const LABEL_BUILDS = ["Z", "U"];

/** O mesmo filtro do backend (options.rs validate), para avisar antes de enviar. O backend decide.
 *  Com `builds` (Status.builds): um rotulo vira o passo fora da build Z, como options.rs written_value
 *  (v1.3.0, rc.4 e v1.3.1 leem "2.40" como o numero 2.4 e descartam). */
export function checkValue(o: OptDef, raw: string, builds?: string[]): string | null {
  let v = raw.trim();
  const r = o.rule;
  if (!r || !v || v.length > 260 || /[\u0000-\u001f\u007f]/.test(v)) return null;
  if (r.labels && Object.prototype.hasOwnProperty.call(r.labels, v)) {
    return builds && !LABEL_BUILDS.some((b) => builds.includes(b)) ? r.labels[v] : v;
  }
  if (r.values?.includes(v)) return v;
  if (r.num) {
    // pt-BR digita "0,5": o INI e o backend so aceitam "0.5"
    if (/^-?\d+,\d+$/.test(v)) v = v.replace(",", ".");
    if (r.values?.includes(v)) return v;
    if (!/^-?\d+(\.\d+)?$/.test(v)) return null;
    if (r.num === "int" && v.includes(".")) return null;
    const n = Number(v);
    if (!Number.isFinite(n) || (r.min !== undefined && n < r.min) || (r.max !== undefined && n > r.max)) return null;
    return v;
  }
  if (r.keys) {
    // none / unbound sozinhos tiram a tecla; senao ate 6 teclas que o LARP conhece (uma desconhecida o
    // LARP ignoraria calado e a tecla voltaria ao padrao)
    if (/^(none|unbound)$/i.test(v)) return v.toLowerCase();
    const toks = v.split(",").map((s) => s.trim());
    if (toks.length > 6) return null;
    const keys = toks.map((s) => (s.length <= 20 ? keyToken(s) : null));
    return keys.every((k) => k !== null) ? keys.join(", ") : null;
  }
  if (r.path) {
    if (!/^[A-Za-z]:\\/.test(v) || v.length > 240 || /['"`$;&|<>%^*?]/.test(v) || v.includes("..")) return null;
    if (r.path === "dll" && !v.toLowerCase().endsWith(".dll")) return null;
    const p = v.replace(/\\+$/, "");
    // o backend exige "X:\" e mais alguma coisa (so a raiz "C:\" vira "C:" e seria recusada)
    return p.length > 3 ? p : null;
  }
  return null;
}

/** Liga/desliga sem linha no arquivo: o padrao do LARP so quando o texto e claro ("1 (on)", "On");
 *  "1 on Wine, 0 on Windows" ou "from the title" ficam desligados. */
export function toggleOn(o: Pick<OptDef, "def">, cur: string | null): boolean {
  if (cur !== null) return cur === "1";
  return /^(1|on)(\s*\([^)]*\))?$/i.test(o.def.en.trim());
}

/** Sem escolha: sem linha no arquivo, ou a palavra "default" que o proprio LARP grava para "nao escolhido"
 *  (settings.ini; config.rs pipelines_override le "default" como nenhum). Quando "default" e um dos
 *  valores da lista (keep_graphics_pipelines), ele e um valor como os outros. */
export function isUnset(o: Pick<OptDef, "rule">, cur: string | null | undefined): boolean {
  return cur === null || cur === undefined || cur.trim() === "" || (cur.trim().toLowerCase() === "default" && !o.rule?.values?.includes("default"));
}

/** O valor escolhido, ou null sem escolha (ver isUnset). */
export function chosen(o: Pick<OptDef, "rule">, cur: string | null | undefined): string | null {
  return isUnset(o, cur) ? null : (cur as string);
}

/** Padroes que o texto do catalogo nao diz como valor da lista (fonte: launch.ps1 do pacote). */
const DEF_FIX: Record<string, string> = {
  // sem -Intro o launch.ps1 passa -skipToIIS: a intro fica pulada
  "launch:-Intro": "0",
};

/** O padrao do LARP como um dos valores da opcao (ou um numero/tecla valido), lido do texto "Padrão" do
 *  catalogo ("default (on)", "game default (16)", "8 dB", "1 (on)", "On", "20 on Wine, 0 on Windows").
 *  null quando o padrao e do titulo, do sistema ou decidido na hora ("game default", "auto (...)" fora
 *  da lista, "75% of cores"): a tela mostra entao uma escolha "Padrão" propria. */
export function defaultValue(o: OptDef): string | null {
  if (o.id in DEF_FIX) return DEF_FIX[o.id];
  // as melhorias da 0.4.7: o padrao e a escolha propria sem a variavel (ligado), nao um dos valores
  if (o.pick) return null;
  const r = o.rule;
  if (!r) return null;
  const vals = r.values ?? [];
  if (vals.includes("default")) return "default";
  let t = o.def.en.trim();
  // Windows e o que vale aqui ("64 on Wine, Rust default on Windows")
  const win = /(\S+) on Windows/i.exec(t);
  if (win) t = win[1];
  else if (/ on Wine/i.test(t)) return null;
  const inner = /^(?:game\s+)?default\s*\(([^)]*)\)/i.exec(t)?.[1] ?? t;
  if (r.keys) {
    const k = inner.split(" (")[0].trim();
    return checkValue(o, k);
  }
  const tok = /^([+-]?[\w.%/-]+)/.exec(inner.trim())?.[1] ?? "";
  if (!tok) return null;
  const low = tok.toLowerCase();
  const hit = vals.find((v) => v.toLowerCase() === low);
  if (hit) return hit;
  // "On"/"Off" num liga-desliga 0/1
  if (low === "on" && vals.includes("1") && !vals.includes("on")) return "1";
  if (low === "off" && vals.includes("0") && !vals.includes("off")) return "0";
  if (r.num && /^[+-]?\d/.test(tok)) return checkValue(o, tok.replace(/%$/, ""));
  return null;
}

/** Ir de `from` para `to` reduz a imagem: o modo do upscaler so quando a fracao de render cai (a lista do
 *  LARP vai de native a ultra performance; sem escolha vale o padrao, performance); as outras pela marca. */
export function lowersTo(o: OptDef, from: string | null | undefined, to: string): boolean {
  if (o.key !== "upscaler_mode") return o.lowers;
  const vals = o.rule?.values ?? [];
  return vals.indexOf(to) > vals.indexOf(chosen(o, from) ?? defaultValue(o) ?? "");
}

/** Texto do intervalo de uma regra numerica ("2 a 8"). */
export function rangeText(r: OptRule | undefined, lang: Lang): string {
  if (!r || r.min === undefined || r.max === undefined) return "";
  return lang === "pt" ? `${String(r.min).replace(".", ",")} a ${String(r.max).replace(".", ",")}` : `${r.min} to ${r.max}`;
}

/** A build instalada le a opcao: `builds` vazio ou uma delas, e nenhuma de `notBuilds` (options.rs Opt::fits). */
export function fitsBuilds(o: OptDef, have: string[]): boolean {
  if (o.notBuilds?.some((b) => have.includes(b))) return false;
  return !o.builds?.length || o.builds.some((b) => have.includes(b));
}
