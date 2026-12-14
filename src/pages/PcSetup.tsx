import { useCallback, useEffect, useState } from "react";
import { BellOff, Download, RefreshCw, Undo2 } from "lucide-react";
import { api, type HeapMb, type Lang, type PcChange, type PcFixResult, type PcRow, type PcSetup as PcSetupData, type PcStatus } from "../api";
import { Badge, type BadgeKind } from "../components/Badge";
import { Modal } from "../components/Modal";
import { PageHead, Pane } from "../components/Panel";
import { Skeleton, Spinner } from "../components/Skeleton";
import { Tooltip } from "../components/Tooltip";
import { tpl, useI18n } from "../i18n";
import { RecBadge } from "../components/RecBadge";
import { RuntimesPane } from "../components/RuntimesPane";
import { DefenderPane } from "../components/DefenderPane";
import { heapRec } from "../lib/recommend";
import { recText } from "../lib/recText";
import { resultToast } from "../lib/result";
import { useStore } from "../state/store";
import "../styles/pcsetup.css";

// PC Setup: diagnostico. Nada muda no PC sem um clique e uma confirmacao que diz exatamente o que
// muda: heap da NVIDIA (o mesmo set_heap da tela Tecnologias), placa de alto desempenho (HKCU),
// HAGS e paginacao (HKLM, pedem administrador e reinicio). Cada correcao guarda o valor antigo e
// tem "Desfazer". Overlays so recebem conselho: o launcher nunca fecha programas.
// Os textos ficam aqui (PT e EN), por linha e codigo de estado que o backend devolve.

type Txt = { title: string; help: string; codes: Record<string, string> };
type PageTxt = {
  title: string; sub: string; toLook: string; allGood: string; recheck: string; checking: string; rows: string;
  status: Record<PcStatus, string>; heapBtn: string; heapTitle: string; heapLead: string; heapNote: string; heapDone: string;
  adminNote: string; lineHome: string; row: Record<PcRow["id"], Txt>;
  fixBtn: Record<FixId, string>; fixTitle: Record<FixId, string>; fixLead: Record<FixId, string>;
  driverGet: string; driverQuiet: string;
  undoBtn: string; undoTitle: string; undoLead: string; keyL: string; nameL: string; fromL: string; toL: string; absent: string; empty: string;
  rebootNote: string; noRebootNote: string; pendingReboot: string; folderPaths: string; uacNote: string; results: Record<string, string>;
};
type FixId = "gpu_pref" | "hags" | "pagefile";
const FIX_IDS: readonly string[] = ["gpu_pref", "hags", "pagefile"];

const PT: PageTxt = {
  title: "PC Setup",
  sub: "Confere o que mais causa travamento e queda de desempenho no jogo. Nada muda sem você clicar e confirmar, e cada mudança tem \"Desfazer\".",
  toLook: "{n} para olhar", allGood: "Tudo certo", recheck: "Verificar de novo", checking: "Verificando", rows: "Verificações",
  status: { ok: "ok", warn: "aviso", error: "erro", info: "info" },
  heapBtn: "Aplicar {mb} MB", heapTitle: "Aumentar o heap de shader da NVIDIA",
  heapLead: "O ShieldSix grava {mb} MB no perfil do jogo no driver NVIDIA, como administrador (o Windows pede permissão).",
  heapNote: "Vale na próxima vez que o jogo abrir. Feche o jogo antes.", heapDone: "Heap de shader",
  adminNote: "pede administrador", lineHome: "PC Setup: {n} para olhar",
  fixBtn: { gpu_pref: "Usar alto desempenho", hags: "Ligar HAGS", pagefile: "Deixar gerenciado pelo sistema" },
  fixTitle: { gpu_pref: "Placa de alto desempenho para o jogo", hags: "Ligar o agendamento de GPU acelerado por hardware", pagefile: "Arquivo de paginação gerenciado pelo sistema" },
  fixLead: {
    gpu_pref: "Grava a preferência de placa do Windows para o jogo (a mesma de Configurações > Sistema > Tela > Gráficos). Só do seu usuário, sem administrador. Vale na próxima vez que o jogo abrir.",
    hags: "Grava HwSchMode = 2 no registro do Windows (a mesma chave de Configurações > Sistema > Tela > Gráficos). O Windows pede administrador.",
    pagefile: "Grava o arquivo de paginação como \"gerenciado pelo sistema em todas as unidades\" (o padrão do Windows). O Windows pede administrador.",
  },
  driverGet: "Baixar o driver", driverQuiet: "Não avisar para este driver",
  undoBtn: "Desfazer", undoTitle: "Desfazer a mudança do launcher", undoLead: "Devolve o valor que estava antes da mudança feita pelo launcher.",
  keyL: "Chave", nameL: "Valor", fromL: "Agora", toL: "Fica", absent: "(não existe)", empty: "(vazio)",
  rebootNote: "Só vale depois de reiniciar o Windows.", noRebootNote: "O valor antigo fica guardado: \"Desfazer\" volta para ele.",
  pendingReboot: "Mudado pelo launcher: reinicie o Windows para valer.", folderPaths: "Build em {larp}; jogo em {game}.", uacNote: "pede administrador e reinício",
  results: {
    done: "Feito.", already: "Já estava assim.", cancelled: "Cancelado: o Windows não deu permissão de administrador.", failed: "Não deu certo",
    nothing: "Não há mudança guardada para desfazer.", unsupported: "Este valor não pode ser mudado pelo launcher.", no_larp: "Escolha a pasta do jogo antes.",
    reboot: "Reinicie o Windows para valer.",
  },
  row: {
    gpu: { title: "Placa de vídeo", help: "A placa que o jogo usa e a memória de vídeo dela. Com menos de 8 GB o jogo fica no limite; placa integrada (que divide a memória do PC) roda o jogo muito devagar.", codes: {
      ok: "{name} · {vram_gb} GB de VRAM.", low_vram: "{name} · {vram_gb} GB de VRAM: menos de 8 GB. Use o Series S e texturas mais baixas.",
      integrated: "{name}: placa integrada. O jogo roda muito devagar nela; sem geração de quadros.", none: "Nenhuma placa de vídeo reconhecida (driver básico da Microsoft, área de trabalho remota ou máquina virtual).",
      spoofed: "{name}: na última abertura o jogo viu outra placa ({seen}), por causa do OptiScaler. O ShieldSix desliga esse disfarce quando você clica em Jogar.",
      spoofed_other: "{name}: na última abertura o jogo viu outra placa ({seen}). Um programa na pasta do jogo faz a sua placa passar por outra (o OptiScaler faz isso quando o disfarce está ligado nas opções dele). Veja Tecnologias.",
    } },
    driver: { title: "Driver da placa", help: "Versão do driver de vídeo. Na NVIDIA, o DLSS e a geração de quadros que vêm com o jogo pedem o driver {min} ou mais novo (o mesmo mínimo que o kit usa). Na AMD e na Intel, um driver com mais de 6 meses ganha um aviso: driver antigo causa fechamentos e texturas pretas.", codes: {
      ok: "NVIDIA {version}.", old: "NVIDIA {version}: anterior ao {min}. Atualize pelo app NVIDIA ou pelo site da NVIDIA.",
      other: "Versão {version}.", unknown: "Não deu para ler a versão do driver.",
      old_date: "Versão {version}, de {date} (cerca de {months} meses). Driver antigo causa fechamentos e texturas pretas: baixe o mais novo no site da fabricante.",
      old_date_quiet: "Versão {version}, de {date}. Aviso de driver antigo dispensado para esta versão.",
    } },
    pagefile: { title: "Arquivo de paginação", help: "Memória extra no disco que o Windows usa quando a RAM acaba. O preparo dos shaders e o jogo podem fechar sozinhos sem ela. O ideal é deixar \"gerenciado pelo sistema\".", codes: {
      managed: "Gerenciado pelo sistema.", custom: "Tamanho fixo, até {max_gb} GB.",
      small: "Tamanho fixo e pequeno (até {max_gb} GB). Deixe gerenciado pelo sistema.", off: "Desligado. O jogo precisa dele: fechamentos sozinho são prováveis.",
      unknown: "Não deu para ler.",
    } },
    heap: { title: "Heap de shader da NVIDIA", help: "O driver da NVIDIA guarda os shaders num espaço de 512 MB por padrão. No jogo isso pode fechar o jogo com erro da placa de vídeo. O perfil \"Larp (shader heap)\" sobe para 1024 MB (placas até 10 GB) ou 2048 MB (12 GB ou mais).", codes: {
      ok: "{mb} MB para o jogo.", low: "{mb} MB: pouco. Recomendado {rec} MB.",
      default: "No padrão do driver (512 MB). Recomendado {rec} MB.", unknown: "Não deu para ler (o driver NVIDIA não respondeu à consulta).",
      no_larp: "Escolha a pasta do jogo para conferir.",
    } },
    gpu_pref: { title: "Placa de alto desempenho para o jogo", help: "Este PC tem mais de uma placa de vídeo. Sem a preferência \"Alto desempenho\" nas Configurações de gráficos do Windows, o jogo pode abrir na integrada (muito lento ou fechando sozinho).", codes: {
      ok: "Alto desempenho.", not_set: "Não definida ({adapters} placas neste PC). Em Configurações > Sistema > Tela > Gráficos, escolha Alto desempenho para o jogo.",
    } },
    hags: { title: "Agendamento de GPU acelerado por hardware", help: "Opção do Windows (HAGS). A geração de quadros do DLSS só funciona com ela ligada. Fica em Configurações > Sistema > Tela > Gráficos; vale depois de reiniciar.", codes: {
      on: "Ligado.", off: "Desligado: a geração de quadros do DLSS não roda sem ele.", off_other: "Desligado. Só faz falta para a geração de quadros do DLSS (NVIDIA).",
    } },
    overlays: { title: "Overlays em execução", help: "Overlays que desenham por cima do jogo (RivaTuner, MSI Afterburner) podem quebrar a geração de quadros ou custar FPS. O launcher nunca fecha programas: feche você, se precisar.", codes: {
      none: "Nenhum overlay conhecido aberto.", running: "{names} aberto e o perfil usa geração de quadros: pode quebrar a geração de quadros. Feche se tiver problema.",
      running_no_fg: "{names} aberto. O perfil em uso não tem geração de quadros, então não atrapalha agora.",
      running_unknown: "{names} aberto. Se usar geração de quadros e tiver problema, feche.",
    } },
    remappers: { title: "Remapeadores de controle", help: "Programas que remapeiam o controle (DS4Windows, DSX, reWASD, x360ce, JoyToKey, AntiMicroX) podem trocar gatilhos e bumpers ou mandar cada botão duas vezes. O jogo já lê Xbox, PlayStation e a maioria dos controles. O launcher nunca fecha programas: feche você, se precisar.", codes: {
      running: "{names} aberto: pode trocar ou duplicar botões. Feche enquanto joga se o controle se comportar estranho.",
    } },
    memory: { title: "Memória e disco", help: "RAM do PC e espaço livre no disco da pasta do jogo, onde fica o cache de shaders (pasta cache). Deixe pelo menos 20 GB livres.", codes: {
      ok: "{ram_gb} GB de RAM ({ram_free_gb} GB livres agora). {disk_free_gb} GB livres no disco {drive}.",
      ram_low: "{ram_gb} GB de RAM: o ideal é 16 GB ou mais. Feche outros programas e deixe a paginação gerenciada pelo sistema.",
      disk_low: "Só {disk_free_gb} GB livres no disco {drive} (cache de shaders). Deixe pelo menos 20 GB.",
      disk_critical: "Quase sem espaço: {disk_free_gb} GB livres no disco {drive}. O cache de shaders pode falhar.",
    } },
    folders: { title: "Pastas da build e do jogo", help: "A pasta da build do ShieldSix e a pasta da sua cópia do jogo que ela usa (com o game_scarlett_master.exe). Troque em Sobre.", codes: {
      ok: "As duas pastas estão certas.", larp_none: "Pasta do jogo não escolhida. Escolha em Sobre.",
      larp_gone: "A pasta do jogo escolhida está incompleta. Reinstale o ShieldSix.",
      game_none: "Pasta do jogo não configurada (game-dir.txt). Escolha em Sobre.",
      game_bad: "A pasta do jogo ({game}) não tem o game_scarlett_master.exe. Escolha de novo em Sobre.",
      game_exe_cloud: "O game_scarlett_master.exe em {game} está só na nuvem (OneDrive, arquivo sob demanda). Marque a pasta como \"Sempre manter neste dispositivo\" ou copie o jogo para fora do OneDrive.",
      game_exe_small: "O game_scarlett_master.exe em {game} tem menos de 1 MB: não é o programa do jogo. Copie o dump do jogo de novo.",
      game_files: "Faltam arquivos do jogo em {game}: {missing}. O jogo para na abertura sem eles: copie o dump de novo.",
      game_exe_unreadable: "A pasta {game} não tem uma cópia do jogo que o ShieldSix consegue abrir. Escolha a pasta da sua cópia do jogo em Sobre.",
      game_bracket: "O caminho {game} tem [ ou ]: o jogo não abre assim. Renomeie a pasta (sem colchetes) e escolha de novo em Sobre.",
    } },
  },
};

const EN: PageTxt = {
  title: "PC Setup",
  sub: "Checks what most often causes crashes and slowdowns in the game. Nothing changes unless you click and confirm, and each change can be undone.",
  toLook: "{n} to look at", allGood: "All good", recheck: "Check again", checking: "Checking", rows: "Checks",
  status: { ok: "ok", warn: "warning", error: "error", info: "info" },
  heapBtn: "Apply {mb} MB", heapTitle: "Raise NVIDIA's shader heap",
  heapLead: "ShieldSix writes {mb} MB to the game's profile in the NVIDIA driver, as administrator (Windows asks for permission).",
  heapNote: "Applies the next time the game starts. Close the game first.", heapDone: "Shader heap",
  adminNote: "asks for administrator", lineHome: "PC Setup: {n} to look at",
  fixBtn: { gpu_pref: "Use high performance", hags: "Turn HAGS on", pagefile: "Set to system managed" },
  fixTitle: { gpu_pref: "High performance GPU for the game", hags: "Turn on hardware-accelerated GPU scheduling", pagefile: "System managed paging file" },
  fixLead: {
    gpu_pref: "Writes Windows' GPU preference for the game (the same as Settings > System > Display > Graphics). Your user only, no administrator. Applies the next time the game starts.",
    hags: "Writes HwSchMode = 2 in the Windows registry (the same key as Settings > System > Display > Graphics). Windows asks for administrator.",
    pagefile: "Sets the paging file to \"system managed on all drives\" (Windows' default). Windows asks for administrator.",
  },
  driverGet: "Get the driver", driverQuiet: "Don't warn for this driver",
  undoBtn: "Undo", undoTitle: "Undo the launcher's change", undoLead: "Puts back the value that was there before the launcher's change.",
  keyL: "Key", nameL: "Value", fromL: "Now", toL: "Becomes", absent: "(does not exist)", empty: "(empty)",
  rebootNote: "Only applies after restarting Windows.", noRebootNote: "The old value is kept: \"Undo\" goes back to it.",
  pendingReboot: "Changed by the launcher: restart Windows for it to apply.", folderPaths: "Build in {larp}; game in {game}.", uacNote: "asks for administrator and a restart",
  results: {
    done: "Done.", already: "Already like that.", cancelled: "Cancelled: Windows did not give administrator permission.", failed: "It did not work",
    nothing: "No kept change to undo.", unsupported: "The launcher cannot change this value.", no_larp: "Choose the game folder first.",
    reboot: "Restart Windows for it to apply.",
  },
  row: {
    gpu: { title: "Graphics card", help: "The card the game uses and its video memory. Under 8 GB the game is at the limit; an integrated card (sharing the PC's memory) runs the game very slowly.", codes: {
      ok: "{name} · {vram_gb} GB VRAM.", low_vram: "{name} · {vram_gb} GB VRAM: under 8 GB. Use Series S and lower textures.",
      integrated: "{name}: integrated graphics. The game runs very slowly on it; no frame generation.", none: "No graphics card recognised (Microsoft basic display driver, remote desktop or a virtual machine).",
      spoofed: "{name}: at the last start the game saw another card ({seen}), because of OptiScaler. ShieldSix turns that disguise off when you click Play.",
      spoofed_other: "{name}: at the last start the game saw another card ({seen}). A program in the game folder passes your card off as another (OptiScaler does that when its disguise is on in its own options). See Technologies.",
    } },
    driver: { title: "Graphics driver", help: "The video driver version. On NVIDIA, the DLSS and frame generation that come with the game need driver {min} or newer (the same minimum the kit uses). On AMD and Intel, a driver older than 6 months gets a warning: old drivers cause closes and black textures.", codes: {
      ok: "NVIDIA {version}.", old: "NVIDIA {version}: older than {min}. Update through the NVIDIA app or NVIDIA's site.",
      other: "Version {version}.", unknown: "Could not read the driver version.",
      old_date: "Version {version}, from {date} (about {months} months). Old drivers cause closes and black textures: get the newest from the maker's site.",
      old_date_quiet: "Version {version}, from {date}. Old driver warning dismissed for this version.",
    } },
    pagefile: { title: "Paging file", help: "Extra memory on disk Windows uses when RAM runs out. Shader preparation and the game can close by themselves without it. Best left \"system managed\".", codes: {
      managed: "System managed.", custom: "Fixed size, up to {max_gb} GB.",
      small: "Fixed and small (up to {max_gb} GB). Set it to system managed.", off: "Turned off. The game needs it: crashes are likely.",
      unknown: "Could not be read.",
    } },
    heap: { title: "NVIDIA shader heap", help: "NVIDIA's driver keeps shaders in a 512 MB space by default. In the game that can close it with a graphics card error. The \"Larp (shader heap)\" profile raises it to 1024 MB (cards up to 10 GB) or 2048 MB (12 GB or more).", codes: {
      ok: "{mb} MB for the game.", low: "{mb} MB: too little. Recommended {rec} MB.",
      default: "At the driver's default (512 MB). Recommended {rec} MB.", unknown: "Could not be read (the NVIDIA driver did not answer the query).",
      no_larp: "Choose the game folder to check it.",
    } },
    gpu_pref: { title: "High performance GPU for the game", help: "This PC has more than one graphics card. Without the \"High performance\" preference in Windows graphics settings the game may start on the integrated one (very slow, or closing by itself).", codes: {
      ok: "High performance.", not_set: "Not set ({adapters} cards in this PC). In Settings > System > Display > Graphics, choose High performance for the game.",
    } },
    hags: { title: "Hardware-accelerated GPU scheduling", help: "A Windows option (HAGS). DLSS frame generation only works with it on. It is in Settings > System > Display > Graphics; applies after a restart.", codes: {
      on: "On.", off: "Off: DLSS frame generation cannot run without it.", off_other: "Off. Only DLSS frame generation (NVIDIA) needs it.",
    } },
    overlays: { title: "Running overlays", help: "Overlays drawn over the game (RivaTuner, MSI Afterburner) can break frame generation or cost FPS. The launcher never closes programs: close them yourself if needed.", codes: {
      none: "No known overlay open.", running: "{names} open and the profile uses frame generation: it can break frame generation. Close it if you have problems.",
      running_no_fg: "{names} open. The profile in use has no frame generation, so it is not in the way now.",
      running_unknown: "{names} open. If you use frame generation and have problems, close it.",
    } },
    remappers: { title: "Controller remappers", help: "Programs that remap controllers (DS4Windows, DSX, reWASD, x360ce, JoyToKey, AntiMicroX) can swap triggers and bumpers or send each button twice. The game reads Xbox, PlayStation and most pads itself. The launcher never closes programs: close them yourself if needed.", codes: {
      running: "{names} running: it can swap or double buttons. Close it while playing if the controller acts odd.",
    } },
    memory: { title: "Memory and disk", help: "The PC's RAM and free space on the game folder's drive, where the shader cache lives (cache folder). Keep at least 20 GB free.", codes: {
      ok: "{ram_gb} GB RAM ({ram_free_gb} GB free now). {disk_free_gb} GB free on drive {drive}.",
      ram_low: "{ram_gb} GB RAM: 16 GB or more is best. Close other programs and keep the paging file system managed.",
      disk_low: "Only {disk_free_gb} GB free on drive {drive} (shader cache). Keep at least 20 GB.",
      disk_critical: "Almost full: {disk_free_gb} GB free on drive {drive}. The shader cache can fail.",
    } },
    folders: { title: "Build and game folders", help: "The ShieldSix build folder and the folder of your copy of the game it uses (with game_scarlett_master.exe). Change them in About.", codes: {
      ok: "Both folders are fine.", larp_none: "No game folder chosen. Choose it in About.",
      larp_gone: "The chosen game folder is incomplete. Reinstall ShieldSix.",
      game_none: "Game folder not set (game-dir.txt). Choose it in About.",
      game_bad: "The game folder ({game}) has no game_scarlett_master.exe. Choose it again in About.",
      game_exe_cloud: "game_scarlett_master.exe in {game} is only in the cloud (OneDrive files on demand). Set the folder to \"Always keep on this device\" or copy the game out of OneDrive.",
      game_exe_small: "game_scarlett_master.exe in {game} is under 1 MB: it is not the game's program. Copy the game dump again.",
      game_files: "Game files missing in {game}: {missing}. The game stops at start without them: copy the dump again.",
      game_exe_unreadable: "The folder {game} has no copy of the game ShieldSix can open. Choose the folder of your copy of the game in About.",
      game_bracket: "The path {game} has [ or ]: the game does not start like that. Rename the folder (no brackets) and choose it again in About.",
    } },
  },
};

export const PC_TXT: Record<Lang, PageTxt> = { pt: PT, en: EN };
const BADGE: Record<PcStatus, BadgeKind> = { ok: "ok", warn: "warn", error: "bad", info: "muted" };

/** Texto da linha: o do codigo, com os valores; codigo desconhecido cai no status. */
export function rowText(r: PcRow, lang: Lang): string {
  const tx = PC_TXT[lang].row[r.id];
  const s = tx?.codes[r.code];
  if (!s) return PC_TXT[lang].status[r.status];
  // a placa disfarcada leva junto o aviso da propria placa (integrada, pouca VRAM)
  const also = r.data.also ? tx.codes[r.data.also] : undefined;
  // valor ausente nao mostra a chave crua
  const tail = also ? tpl(also.replace(/^\{name\}\s*[:·]\s*/, ""), r.data) : "";
  return [tpl(s, r.data), tail.charAt(0).toUpperCase() + tail.slice(1)].filter(Boolean).join(" ").replace(/\{\w+\}/g, "?");
}

/** Leitura compartilhada (Inicio e pagina): uma por vez, guardada 60 s. */
let cached: { at: number; data: PcSetupData } | null = null;
let inflight: Promise<PcSetupData> | null = null;
async function loadPc(force: boolean): Promise<PcSetupData> {
  if (!force && cached && Date.now() - cached.at < 60_000) return cached.data;
  // forcado (depois de uma correcao): uma leitura que comecou antes dela traria o estado velho; espera e le de novo
  if (force && inflight) {
    const prev = inflight;
    await prev.catch(() => undefined);
    // outra leitura forcada ja comecou depois desta: serve
    return inflight ?? loadPc(true);
  }
  if (!inflight) {
    inflight = api.pcsetupStatus().then((data) => { cached = { at: Date.now(), data }; return data; }).finally(() => { inflight = null; });
  }
  return inflight;
}

/** Linha pequena do Inicio: "PC Setup: N para olhar" (nada quando esta tudo certo). */
export function PcSetupLine() {
  const { lang } = useI18n();
  const { setTab } = useStore();
  const [n, setN] = useState<number | null>(null);
  useEffect(() => {
    let live = true;
    loadPc(false).then((d) => { if (live) setN(d.issues); }).catch(() => { /* erro ja foi para o toast */ });
    return () => { live = false; };
  }, []);
  if (!n) return null;
  return (
    <button type="button" className="play-status play-in link warn" onClick={() => setTab("pcsetup")}>
      {tpl(PC_TXT[lang].lineHome, { n })}
    </button>
  );
}

export function PcSetup() {
  const { lang, t } = useI18n();
  const { kit, info, game, track, kitBusy, toast, refreshKit, setHeapPending } = useStore();
  const tx = PC_TXT[lang];
  const [data, setData] = useState<PcSetupData | null>(null);
  const [loading, setLoading] = useState(false);
  const [heapAsk, setHeapAsk] = useState<HeapMb | null>(null);
  const [busy, setBusy] = useState(false);
  // correcao ou desfazer pedindo confirmacao (a linha traz o antes e o depois)
  const [ask, setAsk] = useState<{ undo: boolean; row: PcRow } | null>(null);

  const load = useCallback(async (force: boolean) => {
    setLoading(true);
    try { setData(await loadPc(force)); } catch { /* toast */ }
    setLoading(false);
  }, []);
  useEffect(() => { void load(false); }, [load]);

  // o kit sabe o heap recomendado melhor (le a placa e o play.log); o backend calcula pela VRAM
  const recHeap = (kit?.recommended_heap_mb ?? data?.recommended_heap_mb ?? 2048) === 1024 ? 1024 : 2048;
  // o selo so quando o kit calculou para esta placa (nunca o 2048 de reserva)
  const hRec = heapRec(kit, info, recText(lang));

  const applyHeap = async (mb: HeapMb) => {
    setBusy(true);
    const r = await track(() => api.setHeap(mb));
    setBusy(false);
    setHeapAsk(null);
    if (r) {
      if (r.ok) setHeapPending(mb);
      const m = resultToast(r, t, tx.heapDone, `${mb} MB`);
      toast(m.text, m.kind);
      await Promise.all([refreshKit(), load(true)]);
    }
  };

  const runFix = async (undo: boolean, r: PcRow) => {
    setBusy(true);
    const res = await track<PcFixResult>(() => (undo ? api.pcsetupUndo(r.id) : api.pcsetupFix(r.id)));
    setBusy(false);
    setAsk(null);
    if (res) {
      const head = undo ? tx.undoBtn : tx.fixBtn[r.id as FixId];
      const msg = tx.results[res.code] ?? tx.results.failed ?? res.code;
      // o detalhe cru do backend (caminho, erro do Windows em ingles) fica fora: o codigo ja diz o que houve
      const text = `${head}: ${msg}${res.ok && res.reboot ? ` ${tx.results.reboot}` : ""}`;
      toast(text, res.ok ? (res.reboot ? "warn" : "ok") : res.code === "cancelled" ? "warn" : "error");
      await load(true);
    }
  };
  const val = (v: string | null) => (v === null ? tx.absent : v === "" ? tx.empty : v);
  const changeTable = (c: PcChange) => (
    <dl className="pcs-chg">
      <dt>{tx.keyL}</dt><dd>{c.key}</dd>
      <dt>{tx.nameL}</dt><dd>{c.name}</dd>
      <dt>{tx.fromL}</dt><dd>{val(c.from)}</dd>
      <dt>{tx.toL}</dt><dd><b>{val(c.to)}</b></dd>
    </dl>
  );

  const issues = data?.issues ?? 0;
  return (
    <div className="stack">
      <PageHead title={tx.title} sub={tx.sub} actions={<>
        {data && <Badge kind={issues ? "warn" : "ok"}>{issues ? tpl(tx.toLook, { n: issues }) : tx.allGood}</Badge>}
        <button type="button" className="btn sub sm" disabled={loading} onClick={() => void load(true)}>
          {loading ? <Spinner /> : <RefreshCw size={14} aria-hidden />} {loading ? tx.checking : tx.recheck}
        </button>
      </>} />
      <Pane label={tx.rows}>
        {!data ? (
          <div className="pcs-list">{[0, 1, 2, 3, 4, 5].map((i) => <Skeleton key={i} h={44} />)}</div>
        ) : (
          <ul className="pcs-list" aria-busy={loading}>
            {data.rows.map((r) => {
              const rt = tx.row[r.id];
              return (
                <li key={r.id} className={`pcs-row pcs-${r.status}`}>
                  <Badge kind={BADGE[r.status]}>{tx.status[r.status]}</Badge>
                  <div className="pcs-t">
                    <b>{rt?.title ?? r.id}{rt && <Tooltip text={tpl(rt.help, { min: r.data.min ?? "572.00" })} />}</b>
                    <span>{rowText(r, lang)}{r.id === "folders" && r.code === "ok" && <Tooltip text={tpl(tx.folderPaths, r.data).replace(/\{\w+\}/g, "?")} />}</span>
                    {r.pending_reboot && <span className="pcs-reboot">{tx.pendingReboot}</span>}
                  </div>
                  {(FIX_IDS.includes(r.id) && (r.fix || r.undo)) && (
                    <div className="pcs-act">
                      <div className="pcs-btns">
                        {r.fix && r.change && (
                          <button type="button" className="btn sub sm" disabled={busy} onClick={() => setAsk({ undo: false, row: r })}>{tx.fixBtn[r.id as FixId]}</button>
                        )}
                        {r.undo && (
                          <button type="button" className="btn sub sm" disabled={busy} onClick={() => setAsk({ undo: true, row: r })}>
                            <Undo2 size={13} aria-hidden /> {tx.undoBtn}
                          </button>
                        )}
                      </div>
                      {r.fix && r.admin && <span className="pcs-admin">{r.reboot ? tx.uacNote : tx.adminNote}</span>}
                    </div>
                  )}
                  {r.id === "driver" && r.code === "old_date" && (
                    <div className="pcs-act">
                      <div className="pcs-btns">
                        {r.data.page && <button type="button" className="btn sub sm" onClick={() => void track(() => api.openUrl(r.data.page))}><Download size={13} aria-hidden /> {tx.driverGet}</button>}
                        {r.data.key && (
                          <button type="button" className="btn sub sm" disabled={busy} onClick={() => void (async () => { if (await track(() => api.driverQuiet(r.data.key))) await load(true); })()}>
                            <BellOff size={13} aria-hidden /> {tx.driverQuiet}
                          </button>
                        )}
                      </div>
                    </div>
                  )}
                  {r.fix === "heap" && (
                    <div className="pcs-act">
                      <button type="button" className="btn sub sm" disabled={busy || kitBusy || game.running} onClick={() => setHeapAsk(recHeap)}>
                        {tpl(tx.heapBtn, { mb: recHeap })}
                      </button>
                      {hRec.v === recHeap && <RecBadge why={hRec.why} />}
                      {r.admin && <span className="pcs-admin">{tx.adminNote}</span>}
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </Pane>
      <RuntimesPane />
      <DefenderPane folder={data?.rows.find((r) => r.id === "folders")?.data.larp} />
      {ask && (ask.undo ? ask.row.undo : ask.row.change) && (
        <Modal title={ask.undo ? tx.undoTitle : tx.fixTitle[ask.row.id as FixId]} tone={ask.row.admin || ask.undo ? "warn" : "normal"}
          onClose={() => { if (!busy) setAsk(null); }} onConfirm={() => void runFix(ask.undo, ask.row)} busy={busy}
          confirmLabel={ask.undo ? tx.undoBtn : tx.fixBtn[ask.row.id as FixId]}>
          <p className="sub">{ask.undo ? tx.undoLead : tx.fixLead[ask.row.id as FixId]}</p>
          {changeTable((ask.undo ? ask.row.undo : ask.row.change)!)}
          <p className="sub small">{(ask.row.reboot || ask.row.id !== "gpu_pref") ? tx.rebootNote : ""} {!ask.undo && tx.noRebootNote}</p>
        </Modal>
      )}
      {heapAsk && (
        <Modal title={tx.heapTitle} onClose={() => { if (!busy) setHeapAsk(null); }} onConfirm={() => void applyHeap(heapAsk)} busy={busy}
          confirmLabel={tpl(tx.heapBtn, { mb: heapAsk })}>
          <p className="sub">{tpl(tx.heapLead, { mb: heapAsk })}</p>
          <p className="sub small">{tx.heapNote}</p>
          {game.running && <p className="warn small">{t.common.gameOpenBlocked}</p>}
        </Modal>
      )}
    </div>
  );
}
