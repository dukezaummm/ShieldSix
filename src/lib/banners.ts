import { useSyncExternalStore } from "react";
import { quietApi } from "../api";
import luciaNeon from "../assets/banners/lucia-neon.jpg";
import lucia from "../assets/banners/lucia.jpg";
import gta6Arte from "../assets/banners/gta6-arte.jpg";
import gta6 from "../assets/banners/gta6.jpg";
import gtaSplash from "../assets/gta-splash.png";

export type Banner = { id: string; src: string; label: string; position: string; custom?: boolean };

/** The first one is the launcher's default banner; the rest are extras the owner can pick. */
export const BANNERS: Banner[] = [
  { id: "lucia-neon", src: luciaNeon, label: "Neon", position: "72% 30%" },
  { id: "lucia", src: lucia, label: "Retrato", position: "70% 30%" },
  { id: "gta6-arte", src: gta6Arte, label: "Arte", position: "50% 30%" },
  { id: "gta6", src: gta6, label: "Logo", position: "50% 40%" },
  { id: "classico", src: gtaSplash, label: "Clássico", position: "70% 30%" },
];

/** A escolha fica nas preferencias do visual (localStorage): o id de um banner ou "w:<nome>" de um
 *  wallpaper do jogador (Meus wallpapers, pasta de dados do launcher). */
const KEY = "shieldsix.banner";
const WALL = "w:";
const listeners = new Set<() => void>();
const notify = () => listeners.forEach((l) => l());

/** Imagem inteira (data URL) so do wallpaper escolhido; as outras sao esquecidas ao trocar. */
const wallSrc = new Map<string, string>();
const wallBanner = new Map<string, Banner>();
const loading = new Map<string, Promise<string | null>>();
/** Miniaturas reduzidas (THUMB px de largura); false = a imagem nao abre (erro na miniatura). */
const thumbs = new Map<string, string | false>();
const thumbQueue: string[] = [];
let thumbBusy = false;
/** A imagem escolhida sumiu ou nao abre mais: aviso pendente (mostrado uma vez pela tela). */
let goneNotice = false;

const THUMB = 320;

export const wallId = (name: string) => `${WALL}${name}`;

function stored(): string | null {
  try { return localStorage.getItem(KEY); } catch { return null; /* storage off: default banner */ }
}

function chosenWall(): string | null {
  const id = stored();
  return id?.startsWith(WALL) ? id.slice(WALL.length) : null;
}

/** Decodifica de verdade (arquivo cortado ou corrompido com cabecalho certo falha aqui). */
function decode(src: string): Promise<HTMLImageElement> {
  const img = new Image();
  img.src = src;
  return img.decode().then(() => {
    if (!img.naturalWidth && !img.naturalHeight && !src.startsWith("data:image/svg")) throw new Error("empty");
    return img;
  });
}

/** Miniatura reduzida em canvas; o original fica so na variavel local e e descartado. */
function shrink(img: HTMLImageElement): string | null {
  try {
    const w0 = img.naturalWidth || 1600;
    const h0 = img.naturalHeight || 900;
    const k = Math.min(1, THUMB / w0);
    const c = document.createElement("canvas");
    c.width = Math.max(1, Math.round(w0 * k));
    c.height = Math.max(1, Math.round(h0 * k));
    const ctx = c.getContext("2d");
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, c.width, c.height);
    return c.toDataURL("image/jpeg", 0.82);
  } catch { return null; }
}

/** Le e confere a imagem inteira de um wallpaper (so para o escolhido). null = sumiu ou nao abre. */
export function loadWallpaper(name: string): Promise<string | null> {
  const have = wallSrc.get(name);
  if (have) return Promise.resolve(have);
  let p = loading.get(name);
  if (!p) {
    p = quietApi.wallpaperData(name)
      .then(async (src) => {
        const img = await decode(src);
        if (!thumbs.has(name)) { const t = shrink(img); if (t) thumbs.set(name, t); }
        // a escolha pode ter mudado enquanto lia: so guarda a imagem inteira se ainda for a escolhida
        if (chosenWall() === name) wallSrc.set(name, src);
        notify();
        return src;
      })
      .catch(() => { thumbs.set(name, false); notify(); return null; })
      .finally(() => loading.delete(name));
    loading.set(name, p);
  }
  return p;
}

/** Miniaturas uma por vez: no maximo uma imagem inteira na memoria durante a reducao. */
function pumpThumbs() {
  if (thumbBusy) return;
  const name = thumbQueue.shift();
  if (!name) return;
  if (thumbs.has(name)) { pumpThumbs(); return; }
  thumbBusy = true;
  const done = (t: string | false) => {
    thumbs.set(name, t);
    if (t === false && chosenWall() === name) fallBack(name, true);
    thumbBusy = false;
    notify();
    pumpThumbs();
  };
  const full = wallSrc.get(name);
  (full ? Promise.resolve(full) : quietApi.wallpaperData(name))
    .then(decode)
    .then((img) => done(shrink(img) ?? false), () => done(false));
}

function queueThumb(name: string) {
  if (thumbs.has(name) || thumbQueue.includes(name)) return;
  thumbQueue.push(name);
  pumpThumbs();
}

/** A imagem escolhida sumiu ou nao abre: volta ao padrao (warn = deixa o aviso para a tela). */
function fallBack(name: string, warn = false) {
  if (chosenWall() !== name) return;
  if (warn) goneNotice = true;
  setBanner(BANNERS[0].id);
}

function current(): Banner {
  const id = stored();
  const name = chosenWall();
  if (id && name) {
    const src = wallSrc.get(name);
    if (src) {
      let b = wallBanner.get(name);
      if (!b || b.src !== src) { b = { id, src, label: name, position: "50% 50%", custom: true }; wallBanner.set(name, b); }
      return b;
    }
    // ainda lendo: o padrao aparece ate a imagem chegar
    return BANNERS[0];
  }
  return BANNERS.find((b) => b.id === id) ?? BANNERS[0];
}

function ensureLoaded() {
  const name = chosenWall();
  // so a escolhida fica inteira na memoria
  for (const k of [...wallSrc.keys()]) if (k !== name) { wallSrc.delete(k); wallBanner.delete(k); }
  if (name && !wallSrc.has(name)) void loadWallpaper(name).then((src) => { if (!src) fallBack(name, true); });
}

export function setBanner(id: string) {
  try { localStorage.setItem(KEY, id); } catch { /* storage off: choice lasts this run only */ }
  ensureLoaded();
  notify();
}

/** Removido pelo jogador: esquece imagem e miniatura e, se era o escolhido, volta ao padrao sem aviso. */
export function forgetWallpaper(name: string) {
  wallSrc.delete(name);
  wallBanner.delete(name);
  thumbs.delete(name);
  fallBack(name);
  notify();
}

/** Nao esta mais na pasta (apagado fora do launcher): igual a forget, mas avisa se era o escolhido. */
export function wallpaperMissing(name: string) {
  wallSrc.delete(name);
  wallBanner.delete(name);
  thumbs.delete(name);
  fallBack(name, true);
  notify();
}

/** O id escolhido agora (um banner, ou wallId de um wallpaper, mesmo enquanto a imagem carrega). */
export function chosenId(): string {
  return stored() ?? BANNERS[0].id;
}

/** Entrega o aviso pendente uma vez (true = a tela mostra o toast agora). */
export function takeGoneNotice(): boolean {
  const v = goneNotice;
  goneNotice = false;
  return v;
}

const subscribe = (l: () => void) => { listeners.add(l); return () => { listeners.delete(l); }; };

ensureLoaded();

export function useBanner(): Banner {
  return useSyncExternalStore(subscribe, current);
}

/** Ha aviso pendente? (re-renderiza quando aparece) */
export function useGoneNotice(): boolean {
  return useSyncExternalStore(subscribe, () => goneNotice);
}

/** Miniatura reduzida de um wallpaper: string = pronta, false = nao abre, null = ainda lendo. */
export function useWallpaperThumb(name: string): string | false | null {
  const t = useSyncExternalStore(subscribe, () => thumbs.get(name) ?? null);
  if (t === null) queueThumb(name);
  return t;
}
