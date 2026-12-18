// Textos do selo "Recomendado", da linha Intel XeSS 2x e do dialogo "Aplicar recomendados".
// Ficam aqui (e nao no i18n compartilhado) para nao disputar o pt.ts/en.ts com outras frentes.
import type { Lang } from "../api/types";

export type RecTxt = {
  badge: string;
  /** "recomendado para {gpu}: {why}" */
  forPc: string; thisPc: string;
  why: {
    profRtx: string; profRtxOffer: string; profOther: string; profIgpu: string; profKit: string;
    consoleS: string; consoleX: string;
    streamDefault: string; stream3000: string; stream2500: string; stream2000: string; streamUnknown: string;
    /** Radeon de ate 12 GB aberta como Series X: 3000 MB. */
    streamAmdX: string;
    heap1024: string; heap2048: string;
  };
  x: {
    name: string; title: string;
    install: string; activate: string; inUse: string; off: string; turnOff: string;
    stNotInstalled: string; stInstalled: string; stActive: string; stFirstRun: string; stVersion: string; stUnsupported: string;
    altHint: string; homeLine: string; homeGo: string;
    undoTitle: string; undoBack: string; undoExe: string; undoKit: string;
    dllTitle: string; dllOrigin: string; dllSigner: string; noDlls: string;
    offTitle: string; offLead: string; offFallback: string;
    gameOpen: string; busy: string;
  };
  a: {
    btn: string; title: string; lead: string; none: string; noneLead: string;
    colWhat: string; colNow: string; colNext: string;
    profile: string; console: string; stream: string; heap: string; world: string; worldNote: string;
    picNote: string; picWhy: Record<string, string>; picVal: Record<string, string>;
    lower: string; consoleLower: string; nativeNote: string; heapNote: string; profileNote: string;
    apply: string; applying: string; done: string; doneFail: string; gameOpen: string; safety: string; unknown: string; noProfile: string;
    big: string; tweakOff: string; quality: string; qualityNote: string; undo: string; undoTitle: string; undoLead: string; undoApply: string; undone: string; undoPart: string; undoSkip: string; applyFail: string;
    colPrev: string; hwLine: string; rebarOn: string; fgOff: string;
    hw: Record<string, string>; q: Record<string, string>;
  };
};

const PT: RecTxt = {
  badge: "Recomendado",
  forPc: "Recomendado para {gpu}: {why}",
  thisPc: "este PC",
  why: {
    profRtx: "na RTX o kit escolhe nesta ordem o primeiro que esta instalação roda: 7 (tudo Intel nativo), 5, 8, 2, 1.",
    profRtxOffer: "a build do ShieldSix serve para esta pasta do jogo: instala e ativa o perfil 7 num clique (o kit põe o 7 primeiro na RTX).",
    profOther: "fora da RTX o kit recomenda FSR com geração de quadros do FSR, que a placa roda sozinha.",
    profIgpu: "em gráficos integrados o kit recomenda o mais leve, sem geração de quadros.",
    profKit: "é o perfil que o kit recomenda para esta placa.",
    consoleS: "abaixo de 16 GB o guia oficial pede Series S: o Series X pode fechar o jogo por falta de memória de vídeo.",
    consoleX: "16 GB ou mais: o Series X cabe, pelo guia oficial.",
    streamDefault: "O jogo mede a placa sozinho: de 10 GB para cima não corta nada, abaixo disso usa um terço da memória. Um número fixo só deixaria as texturas borradas.",
    stream3000: "10 GB: o guia oficial pede um orçamento da linha de 12 GB (3000 MB).",
    stream2500: "8 GB: o número do README oficial para placas de 8 a 12 GB.",
    stream2000: "abaixo de 8 GB: a menor escolha (um terço da memória da placa).",
    streamUnknown: "memória da placa não lida: fica o padrão do jogo.",
    streamAmdX: "Radeon de até 12 GB aberta como Series X: o jogo reserva 6236 MB para texturas, a memória de vídeo enche, os menus e o mapa fecham sozinhos e os quadros despencam. Com 3000 MB isso não acontece.",
    heap1024: "abaixo de 11 GB o README oficial pede 1024 MB.",
    heap2048: "o padrão do README oficial (2048 MB).",
  },
  x: {
    name: "Intel XeSS 2x",
    title: "Geração de quadros Intel XeSS 2x (com XeLL)",
    install: "Instalar e ativar", activate: "Ativar", inUse: "Em uso", off: "Desligado", turnOff: "Desativar",
    stNotInstalled: "Não instalado: a build do ShieldSix e os arquivos do XeSS entram com o perfil {name}.",
    stInstalled: "Instalado, mas o perfil em uso é outro ({cur}).",
    stActive: "Ligado pelo perfil {name}.",
    stFirstRun: "Abra o jogo uma vez e feche: os perfis esperam a primeira abertura.",
    stVersion: "{reason}",
    stUnsupported: "Indisponível nesta placa: {reason}",
    altHint: "Nesta placa o recomendado é {name}.",
    homeLine: "Intel XeSS 2x: {state}",
    homeGo: "ver em Tecnologias",
    undoTitle: "Como desfazer",
    undoBack: "Desativar nesta mesma linha volta ao perfil {name}.",
    undoExe: "A build do ShieldSix fica para todos os perfis (trocar de perfil não troca o exe). Ela vem com o ShieldSix e é atualizada junto com ele.",
    undoKit: "As DLLs ficam registradas com o hash: a desinstalação só tira uma DLL enquanto o hash ainda for o registrado.",
    dllTitle: "Arquivos do XeSS (baixados da Intel, conferidos por SHA-256 e assinatura)",
    dllOrigin: "Origem: {o}",
    dllSigner: "assinada por {s}",
    noDlls: "Os arquivos do XeSS ainda não foram baixados: baixe em Arquivos de terceiros.",
    offTitle: "Desativar o Intel XeSS 2x",
    offLead: "Volta ao perfil de antes ({name}).",
    offFallback: "Nenhum perfil anterior registrado: volta ao que o kit escolhe para esta placa ({name}).",
    gameOpen: "Feche o jogo para mudar.",
    busy: "Uma ação do kit está rodando.",
  },
  a: {
    btn: "Aplicar recomendados",
    title: "Aplicar os recomendados para este PC",
    lead: "Só as linhas diferentes do recomendado. Marque o que quer mudar: cada item roda pelo fluxo dele (jogo fechado, cópia do arquivo antes), um depois do outro.",
    none: "Tudo já está no recomendado",
    noneLead: "Perfil, qualidade, console, memória de streaming e heap já estão no recomendado para este PC.",
    colWhat: "O quê", colNow: "Agora", colNext: "Sugerido",
    profile: "Perfil", console: "Console", stream: "Memória de streaming", heap: "Heap de shader (NVIDIA)", world: "Pessoas e trânsito",
    worldNote: "Densidade de pessoas e de trânsito nas configurações do jogo (Gráficos > Mundo e desempenho). Vale ao vivo; Desfazer volta o valor de antes.",
    picNote: "Opção de imagem do jogo (Gráficos). Desfazer volta o valor de antes.",
    picWhy: {
      "settings:upscaler_sharpening": "nitidez leve devolve o detalhe que o upscaler suaviza, sem o contorno claro dos níveis altos.",
      "settings:global_illumination_quality": "iluminação global baixa deixa a luz errada e ultra custa muito para quase nada de diferença.",
      "settings:rt_local_shadows": "sombras de luzes locais acima de baixa pesam em interiores e quase não mudam a imagem.",
      "settings:mirror_quality": "abaixo de 10 GB de memória de vídeo, espelhos em média liberam memória para o resto.",
      "settings:texture_detail": "com 6 ou 8 GB de memória de vídeo, texturas um ou dois níveis abaixo cabem na placa sem engasgar, como o próprio jogo recomenda.",
    },
    picVal: { off: "Desligada", low: "Baixa", medium: "Média", high: "Alta", ultra: "Ultra", default: "Padrão do jogo", full: "Completa", "1 level down": "1 nível abaixo", "2 levels down": "2 níveis abaixo" },
    lower: "Abaixa a memória de streaming: texturas e objetos distantes podem carregar mais tarde. Evita estouro de memória da placa.",
    consoleLower: "Series S streama menos que o Series X: alguns detalhes ficam mais simples, com menos risco de estouro de memória.",
    nativeNote: "Instala a build do ShieldSix (o executável anterior fica guardado) e os arquivos do XeSS com hash.",
    heapNote: "Pede administrador (UAC). Vale na próxima abertura.",
    profileNote: "Vale na próxima abertura.",
    apply: "Aplicar selecionados", applying: "Aplicando {i} de {n}: {what}",
    done: "{n} aplicados.", doneFail: "{ok} aplicados, {fail} falharam (veja o aviso de cada um).",
    gameOpen: "O jogo está aberto: feche para aplicar.",
    safety: "Nada muda sem este botão. Cada item guarda o valor anterior para voltar.",
    big: "Recomendado",
    tweakOff: "Desliga antes o ajuste desempenho do kit (Desfazer religa).",
    quality: "Qualidade do upscaler",
    qualityNote: "Vale na próxima abertura. A qualidade muda a resolução interna, não a técnica.",
    undo: "Desfazer recomendadas", undoTitle: "Voltar ao que estava antes",
    undoLead: "Volta cada item que o Recomendado mudou ao valor anterior, pelo mesmo fluxo (jogo fechado, cópia antes).",
    undoApply: "Desfazer", undone: "Recomendadas desfeitas.", undoPart: "{ok} voltaram, {fail} não deu para voltar (veja o aviso de cada um).",
    undoSkip: "Nada para desfazer: os valores já não eram os do Recomendado.", applyFail: "Não deu para aplicar:",
    colPrev: "Antes",
    hwLine: "Calculado para {gpu}: {vram} de VRAM, {ram} de RAM, {cpu} threads.", rebarOn: "Resizable BAR ligado.",
    fgOff: "Sem geração de quadros: a placa tem menos de 8 GB de VRAM.",
    hw: { rtx: "RTX: a ordem do kit, só com o que esta placa roda.", nvidia: "NVIDIA sem RTX: FSR, que a placa roda inteira.", amd: "AMD: FSR 3.1 com a geração de quadros da própria AMD (DLSS é só NVIDIA).", intel: "Intel Arc: XeSS da Intel (SR, FG e XeLL), nativo na build; sem ele, FSR.", igpu: "Placa integrada: FSR leve, sem geração de quadros.", series_x: "Series X: 15 GB ou mais de VRAM e RAM suficiente.", series_x_rebar: "Series X: 11 GB ou mais de VRAM, Resizable BAR ligado e 32 GB de RAM.", series_s_vram: "Series S: a VRAM desta placa pede o perfil mais leve.", series_s_ram: "Series S: falta RAM para o Series X.", fg_vram: "Sem geração de quadros abaixo de 8 GB de VRAM.", amd_stream: "Placa AMD com 10 GB ou mais: fica o padrão do jogo. Se o menu de pausa, o mapa ou o celular fecharem sozinhos, ponha 3000 MB na memória de streaming.", cpu_threads: "Processador com menos de 8 threads: menos pessoas e carros na rua (75%) aliviam a CPU, que é o limite nesses PCs." },
    q: { quality: "Qualidade", balanced: "Equilibrado", performance: "Desempenho", native: "Nativo", "ultra quality": "Ultra qualidade", "ultra performance": "Ultra desempenho", default: "Padrão do jogo" },
    unknown: "-", noProfile: "nenhum",
  },
};

const EN: RecTxt = {
  badge: "Recommended",
  forPc: "Recommended for {gpu}: {why}",
  thisPc: "this PC",
  why: {
    profRtx: "on an RTX the kit picks, in this order, the first one this install runs: 7 (all Intel native), 5, 8, 2, 1.",
    profRtxOffer: "the ShieldSix build fits this game folder: it installs and turns on profile 7 in one click (the kit puts 7 first on an RTX).",
    profOther: "off RTX the kit recommends FSR with FSR frame generation, which the card runs on its own.",
    profIgpu: "on integrated graphics the kit recommends the lightest one, without frame generation.",
    profKit: "it is the profile the kit recommends for this card.",
    consoleS: "under 16 GB the official guide asks for Series S: Series X can close the game for lack of video memory.",
    consoleX: "16 GB or more: Series X fits, by the official guide.",
    streamDefault: "The game measures the card by itself: from 10 GB up it cuts nothing, below that it uses a third of the memory. A fixed number would only blur the textures.",
    stream3000: "10 GB: the official guide asks for a budget from the 12 GB row (3000 MB).",
    stream2500: "8 GB: the official README figure for 8 to 12 GB cards.",
    stream2000: "under 8 GB: the lowest choice (a third of the card's memory).",
    streamUnknown: "card memory not read: the game's own stays.",
    streamAmdX: "Radeon with up to 12 GB started as Series X: the game reserves 6236 MB for textures, video memory fills up, menus and the map close by themselves and the frame rate collapses. With 3000 MB this does not happen.",
    heap1024: "under 11 GB the official README asks for 1024 MB.",
    heap2048: "the official README default (2048 MB).",
  },
  x: {
    name: "Intel XeSS 2x",
    title: "Intel XeSS 2x frame generation (with XeLL)",
    install: "Install and turn on", activate: "Turn on", inUse: "In use", off: "Off", turnOff: "Turn off",
    stNotInstalled: "Not installed: the ShieldSix build and the XeSS files go in with profile {name}.",
    stInstalled: "Installed, but another profile is in use ({cur}).",
    stActive: "On through profile {name}.",
    stFirstRun: "Start the game once and close it: profiles wait for the first start.",
    stVersion: "{reason}",
    stUnsupported: "Not available on this card: {reason}",
    altHint: "On this card the recommended one is {name}.",
    homeLine: "Intel XeSS 2x: {state}",
    homeGo: "see in Technologies",
    undoTitle: "How to undo",
    undoBack: "Turn off on this same row goes back to profile {name}.",
    undoExe: "The ShieldSix build stays for every profile (switching profiles does not swap the exe). It comes with ShieldSix and is updated together with it.",
    undoKit: "The DLLs are recorded with their hash: uninstall only takes a DLL out while its hash is still the recorded one.",
    dllTitle: "XeSS files (downloaded from Intel, checked by SHA-256 and signature)",
    dllOrigin: "Origin: {o}",
    dllSigner: "signed by {s}",
    noDlls: "The XeSS files are not downloaded yet: get them in Third-party files.",
    offTitle: "Turn off Intel XeSS 2x",
    offLead: "Goes back to the profile before ({name}).",
    offFallback: "No previous profile recorded: goes back to what the kit picks for this card ({name}).",
    gameOpen: "Close the game to change it.",
    busy: "A kit action is running.",
  },
  a: {
    btn: "Apply recommended",
    title: "Apply the recommended settings for this PC",
    lead: "Only the rows that differ from the recommendation. Tick what to change: each item runs through its own flow (game closed, a copy of the file first), one after the other.",
    none: "Everything is already as recommended",
    noneLead: "Profile, quality, console, streaming memory and heap already match the recommendation for this PC.",
    colWhat: "What", colNow: "Now", colNext: "Suggested",
    profile: "Profile", console: "Console", stream: "Streaming memory", heap: "Shader heap (NVIDIA)", world: "Crowd and traffic",
    worldNote: "Crowd and traffic density in the game's settings (Graphics > World and performance). Applies live; Undo puts the previous value back.",
    picNote: "Game picture option (Graphics). Undo puts the previous value back.",
    picWhy: {
      "settings:upscaler_sharpening": "light sharpening gives back the detail the upscaler softens, without the bright outline of the high steps.",
      "settings:global_illumination_quality": "low global illumination makes the light wrong and ultra costs a lot for almost no difference.",
      "settings:rt_local_shadows": "local light shadows above low weigh on interiors and barely change the picture.",
      "settings:mirror_quality": "under 10 GB of video memory, medium mirrors free memory for everything else.",
      "settings:texture_detail": "with 6 or 8 GB of video memory, textures one or two levels down fit on the card without stutter, as the game itself recommends.",
    },
    picVal: { off: "Off", low: "Low", medium: "Medium", high: "High", ultra: "Ultra", default: "Game default", full: "Full", "1 level down": "1 level down", "2 levels down": "2 levels down" },
    lower: "Lowers the streaming memory: textures and far objects may load later. Avoids running out of card memory.",
    consoleLower: "Series S streams less than Series X: some details get simpler, with less risk of running out of memory.",
    nativeNote: "Installs the ShieldSix build (the previous game executable is kept) and the XeSS files with hashes.",
    heapNote: "Asks for administrator (UAC). Takes effect on the next start.",
    profileNote: "Takes effect on the next start.",
    apply: "Apply selected", applying: "Applying {i} of {n}: {what}",
    done: "{n} applied.", doneFail: "{ok} applied, {fail} failed (see each notice).",
    gameOpen: "The game is open: close it to apply.",
    safety: "Nothing changes without this button. Each item keeps the previous value to go back.",
    big: "Recommended",
    tweakOff: "Turns the kit's performance tweak off first (Undo turns it back on).",
    quality: "Upscaler quality",
    qualityNote: "Takes effect on the next start. Quality changes the internal resolution, not the technique.",
    undo: "Undo recommended", undoTitle: "Go back to how it was",
    undoLead: "Puts each item Recommended changed back to its previous value, through the same flow (game closed, a copy first).",
    undoApply: "Undo", undone: "Recommended settings undone.", undoPart: "{ok} went back, {fail} could not (see each notice).",
    undoSkip: "Nothing to undo: the values were no longer the recommended ones.", applyFail: "Could not apply:",
    colPrev: "Before",
    hwLine: "Worked out for {gpu}: {vram} of VRAM, {ram} of RAM, {cpu} threads.", rebarOn: "Resizable BAR on.",
    fgOff: "No frame generation: the card has less than 8 GB of VRAM.",
    hw: { rtx: "RTX: the kit's order, only with what this card runs.", nvidia: "NVIDIA without RTX: FSR, which the card runs fully.", amd: "AMD: FSR 3.1 with AMD's own frame generation (DLSS is NVIDIA only).", intel: "Intel Arc: Intel's XeSS (SR, FG and XeLL), native in the build; without it, FSR.", igpu: "Integrated card: light FSR, no frame generation.", series_x: "Series X: 15 GB or more of VRAM and enough RAM.", series_x_rebar: "Series X: 11 GB or more of VRAM, Resizable BAR on and 32 GB of RAM.", series_s_vram: "Series S: this card's VRAM asks for the lighter profile.", series_s_ram: "Series S: not enough RAM for Series X.", fg_vram: "No frame generation under 8 GB of VRAM.", amd_stream: "AMD card with 10 GB or more: the game's default stays. If the pause menu, map or phone close by themselves, set the streaming memory to 3000 MB.", cpu_threads: "Processor with fewer than 8 threads: fewer people and cars on the street (75%) ease the CPU, which is the limit on these PCs." },
    q: { quality: "Quality", balanced: "Balanced", performance: "Performance", native: "Native", "ultra quality": "Ultra quality", "ultra performance": "Ultra performance", default: "Game default" },
    unknown: "-", noProfile: "none",
  },
};

export const recText = (lang: Lang): RecTxt => (lang === "en" ? EN : PT);
