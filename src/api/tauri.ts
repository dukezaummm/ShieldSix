import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open, save } from "@tauri-apps/plugin-dialog";
import type { Args, Backend, CommandName, EventMap, EventName, ExportExt, Ret } from "./types";

/** Backend real: invoke/listen do Tauri, dialogo pelo plugin dialog. */
export const tauriBackend: Backend = {
  kind: "tauri",
  call<K extends CommandName>(cmd: K, args: Args<K>): Promise<Ret<K>> {
    return invoke<Ret<K>>(cmd, args);
  },
  async listen<E extends EventName>(name: E, cb: (payload: EventMap[E]) => void) {
    const un = await listen<EventMap[E]>(name, (e) => cb(e.payload));
    return () => un();
  },
  async pickFolder(title: string) {
    const dir = await open({ directory: true, multiple: false, title });
    return typeof dir === "string" ? dir : null;
  },
  async pickFile(title: string, filterName: string, extensions: string[]) {
    const f = await open({ directory: false, multiple: false, title, filters: [{ name: filterName, extensions }] });
    return typeof f === "string" ? f : null;
  },
  async pickSave(title: string, defaultPath: string, ext: ExportExt) {
    const p = await save({ title, defaultPath, filters: [{ name: ext === "md" ? "Markdown" : ext === "log" ? "Log" : "PDF", extensions: [ext] }] });
    return typeof p === "string" ? p : null;
  },
};
