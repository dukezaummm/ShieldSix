import type { Wallpaper } from "./types";

/** Mock de "Meus wallpapers": imagens geradas (gradientes SVG) guardadas so na memoria da pagina.
 *  ?mock=nowall comeca sem nenhum; ?mock=wallgone faz a imagem escolhida "sumir" (volta ao padrao);
 *  ?mock=wallbroken deixa a primeira imagem corrompida (cabecalho de JPG certo, conteudo que nao abre). */
const flag = (v: string) => typeof location !== "undefined" && new URLSearchParams(location.search).getAll("mock").includes(v);

const PALETTES: [string, string, string][] = [
  ["#0b1d3a", "#1f6feb", "#f0b429"],
  ["#2b0b3a", "#c2185b", "#ff9e40"],
  ["#06291f", "#0f9d74", "#c6f432"],
  ["#1a1a1a", "#5a5a5a", "#e0e0e0"],
];

function art(i: number): string {
  const [a, b, c] = PALETTES[i % PALETTES.length];
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="900" viewBox="0 0 1600 900">`
    + `<defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${a}"/><stop offset=".6" stop-color="${b}"/><stop offset="1" stop-color="${c}"/></linearGradient></defs>`
    + `<rect width="1600" height="900" fill="url(#g)"/>`
    + `<circle cx="${1150 - i * 120}" cy="${300 + i * 60}" r="${220 + i * 30}" fill="#fff" fill-opacity=".12"/>`
    + `<path d="M0 760 L420 520 L760 700 L1100 460 L1600 720 L1600 900 L0 900 Z" fill="#000" fill-opacity=".35"/></svg>`;
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg).replace(/\(/g, "%28").replace(/\)/g, "%29")}`;
}

const NOW = Math.floor(Date.now() / 1000);
const store: { list: Wallpaper[]; src: Map<string, string>; n: number } = { list: [], src: new Map(), n: 0 };

function put(i: number, added: number): Wallpaper {
  const name = `a1b2c3d4e5f6${(0x1000 + i).toString(16)}.jpg`;
  const w = { name, bytes: 1_200_000 + i * 340_000, added };
  store.src.set(name, art(i));
  store.list = [w, ...store.list.filter((x) => x.name !== name)];
  return w;
}

if (!flag("nowall")) { put(0, NOW - 7200); put(1, NOW - 3600); }
const FIRST = `a1b2c3d4e5f6${(0x1000).toString(16)}.jpg`;
store.n = store.list.length;

const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

export async function mockWallList(): Promise<Wallpaper[]> { await wait(60); return [...store.list]; }

export async function mockWallAdd(path: string): Promise<Wallpaper> {
  await wait(250);
  if (!/\.(png|jpe?g|webp)$/i.test(path)) throw "wallpaper:type";
  return put(store.n++, Math.floor(Date.now() / 1000));
}

export async function mockWallRemove(name: string): Promise<null> {
  await wait(80);
  store.list = store.list.filter((x) => x.name !== name);
  store.src.delete(name);
  return null;
}

export async function mockWallData(name: string): Promise<string> {
  await wait(40);
  const s = store.src.get(name);
  if (!s || flag("wallgone")) throw "wallpaper:gone";
  if (flag("wallbroken") && name === FIRST) return "data:image/jpeg;base64,/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAP////8=";
  return s;
}
