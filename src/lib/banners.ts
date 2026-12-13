import { useSyncExternalStore } from "react";
import luciaNeon from "../assets/banners/lucia-neon.jpg";
import lucia from "../assets/banners/lucia.jpg";
import gta6Arte from "../assets/banners/gta6-arte.jpg";
import gta6 from "../assets/banners/gta6.jpg";
import gtaSplash from "../assets/gta-splash.png";

export type Banner = { id: string; src: string; label: string; position: string };

/** The first one is the launcher's default banner; the rest are extras the owner can pick. */
export const BANNERS: Banner[] = [
  { id: "lucia-neon", src: luciaNeon, label: "Lucia (neon)", position: "72% 30%" },
  { id: "lucia", src: lucia, label: "Lucia", position: "70% 30%" },
  { id: "gta6-arte", src: gta6Arte, label: "Arte", position: "50% 30%" },
  { id: "gta6", src: gta6, label: "Logo", position: "50% 40%" },
  { id: "classico", src: gtaSplash, label: "Clássico", position: "70% 30%" },
];

const KEY = "shieldsix.banner";
const listeners = new Set<() => void>();

function current(): Banner {
  let id: string | null = null;
  try { id = localStorage.getItem(KEY); } catch { /* storage off: default banner */ }
  return BANNERS.find((b) => b.id === id) ?? BANNERS[0];
}

export function setBanner(id: string) {
  try { localStorage.setItem(KEY, id); } catch { /* storage off: choice lasts this run only */ }
  listeners.forEach((l) => l());
}

export function useBanner(): Banner {
  return useSyncExternalStore(
    (l) => { listeners.add(l); return () => listeners.delete(l); },
    current,
  );
}
