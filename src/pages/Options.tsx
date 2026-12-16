import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from "react";
import {
  ArrowRight, Cpu, Eye, FlaskConical, FolderOpen, Gamepad2, Image, Languages, Monitor, Mouse, RefreshCw, Rocket, RotateCcw, RotateCw,
  Search, SlidersHorizontal, Sparkles, Timer, TriangleAlert, Undo2, Volume2, Wrench, Loader2, type LucideIcon } from "lucide-react";
import { api, type Lang, type OptChange, type OptionsStatus, type PadSdl, type RtMode } from "../api";
import { Dropdown } from "../components/Dropdown";
import { ApplyRecommended, OPTIONS_CHANGED } from "../components/ApplyRecommended";
import { AutoTunePane } from "../components/AutoTune";
import { Modal } from "../components/Modal";
import { PageHead, Pane } from "../components/Panel";
import { NotReady } from "../components/NotReady";
import { ScrollTabs } from "../components/ScrollTabs";
import { Skeleton } from "../components/Skeleton";
import { Tooltip } from "../components/Tooltip";
import { tpl, useI18n } from "../i18n";
import { OPT_BY_ID, OPT_GROUPS, OPTS, canWrite, checkValue, chosen, defaultValue, invalidateOptions, keySuggestions, kitFree, labelOf, lowersTo, offered, rangeText, readOptions, tx, unlabel, upscalerModes, type OptDef, type T2 } from "../lib/larpOptions";
import { VISUAL, VISUAL_KEYS, lowVram, needsRaise, parseBatch, sameValue, ultraTarget, type Level, type VisualKey } from "../lib/qualityPlan";
import { useStore } from "../state/store";
import "../styles/options.css";

// Opcoes do LARP: todas as opcoes que o LARP 1.3.0 tem, do catalogo verificado, e nada alem delas.
// A escrita e do backend (options.rs): lista branca do catalogo, jogo fechado, copia do arquivo e valor
// anterior guardados ("Desfazer"), "Restaurar padrão" por opcao e por grupo. Chaves do perfil so leitura;
// escolhas do kit levam ao cartao delas; opcoes de desenvolvedor so listadas.
// Layout: abas por importancia, dois paineis por aba (um abaixo de 1000 px), subsecoes com rotulo em
// maiusculas e uma linha por opcao (rotulo a esquerda, controle a direita, tudo na mesma grade).

type PageTxt = {
  title: string; sub: string; search: string; refresh: string; results: string; noResults: string;
  running: string; noKit: string; noMedir: string; busy: string;
  warmTitle: string; warm: string; warmOk: string; envLine: string; envNone: string;
  current: string; def: string; larpDefault: string; notSet: string; undo: string; reset: string; resetGroup: string; apply: string; browse: string;
  resetGroupTitle: string; resetGroupLead: string; resetOneTitle: string; resetOneLead: string; undoTitle: string; undoLead: string;
  lowerTitle: string; lowerLead: string; lowerOk: string; latencyNote: string;
  exp: string; expWarn: string; dev: string; devWarn: string;
  b: { restart: string; nvidia: string; nvidiaNa: string; amd: string; exp: string; latency: string; lowers: string; env: string; modified: string; profile: string; kit: string; fixed: string; info: string; dev: string; native: string };
  nativeTip: string; keysHint: string;
  /** opcoes lidas so por algumas builds (rc.4, nativa D/E): a marca curta e a dica com a lista */
  buildShort: Record<string, string>; buildLong: Record<string, string>; buildsTip: string; gammaIs: string;
  prof: { title: string; ok: string; classic: string; modern: string; custom: string }; undoHint: string;
  profileNote: string; kitNote: Record<"tweak" | "stream" | "console" | "heap", string>; goTech: string;
  /** A escolha do tweak com ele desligado; o modo do upscaler sem upscaler (off). */
  kitFree: string; noUpscaler: string; noFgLibs: string;
  help: { apply: string; gpu: string; f10: string; risk: string; conf: string; impact: string; q: string; p: string; l: string; env: string; values: string };
  invalid: string; saved: string; savedEnv: string; restored: string; undone: string; modifiedN: string; pathPick: string;
  on: string; off: string; auto: string; dflt: string; inUse: string; legend: string; mkLat: string; mkLow: string; allRestart: string; envSub: string;
  words: Record<string, string>; mipSoft: string;
  /** Sem escolha: o valor que o launcher poe sozinho na abertura (auto_value). `is` vale para os outros valores. */
  autoNow: { is: string; byVal: Record<string, string> };
  fps: { other: string; custom: string; apply: string; envNote: string; saved: string };
  rt: { label: string; auto: string; on: string; off: string; help: string; nowFull: string; nowLow: string; offWarn: string; saved: string };
  ult: { btn: string; undo: string; title: string; tip: string; lead: string; lowVram: string; impact: string; ok: string; none: string; undoTitle: string; undoLead: string; done: string; undone: string; titleDef: string };
  /** Seletor "Visual" (Bonito / Equilibrado / Rapido) no cabecalho de Qualidade. */
  vis: { label: string; names: Record<VisualKey, string>; tips: Record<VisualKey, string>; now: string; title: string; lead: string; ok: string; none: string;
    skippedOne: string; skippedN: string; undo: string; undoTitle: string; undoLead: string; done: string; undone: string };
  resNow: string; resTitle: string; ultra: string; superUltra: string; fixedPath: string; tabs: string; general: string; reference: string; atStart: string;
  alsoFrom: string; defPh: string; defMark: string; defTitle: string; streamGame: string; streamFrom: string; tabsPrev: string; tabsNext: string; resDef: string; resDefSub: string;
  /** Suporte a controle PlayStation (SDL3.dll do kit em bin): uma linha discreta no grupo de controles. */
  pad: { ok: string; okNoVer: string; foreign: string };
  /** O topo da pagina: o que todo mundo quer mudar primeiro, sem procurar nas abas. */
  ess: { title: string; hint: string; tweakLine: string; qTitle: string; qLead: string; qOk: string; qDone: string; qFail: string };
};

/** Idiomas do jogo pelo proprio nome (iguais nas duas linguas da tela). */
const LANGS: Record<string, string> = {
  en: "English", de: "Deutsch", fr: "Français", pl: "Polski", tr: "Türkçe", "zh-CN": "简体中文", "zh-TW": "繁體中文",
  es: "Español", "pt-BR": "Português (Brasil)", ru: "Русский", it: "Italiano",
};

const PT: PageTxt = {
  ess: {
    title: "Essenciais", hint: "Resolução, janela, upscaler, qualidade, limite de FPS e ray tracing. A qualidade muda direto aqui, sem trocar de tecnologia.",
    tweakLine: "Hoje o ajuste desempenho do kit escolhe a qualidade. Escolher aqui desliga o ajuste (pergunta antes).",
    qTitle: "Mudar a qualidade do upscaler",
    qLead: "O ajuste desempenho do kit segura a qualidade. Para gravar {v}, ele desliga primeiro: a qualidade e a distância de detalhe voltam ao que eram antes do ajuste (com cópia do arquivo) e depois a qualidade fica em {v}. Dá para religar o ajuste em Tecnologias.",
    qOk: "Desligar o ajuste e gravar", qDone: "Qualidade: {v} (ajuste desempenho desligado).", qFail: "O kit não desligou o ajuste desempenho: nada foi gravado.",
  },
  title: "Opções do jogo",
  sub: "Tudo o que a versão 1.3.0 deixa escolher. Cada mudança guarda uma cópia do arquivo e o valor anterior: dá para desfazer ou voltar ao padrão do jogo.",
  search: "Buscar opção", refresh: "Atualizar", results: "{n} opções encontradas", noResults: "Nenhuma opção com esse nome.",
  running: "O jogo está aberto: feche para mudar opções (o jogo regravaria os arquivos).",
  noKit: "As opções de abertura ficam nos registros do kit: instale o kit para usá-las.",
  noMedir: "Falta a parte do kit que aplica as opções de abertura: reinstale o kit.",
  busy: "Aguarde: uma ação do kit está rodando. As opções liberam sozinhas quando ela terminar.",
  warmTitle: "Opções de abertura deixam a próxima abertura mais lenta",
  warm: "Ao mudar uma opção de abertura, a próxima abertura prepara os shaders de novo antes de chegar ao menu. Depois volta ao normal. Com alguma ativa, o Jogar abre o mesmo jogo, com as mesmas pastas, levando essas opções.",
  warmOk: "Entendi", envLine: "Próxima abertura passa: {list}", envNone: "Nenhuma opção de abertura ativa: o Jogar abre o jogo do jeito padrão.",
  current: "Agora", def: "Padrão", larpDefault: "padrão do jogo", notSet: "não definido", undo: "Desfazer", reset: "Restaurar padrão",
  resetGroup: "Restaurar padrão da aba", apply: "Aplicar", browse: "Procurar",
  resetGroupTitle: "Restaurar o padrão da aba", resetGroupLead: "Volta {n} opções mudadas de \"{g}\" ao padrão do jogo. Cada arquivo é copiado antes e o valor anterior fica guardado.",
  resetOneTitle: "Restaurar o padrão", resetOneLead: "\"{o}\" volta ao padrão do jogo ({d}). O valor atual ({c}) fica guardado para Desfazer.",
  undoTitle: "Desfazer a mudança do launcher", undoLead: "\"{o}\" volta para {v}, o valor de antes da última mudança feita por aqui.",
  lowerTitle: "Isto reduz a qualidade visual", lowerLead: "\"{o}\" = {v}. Efeito na imagem: {q}", lowerOk: "Aplicar mesmo assim",
  latencyNote: "Latência: {l}",
  exp: "Experimental", expWarn: "Efeito sem medição nesta build: pode não fazer nada ou estragar a imagem. Mude uma por vez e confira no jogo; \"Restaurar padrão\" desfaz.",
  dev: "Desenvolvedor", devWarn: "Opções de depuração do jogo. Só para diagnóstico: listadas para referência, o launcher não as liga.",
  b: { restart: "precisa reiniciar o jogo", nvidia: "só NVIDIA", nvidiaNa: "não disponível nesta placa", amd: "só AMD", exp: "experimental", latency: "afeta latência", lowers: "reduz gráfico", env: "opção de abertura", modified: "mudada", profile: "do perfil", kit: "do kit", fixed: "fixa do pacote", info: "informativa", dev: "só diagnóstico", native: "build do ShieldSix" },
  nativeTip: "Só existe na build do ShieldSix: outro executável não lê esta opção, então ela some desta tela e não vai na abertura.",
  buildShort: { rc4: "rc.4+", D: "ShieldSix", E: "ShieldSix", F: "ShieldSix", J: "ShieldSix", I: "ShieldSix", Z: "ShieldSix", U: "ShieldSix" },
  buildLong: {
    rc4: "a versão v1.3.1-rc.4 ou v1.3.1 (oficial ou a build do ShieldSix)", D: "a build do ShieldSix", E: "a build do ShieldSix",
    F: "a build do ShieldSix", J: "a build do ShieldSix", I: "a build do ShieldSix", Z: "a build do ShieldSix", U: "a build do ShieldSix",
  },
  gammaIs: "gamma {v}",
  buildsTip: "Só lida por {list}, que está no executável do jogo. Com outro executável ela some desta tela e não vai na abertura.",
  keysHint: "Teclas do jogo: letra ou número, MOUSE1 a MOUSE5, SPACE, SHIFT, CTRL, ALT, TAB, F1 a F12, NUM0 a NUM9, 0xNN... separadas por vírgula (até 6), ou none.",
  prof: {
    title: "Trocar o perfil de teclas", ok: "Trocar perfil",
    classic: "Como no F10 > Controles: grava todas as teclas do Classic PC no arquivo de controles, no lugar das atuais (sensibilidade e outras opções ficam).",
    modern: "Como no F10 > Controles: tira todas as teclas do arquivo de controles e o jogo usa as teclas do Modern PC (sensibilidade e outras opções ficam).",
    custom: "Só marca o perfil como personalizado: as teclas ficam como estão.",
  },
  undoHint: "O arquivo é copiado antes e \"Desfazer\" volta o arquivo inteiro.",
  profileNote: "Controlado pelo perfil.",
  kitFree: "Tweak desempenho desligado: você escolhe aqui.", noUpscaler: "Sem efeito com o upscaler desligado (off): escolha DLSS, FSR, DittoSR ou XeSS no upscaler.",
  noFgLibs: "Nem FSR nem DLSS estão na pasta bin: sem um deles a geração de quadros e a nitidez podem não ter efeito. Instale em Componentes.",
  kitNote: { tweak: "Escolha do kit (tweak desempenho).", stream: "Escolha do kit (orçamento de streaming). Perfis não sobrescrevem depois de escolhido.", console: "Escolha do kit (console Series S ou X).", heap: "Escolha do kit (heap de shader da NVIDIA), também no PC Setup." },
  goTech: "Abrir Tecnologias",
  help: { apply: "Quando vale", gpu: "Placa", f10: "No jogo", risk: "Risco", conf: "Conflitos", impact: "Impacto", q: "imagem", p: "desempenho", l: "latência", env: "Variável", values: "Valores" },
  invalid: "Valor fora do que o jogo aceita", saved: "Salvo: {o} = {v}", savedEnv: "Salvo: {o} = {v} (vale na próxima abertura)", restored: "Padrão restaurado", undone: "Desfeito",
  modifiedN: "{n} mudadas", pathPick: "Escolha a pasta",
  on: "Ligado", off: "Desligado", auto: "Auto", dflt: "Padrão", mipSoft: "Suave",
  autoNow: {
    is: "Automático: {v}",
    byVal: {
      "env:LARP_MESH_FOLD32=1": "Automático: ligado nesta placa",
      "env:LARP_XEFG_HUDLESS=fallback": "Automático: fallback (interface fora dos quadros gerados)",
      "env:LARP_ALLOCATOR=system": "Automático: alocador do Windows nesta RAM",
    },
  },
  words: { low: "Baixa", medium: "Média", high: "Alta", ultra: "Ultra", max: "Máxima", full: "Cheio", "1 level down": "1 nível abaixo", "2 levels down": "2 níveis abaixo", centered: "Centralizado", "screen edges": "Bordas da tela", windowed: "Janela", borderless: "Sem borda", classic: "Clássico", modern: "Moderno", custom: "Personalizado", new: "Novo", small: "Pequeno", large: "Grande", xlarge: "Muito grande", boost: "Boost", below: "Abaixo", normal: "Normal", all: "Todos", process: "Processo", title: "Título", fast: "Rápidos", free: "Livre", strong: "Forte", weak: "Fraca", wheel: "Roda", direct: "Direto", stick: "Stick", split: "Dividido", map: "Mapa", verify: "Verificar", mini: "Mini", keys: "Teclado", wall: "Rígida", dynamic: "Dinâmica", blue: "Azul", red: "Vermelha", amber: "Âmbar", magenta: "Magenta", white: "Branca",
    mnk: "Mouse e teclado", pad: "Controle", xbox: "Xbox", playstation: "PlayStation", "series-x": "Series X", "series-s": "Series S",
    black: "Preto", plum: "Ameixa", graphite: "Grafite", navy: "Marinho", petrol: "Petróleo", forest: "Floresta", wine: "Vinho", violet: "Violeta", brown: "Marrom", midnight: "Meia-noite",
    xess: "XeSS", dlss: "DLSS", fsr: "FSR", dittosr: "DittoSR", balanced: "Equilibrado", performance: "Desempenho", quality: "Qualidade", "ultra-performance": "Ultra desempenho", "ultra performance": "Ultra desempenho", "ultra quality": "Ultra qualidade", native: "Nativo",
    "top-left": "Topo à esquerda", "top-right": "Topo à direita", "bottom-left": "Embaixo à esquerda", "bottom-right": "Embaixo à direita",
    ...LANGS }, inUse: "Em uso: {v}",
  legend: "vale ao reabrir o jogo · muda o atraso dos comandos · troca qualidade por FPS", mkLat: "latência", mkLow: "qualidade", allRestart: "vale ao reabrir o jogo",
  envSub: "Opções de abertura: valem na próxima abertura do jogo pelo Jogar.",
  rt: {
    label: "Ray tracing", auto: "Automático", on: "Ligado", off: "Desligado",
    help: "Automático segue a qualidade do upscaler: em Ultra qualidade e Qualidade o ray tracing fica nos valores do console; em Equilibrado, Desempenho e Ultra desempenho as sombras do sol em ray tracing vão para o mínimo e o resto fica como está, então os interiores mantêm a luz.\n\nLigado: sempre nos valores do console.\n\nDesligado: sem ray tracing (sombras do sol e de luzes no mínimo, luzes distantes e objetos em movimento sem sombra). Mais FPS e menos memória de vídeo.\n\nVale na próxima abertura do jogo. O Jogar confere de novo antes de abrir, inclusive o que mudou no F10. Uma sombra de ray tracing mudada à mão depois continua como você deixou.",
    nowFull: "Agora: ray tracing nos valores do console.", nowLow: "Agora: sombras do sol no mínimo, porque a qualidade do upscaler está abaixo de Qualidade.",
    offWarn: "Sem ray tracing a iluminação de alguns interiores pode ficar errada (mais escura ou com luz vazando). Se notar, volte para Automático.",
    saved: "Ray tracing: {v}",
  },
  fps: { other: "Outro", custom: "Outro limite (1 a 1000)", apply: "Aplicar", envNote: "30, 40, 60, 120 e 240 ficam salvos no launcher; outro valor (144, por exemplo) vai como opção de abertura. Com geração de quadros o ritmo do jogo vai até 250 FPS de base.", saved: "Limite de FPS: {v}" },
  ult: {
    btn: "Qualidade ultra", undo: "Desfazer ultra", title: "Aplicar Qualidade ultra",
    tip: "Ultra no que é leve e aparece (texturas, árvores, partículas, água, iluminação); sombras, reflexos e o resto pesado ficam em alta para não derrubar o FPS.",
    lead: "Sobe {n} opções de qualidade do jogo. As leves e que mais aparecem (texturas, árvores, partículas, água, iluminação) vão para ultra; as pesadas (sombras, reflexos, iluminação global, volumetria, cabelo, tesselação) ficam em alta e as sombras em ray tracing em média, para não derrubar o FPS. Nada que você já subiu é rebaixado.",
    lowVram: "Sua placa tem menos de 10 GB de memória de vídeo: as texturas ficam em alta.",
    impact: "Impacto: mais carga na GPU e mais memória de vídeo, bem menos que tudo em ultra. São opções experimentais. Cada arquivo é copiado antes e \"Desfazer ultra\" volta tudo de uma vez.",
    ok: "Aplicar ultra", none: "As opções de qualidade já estão no nível do Qualidade ultra ou acima.",
    undoTitle: "Desfazer Qualidade ultra", undoLead: "Volta {n} opções ao valor de antes do ultra.", done: "Qualidade ultra aplicada ({n} opções)", undone: "Qualidade ultra desfeita",
    titleDef: "padrão do título",
  },
  vis: {
    label: "Visual", names: { pretty: "Bonito", balanced: "Equilibrado", fast: "Rápido" },
    tips: {
      pretty: "Detalhe dos objetos e texturas de pessoas no padrão do jogo, nitidez 0,5 e upscaler em Qualidade.",
      balanced: "Detalhe dos objetos um pouco menor, texturas de pessoas em alta, nitidez 0,5 e upscaler em Qualidade.",
      fast: "Detalhe dos objetos menor, texturas de pessoas em alta, nitidez 0,3 e upscaler em Equilibrado: mais FPS.",
    },
    now: "É o visual de agora.",
    title: "Aplicar visual {v}", lead: "Muda {n} opções para o visual {v}. Cada arquivo é copiado antes e \"Desfazer visual\" volta tudo de uma vez.",
    ok: "Aplicar", none: "O visual {v} já está assim.",
    skippedOne: "1 opção ficou de fora: não dá para gravar agora (é do kit ou está bloqueada).",
    skippedN: "{k} opções ficaram de fora: não dá para gravar agora (são do kit ou estão bloqueadas).",
    undo: "Desfazer visual", undoTitle: "Desfazer visual", undoLead: "Volta {n} opções ao valor de antes do visual.",
    done: "Visual {v} aplicado ({n} opções)", undone: "Visual desfeito",
  },
  resNow: "O jogo abre em {v}", resTitle: "a do título (2160p no Series X, 1080p no Series S)", ultra: "ultrawide", superUltra: "super ultrawide",
  fixedPath: "Fixa do pacote: a build define sozinha.", tabs: "Grupos de opções", general: "Geral", reference: "Referência", atStart: "Ao abrir o jogo",
  alsoFrom: "Também pode vir de", defPh: "padrão: {v}", defMark: "padrão", defTitle: "Padrão do jogo: {d}. Escolher esta volta ao padrão.",
  streamGame: "Do jogo (6236 MB, Series S 3977)", streamFrom: "{v} MB ({f})", tabsPrev: "Abas anteriores", tabsNext: "Mais abas",
  resDef: "Padrão", resDefSub: "do título: 2160p (Series X), 1080p (Series S)",
  pad: { ok: "Suporte a controle PlayStation instalado (SDL3 {v}).", okNoVer: "Suporte a controle PlayStation instalado.", foreign: "Controle PlayStation: já existe outro SDL3 na pasta do jogo, o launcher não mexe nele e não instala o do kit." },
};

const EN: PageTxt = {
  ess: {
    title: "Essentials", hint: "Resolution, window, upscaler, quality, FPS limit and ray tracing. Quality changes right here, without switching technology.",
    tweakLine: "The kit's performance tweak picks the quality now. Choosing here turns the tweak off (asks first).",
    qTitle: "Change the upscaler quality",
    qLead: "The kit's performance tweak holds the quality. To save {v} it turns off first: quality and detail distance go back to what they were before the tweak (with a copy of the file), then quality is set to {v}. You can turn the tweak back on in Technologies.",
    qOk: "Turn the tweak off and save", qDone: "Quality: {v} (performance tweak off).", qFail: "The kit did not turn the performance tweak off: nothing was saved.",
  },
  title: "Game options",
  sub: "Everything version 1.3.0 lets you choose. Each change keeps a copy of the file and the previous value: you can undo it or go back to the game's default.",
  search: "Search options", refresh: "Refresh", results: "{n} options found", noResults: "No option with that name.",
  running: "The game is open: close it to change options (the game would write the files again).",
  noKit: "Start options live in the kit's records: install the kit to use them.",
  noMedir: "The part of the kit that applies the start options is missing: reinstall the kit.",
  busy: "Please wait: a kit action is running. Options unlock by themselves when it finishes.",
  warmTitle: "Start options make the next start slower",
  warm: "After you change a start option, the next start prepares the shaders again before reaching the menu. Then it is back to normal. With any set, Play starts the same game, with the same folders, carrying those options.",
  warmOk: "Got it", envLine: "Next start passes: {list}", envNone: "No start option set: Play starts the game the standard way.",
  current: "Now", def: "Default", larpDefault: "game default", notSet: "not set", undo: "Undo", reset: "Restore default",
  resetGroup: "Restore tab defaults", apply: "Apply", browse: "Browse",
  resetGroupTitle: "Restore the tab's defaults", resetGroupLead: "Puts {n} changed options of \"{g}\" back to the game's default. Each file is copied first and the previous value is kept.",
  resetOneTitle: "Restore the default", resetOneLead: "\"{o}\" goes back to the game's default ({d}). The current value ({c}) is kept for Undo.",
  undoTitle: "Undo the launcher's change", undoLead: "\"{o}\" goes back to {v}, the value before the last change made here.",
  lowerTitle: "This lowers visual quality", lowerLead: "\"{o}\" = {v}. Effect on the picture: {q}", lowerOk: "Apply anyway",
  latencyNote: "Latency: {l}",
  exp: "Experimental", expWarn: "Effect not measured in this build: it may do nothing or break the picture. Change one at a time and check in game; \"Restore default\" undoes it.",
  dev: "Developer", devWarn: "The game's debugging options. For diagnosis only: listed for reference, the launcher does not turn them on.",
  b: { restart: "needs a game restart", nvidia: "NVIDIA only", nvidiaNa: "not available on this card", amd: "AMD only", exp: "experimental", latency: "affects latency", lowers: "lowers graphics", env: "start option", modified: "changed", profile: "profile", kit: "kit", fixed: "fixed by package", info: "info", dev: "diagnosis only", native: "ShieldSix build" },
  nativeTip: "Only exists in the ShieldSix build: another game executable does not read this option, so it leaves this page and is not passed at start.",
  buildShort: { rc4: "rc.4+", D: "ShieldSix", E: "ShieldSix", F: "ShieldSix", J: "ShieldSix", I: "ShieldSix", Z: "ShieldSix", U: "ShieldSix" },
  buildLong: {
    rc4: "version v1.3.1-rc.4 or v1.3.1 (official or the ShieldSix build)", D: "the ShieldSix build", E: "the ShieldSix build",
    F: "the ShieldSix build", J: "the ShieldSix build", I: "the ShieldSix build", Z: "the ShieldSix build", U: "the ShieldSix build",
  },
  gammaIs: "gamma {v}",
  buildsTip: "Only read by {list}, which is in the game executable. With another executable it leaves this page and is not passed at start.",
  keysHint: "Game keys: a letter or digit, MOUSE1 to MOUSE5, SPACE, SHIFT, CTRL, ALT, TAB, F1 to F12, NUM0 to NUM9, 0xNN... comma separated (up to 6), or none.",
  prof: {
    title: "Switch the key profile", ok: "Switch profile",
    classic: "As in F10 > Controls: writes every Classic PC key to the controls file in place of the current ones (sensitivity and other options stay).",
    modern: "As in F10 > Controls: takes every key out of the controls file and the game uses the Modern PC keys (sensitivity and other options stay).",
    custom: "Only marks the profile as custom: the keys stay as they are.",
  },
  undoHint: "The file is copied first and \"Undo\" puts the whole file back.",
  profileNote: "Controlled by the profile.",
  kitFree: "Performance tweak off: you choose here.", noUpscaler: "No effect with the upscaler off: pick DLSS, FSR, DittoSR or XeSS as the upscaler.",
  noFgLibs: "Neither FSR nor DLSS is in the bin folder: without one of them frame generation and sharpening may have no effect. Install them in Components.",
  kitNote: { tweak: "Kit choice (performance tweak).", stream: "Kit choice (streaming budget). Profiles do not overwrite it once chosen.", console: "Kit choice (Series S or X console).", heap: "Kit choice (NVIDIA shader heap), also in PC Setup." },
  goTech: "Open Technologies",
  help: { apply: "Takes effect", gpu: "Card", f10: "In game", risk: "Risk", conf: "Conflicts", impact: "Impact", q: "picture", p: "performance", l: "latency", env: "Variable", values: "Values" },
  invalid: "Value outside what the game accepts", saved: "Saved: {o} = {v}", savedEnv: "Saved: {o} = {v} (takes effect at the next start)", restored: "Default restored", undone: "Undone",
  modifiedN: "{n} changed", pathPick: "Choose the folder",
  on: "On", off: "Off", auto: "Auto", dflt: "Default", mipSoft: "Soft",
  autoNow: {
    is: "Automatic: {v}",
    byVal: {
      "env:LARP_MESH_FOLD32=1": "Automatic: on for this card",
      "env:LARP_XEFG_HUDLESS=fallback": "Automatic: fallback (interface kept out of generated frames)",
      "env:LARP_ALLOCATOR=system": "Automatic: Windows allocator for this RAM",
    },
  },
  words: { low: "Low", medium: "Medium", high: "High", ultra: "Ultra", max: "Max", full: "Full", centered: "Centered", "screen edges": "Screen edges", windowed: "Windowed", borderless: "Borderless", classic: "Classic", modern: "Modern", custom: "Custom", new: "New", small: "Small", large: "Large", xlarge: "Extra large", boost: "Boost", below: "Below", normal: "Normal", all: "All", fast: "Fast", free: "Free", strong: "Strong", weak: "Weak", verify: "Verify", dynamic: "Dynamic", process: "Process", title: "Title", wheel: "Wheel", direct: "Direct", stick: "Stick", split: "Split", map: "Map", mini: "Mini", keys: "Keyboard", wall: "Rigid", blue: "Blue", red: "Red", amber: "Amber", magenta: "Magenta", white: "White",
    mnk: "Mouse and keyboard", pad: "Controller", xbox: "Xbox", playstation: "PlayStation", "series-x": "Series X", "series-s": "Series S",
    black: "Black", plum: "Plum", graphite: "Graphite", navy: "Navy", petrol: "Petrol", forest: "Forest", wine: "Wine", violet: "Violet", brown: "Brown", midnight: "Midnight",
    xess: "XeSS", dlss: "DLSS", fsr: "FSR", dittosr: "DittoSR", balanced: "Balanced", performance: "Performance", quality: "Quality", "ultra-performance": "Ultra performance", "ultra performance": "Ultra performance", "ultra quality": "Ultra quality", native: "Native",
    "top-left": "Top left", "top-right": "Top right", "bottom-left": "Bottom left", "bottom-right": "Bottom right", "1 level down": "1 level down", "2 levels down": "2 levels down",
    ...LANGS }, inUse: "In use: {v}",
  legend: "applies on the next start · changes input delay · trades quality for FPS", mkLat: "latency", mkLow: "quality", allRestart: "takes effect on the next start",
  envSub: "Start options: take effect the next time Play starts the game.",
  rt: {
    label: "Ray tracing", auto: "Automatic", on: "On", off: "Off",
    help: "Automatic follows the upscaler quality: on Ultra quality and Quality ray tracing stays at the console's values; on Balanced, Performance and Ultra performance the sun's ray-traced shadows go to the lowest step and everything else stays as it is, so interiors keep their light.\n\nOn: always at the console's values.\n\nOff: no ray tracing (sun and light shadows at the lowest step, no shadows from distant lights and moving objects). More FPS and less video memory.\n\nTakes effect on the next game start. Play checks again before starting, including what changed in F10. A ray-traced shadow you change by hand afterwards stays as you left it.",
    nowFull: "Now: ray tracing at the console's values.", nowLow: "Now: sun shadows at the lowest step, because the upscaler quality is below Quality.",
    offWarn: "Without ray tracing some interiors may light wrong (darker, or light leaking). If you notice it, go back to Automatic.",
    saved: "Ray tracing: {v}",
  },
  fps: { other: "Other", custom: "Other limit (1 to 1000)", apply: "Apply", envNote: "30, 40, 60, 120 and 240 are saved in the launcher; any other value (144, for example) goes as a start option. With frame generation the game's pacing tops out at 250 base FPS.", saved: "FPS limit: {v}" },
  ult: {
    btn: "Ultra quality", undo: "Undo ultra", title: "Apply Ultra quality",
    tip: "Ultra on what is light and shows (textures, trees, particles, water, lighting); shadows, reflections and the other heavy ones stay on high so FPS does not drop.",
    lead: "Raises {n} game quality options. The light ones that show the most (textures, trees, particles, water, lighting) go to ultra; the heavy ones (shadows, reflections, global illumination, volumetrics, hair, tessellation) stay on high and ray-traced shadows on medium, so FPS does not drop. Nothing you already raised is lowered.",
    lowVram: "Your card has less than 10 GB of video memory: textures stay on high.",
    impact: "Impact: more GPU load and more video memory, far less than everything on ultra. These are experimental options. Each file is copied first and \"Undo ultra\" puts everything back at once.",
    ok: "Apply ultra", none: "The quality options are already at the Ultra quality level or above.",
    undoTitle: "Undo Ultra quality", undoLead: "Puts {n} options back to their value before ultra.", done: "Ultra quality applied ({n} options)", undone: "Ultra quality undone",
    titleDef: "game default",
  },
  vis: {
    label: "Look", names: { pretty: "Pretty", balanced: "Balanced", fast: "Fast" },
    tips: {
      pretty: "Object detail and people textures at the game's default, sharpening 0.5 and the upscaler on Quality.",
      balanced: "Slightly lower object detail, people textures on high, sharpening 0.5 and the upscaler on Quality.",
      fast: "Lower object detail, people textures on high, sharpening 0.3 and the upscaler on Balanced: more FPS.",
    },
    now: "This is the current look.",
    title: "Apply the {v} look", lead: "Changes {n} options to the {v} look. Each file is copied first and \"Undo look\" puts everything back at once.",
    ok: "Apply", none: "The {v} look is already set.",
    skippedOne: "1 option was left out: it cannot be written now (it belongs to the kit or is blocked).",
    skippedN: "{k} options were left out: they cannot be written now (they belong to the kit or are blocked).",
    undo: "Undo look", undoTitle: "Undo look", undoLead: "Puts {n} options back to their value before the look.",
    done: "{v} look applied ({n} options)", undone: "Look undone",
  },
  resNow: "The game opens at {v}", resTitle: "the game's own (2160p on Series X, 1080p on Series S)", ultra: "ultrawide", superUltra: "super ultrawide",
  fixedPath: "Fixed by the package: the build sets it on its own.", tabs: "Option groups", general: "General", reference: "Reference", atStart: "At game start",
  alsoFrom: "Can also come from", defPh: "default: {v}", defMark: "default", defTitle: "Game default: {d}. Picking this goes back to the default.",
  streamGame: "The game's own (6236 MB, Series S 3977)", streamFrom: "{v} MB ({f})", tabsPrev: "Previous tabs", tabsNext: "More tabs",
  resDef: "Default", resDefSub: "the game's own: 2160p (Series X), 1080p (Series S)",
  pad: { ok: "PlayStation controller support installed (SDL3 {v}).", okNoVer: "PlayStation controller support installed.", foreign: "PlayStation controller: another SDL3 is already in the game folder, the launcher leaves it alone and does not install the kit's." },
};

const TXT: Record<Lang, PageTxt> = { pt: PT, en: EN };
const WARM_KEY = "shieldsix.opts.warmSeen";
const READS = new Set(["settings.ini", "menu_style.ini", "controls.ini", "options.ini"]);
const ULTRA_KEY = "shieldsix.opts.ultraIds";
const VISUAL_KEY = "shieldsix.opts.visualBatch";
const FPS_OPT = "options:frame_rate";
const FPS_ENV = "env:LARP_FRAME_RATE";
/** As escolhas que o launch.ps1 do pacote aceita no options.ini (o resto vai como variavel de abertura). */
const FPS_FILE = ["30", "40", "60", "120", "240"];
/** Linhas que pedem FSR ou DLSS na pasta bin (qualquer um dos dois: com so DLSS nada e bloqueado). */
const FG_LIB_ROWS = new Set(["settings:frame_generation", "settings:frame_generator", "settings:upscaler_sharpening"]);
const PROFILE_OPT = "controls:profile";
/** O topo "Essenciais": resolucao, janela, upscaler (do perfil), qualidade do upscaler e limite de FPS. */
const ESSENTIALS = ["settings:resolution", "menu:display_mode", "settings:upscaler", "settings:upscaler_mode", "options:frame_rate"];
/** A escolha "Padrão" (sem linha no arquivo) dos controles cujo padrao nao e um dos valores. */
const DEF = "\u0000default";
/** Observacao ate este tamanho fica embaixo do controle; maior vai para o "?". */
const SHORT_NOTE = 72;
/** As opcoes de qualidade do jogo (low/medium/high/ultra) que o "Qualidade ultra" sobe juntas, cada uma ate o
 *  seu alvo (qualityPlan.ultraTarget: ultra no leve, alto no pesado). */
const ULTRA_OPTS = OPTS.filter((o) => o.access === "write" && o.section === "experimental" && o.rule?.values?.join(",") === "low,medium,high,ultra");

// ---------- abas e subsecoes ----------

type Sub = { t: T2; m: (o: OptDef) => boolean };
/** `fixed`: subsecoes com a lista exata de opcoes, na ordem dada e na coluna dada (aba Basicos). */
type Fixed = { t: T2; ids: string[]; col: 0 | 1 };
type TabDef = { key: string; label: T2; icon: LucideIcon; has: (o: OptDef) => boolean; subs: Sub[]; tone?: "exp" | "dev"; fixed?: Fixed[] };

const S = (pt: string, en: string, re: RegExp): Sub => ({ t: { pt, en }, m: (o) => re.test(o.id) });
const main = (...gs: number[]) => (o: OptDef) => o.section === "main" && gs.includes(o.g);

/** Uma linha por conceito: as outras fontes do mesmo valor (linha de comando, variavel, outro arquivo)
 *  ficam no "?" da linha principal ("Também pode vir de"), nao como linhas repetidas. O catalogo
 *  continua com todas. */
const ALIAS: Record<string, string[]> = {
  "options:stream_budget": ["menu:stream_budget", "cli:run:--stream-budget"],
  "menu:console": ["launch:-SeriesS", "cli:run:--console"],
  "menu:card_budget": ["cli:run:--card-budget"],
  "settings:language": ["cli:run:--lang"],
};
const ALIASED = new Set(Object.values(ALIAS).flat());
/** So aparecem numa placa AMD lida (Versao do FSR): nas outras a escolha nao faz nada. */
const AMD_ONLY = new Set(["env:LARP_FSR_VERSION"]);

/** Basicos: o que um jogador comum mexe, como o painel GAME/OUTPUT do Doomsday. As mesmas linhas (mesmo
 *  componente, mesma escrita) das abas proprias, que continuam la. */
const BASIC: Fixed[] = [
  { t: { pt: "Jogo", en: "Game" }, col: 0, ids: ["menu:console", "options:stream_budget", "menu:card_budget"] },
  { t: { pt: "Saída", en: "Output" }, col: 0, ids: ["settings:resolution"] },
  // baixa latencia: o Reflex na NVIDIA (e sem leitura da placa), o Anti-Lag 2 na AMD (BASIC_VENDOR)
  { t: { pt: "Quadros e imagem", en: "Frames and picture" }, col: 1, ids: ["options:frame_rate", "env:LARP_FRAME_RATE", "settings:upscaler", "settings:upscaler_mode", "env:LARP_FSR_VERSION", "settings:frame_generation", "settings:reflex", "settings:antilag2", "env:LARP_HDR"] },
  { t: { pt: "Idioma e controles", en: "Language and input" }, col: 1, ids: ["settings:language", "menu:controls", "menu:prompts"] },
];
const BASIC_IDS = new Set(BASIC.flatMap((f) => f.ids));
/** Basicos: a linha de baixa latencia da marca da placa (o Anti-Lag 2 na AMD, quando a build tem; o Reflex
 *  na NVIDIA ou com a placa nao lida). Placa lida que nao e NVIDIA nem AMD com Anti-Lag 2: nenhuma das duas,
 *  porque o Reflex nao roda nela. As linhas que saem continuam na aba Latencia. */
const basicHides = (vendor: string, hasAl2: boolean): string[] =>
  vendor === "amd" && hasAl2 ? ["settings:reflex"]
  : vendor && vendor !== "nvidia" ? ["settings:reflex", "settings:antilag2"]
  : ["settings:antilag2"];

const TABS: TabDef[] = [
  { key: "basic", label: { pt: "Básicos", en: "Basics" }, icon: SlidersHorizontal, has: (o) => BASIC_IDS.has(o.id), subs: [], fixed: BASIC },
  { key: "gfx", label: { pt: "Gráficos", en: "Graphics" }, icon: Image, has: main(0), subs: [
    S("Imagem", "Picture", /exposure|gamma/),
    S("Qualidade", "Quality", /texture_detail|scaling_mode|:taa$|MIP_BIAS|LARP_RT$/),
    S("Mundo e desempenho", "World and performance", /draw_scale|crowd_density|traffic_density/),
    S("Efeitos", "Effects", /settings:vignette|film_grain/),
    S("Movimento e câmera", "Motion and camera", /motion_blur|first_person|fov_/),
  ] },
  { key: "display", label: { pt: "Tela e janela", en: "Display" }, icon: Monitor, has: main(4, 5), subs: [
    S("Resolução", "Resolution", /settings:resolution|NATIVE_OUTPUT|NATIVE_SIZE/),
    S("Janela", "Window", /display_mode|stretch|DARK_TITLE|BORDERLESS/),
    S("Abertura", "Intro", /Intro|SKIP_INTRO|SKIP_BINK/),
    S("HDR", "HDR", /LARP_HDR/),
  ] },
  { key: "upscale", label: { pt: "Upscaling e quadros", en: "Upscaling and frames" }, icon: Sparkles, has: main(1), subs: [
    S("Upscaler", "Upscaler", /settings:upscaler|DLSS_PRESET|texture_level_bias/),
    S("Geração de quadros", "Frame generation", /frame_gen|mfg|fg_backend|FG_HUDLESS|MFG_UNLOCKER|XEFG|SL_BUFFERS/),
    S("Streamline e FSR", "Streamline and FSR", /STREAMLINE|FSR/),
  ] },
  { key: "latency", label: { pt: "Latência", en: "Latency" }, icon: Timer, has: main(2), subs: [
    S("Quadros", "Frames", /settings:reflex|options:frame_rate|FRAME_RATE|sync_interval/),
    S("Ritmo e CPU", "Pacing and CPU", /FG_PACE|REFLEX_SLEEP|NO_TEARING|WAIT_SPIN|CORES/),
  ] },
  { key: "perf", label: { pt: "Desempenho e memória", en: "Performance and memory" }, icon: Cpu, has: main(3), subs: [
    S("Memória de vídeo", "Video memory", /nvapi_cvv|card_budget|card-budget|stream_budget|stream-budget|console|SeriesS|nv-profile|RESIDENCY|TITLE_MEMORY|KEPT_MIPS|RT_POSITIONS|PACK_COPIES/),
    S("Shaders e pipelines", "Shaders and pipelines", /keep_graphics|PRELOAD|preload_threads|PIPELINE|QUAD_|KEEP_|WARM_MANIFEST|WORKER_STACK|HOST_FLOAT|SUBRENDER/),
    S("DirectStorage", "DirectStorage", /DSTORAGE/),
    S("Memória do sistema", "System memory", /MEMORY_ORPHANS|HOST_RAM|OWNERLESS|GUARD_HOT|WINE_NO_SPARSE|ALIAS_SHARE/),
    S("Otimizações de CPU", "CPU optimizations", /OPT_|FAST_HEAP|DESCRIPTOR|TEXTURE_AT|COPY_MEMO/),
  ] },
  { key: "pad", label: { pt: "Controle", en: "Controller" }, icon: Gamepad2, has: main(6), subs: [
    S("Entrada", "Input", /menu:controls|menu:prompts/),
    S("DualSense", "DualSense", /ds_|haptics|DS_|DUALSENSE/),
  ] },
  { key: "mnk", label: { pt: "Mouse e teclado", en: "Mouse and keyboard" }, icon: Mouse, has: main(7), subs: [
    S("Geral", "General", /controls:(profile|enabled|keyboard_driving|lmb_melee|flight_mouse|vehicle_auto_center)$/),
    S("Mouse", "Mouse", /sensitivity|invert_y|wheel_invert|wheel_radial|MOUSE_CAMERA|IME_DETACH|stick_drag|controls:walk/),
    S("Mapa", "Map", /MAP_/),
    S("Atalhos", "Hotkeys", /^hotkey:/),
    S("Teclas", "Key bindings", /controls:bind:/),
  ] },
  { key: "audio", label: { pt: "Áudio", en: "Audio" }, icon: Volume2, has: main(8), subs: [S("Áudio", "Audio", /./)] },
  { key: "hud", label: { pt: "Idioma e HUD", en: "Language and HUD" }, icon: Languages, has: main(9), subs: [
    S("Idioma", "Language", /language|--lang/),
    S("Radar", "Radar", /hud_/),
    S("Painéis", "Panels", /perf_overlay|advisor|panel_|VIRTUAL_HUD/),
    S("Menu F10", "F10 menu", /menu:(style|see|text)$/),
    S("Atalhos", "Hotkeys", /^hotkey:/),
  ] },
  { key: "paths", label: { pt: "Caminhos", en: "Paths" }, icon: FolderOpen, has: main(10), subs: [
    S("Pastas que dá para trocar", "Folders you can change", /pipeline_cache_dir|DITTOSR|STREAMLINE_DIR|SDL_PATH|XESS_PATH/),
    S("Mods", "Mods", /NO_MODS/),
    S("Fixas do pacote", "Fixed by the package", /DLSS_PATH|FSR_PATH|GAME_DIR|CACHE_DIR|DATA_DIR|CONTROLS_INI|HOST_NAME/),
  ] },
  // as melhorias que o motor 0.4.7 liga sozinho, cada uma com a chave de desligar (grupo 12 do catalogo)
  { key: "new047", label: { pt: "Melhorias da 0.4.7", en: "0.4.7 improvements" }, icon: Rocket, has: main(12), subs: [
    S("Memória", "Memory", /MIMALLOC|ALIAS_|STREAM_KEEP_POOL|ASYNC_RESIDENT|FILLED_LEVELS/),
    S("CPU e placa de vídeo", "CPU and video card", /COLD_SKIP|LIGHT_REFRESH|OPT_FEED|BARRIER_MERGE|TRANSITION_RUNS|COALESCE_LIST|TWIN_VERSIONING|WARM_V2|CULL_FIRST/),
    S("Shaders e imagem", "Shaders and picture", /SHADER_OPT|SUN_TILE_COUNT/),
  ] },
  { key: "exp", label: { pt: "Experimental", en: "Experimental" }, icon: FlaskConical, tone: "exp", has: (o) => o.section === "experimental" && o.g !== 11, subs: [] },
  { key: "dev", label: { pt: "Desenvolvedor", en: "Developer" }, icon: Wrench, tone: "dev", has: (o) => o.section === "dev" || o.g === 11, subs: [
    { t: { pt: "Diagnóstico", en: "Diagnostics" }, m: (o) => o.section === "main" },
  ] },
];

type Section = { key: string; title: string; hint?: string; help?: string; opts: OptDef[]; col?: 0 | 1 };

/** Divide as opcoes da aba em subsecoes (ordem do catalogo dentro de cada uma). */
function sectionsOf(tab: TabDef, opts: OptDef[], lang: Lang, x: PageTxt): Section[] {
  if (tab.fixed) {
    const have = new Set(opts.map((o) => o.id));
    return tab.fixed
      .map((f) => ({ key: `f:${f.t.en}`, title: tx(f.t, lang), col: f.col, opts: f.ids.filter((id) => have.has(id)).map((id) => OPT_BY_ID.get(id)!) }))
      .filter((s) => s.opts.length);
  }
  const out = new Map<string, Section>();
  const put = (key: string, title: string, o: OptDef) => {
    if (!out.has(key)) out.set(key, { key, title, opts: [] });
    out.get(key)!.opts.push(o);
  };
  for (const o of opts) {
    const s = tab.subs.find((sb) => sb.m(o));
    if (s) put(`s:${s.t.en}`, tx(s.t, lang), o);
    else if (tab.key === "exp" || tab.key === "dev") put(`g:${o.g}`, tx(OPT_GROUPS[o.g], lang), o);
    else if (o.access === "info" || o.access === "fixed") put("ref", x.reference, o);
    else if (o.store === "env") put("env", x.atStart, o);
    else put("gen", x.general, o);
  }
  // ordem: as subsecoes declaradas primeiro, depois as de sobra
  const order = [...tab.subs.map((s) => `s:${s.t.en}`)];
  const list = [...out.values()].sort((a, b) => {
    const ia = order.indexOf(a.key), ib = order.indexOf(b.key);
    return (ia < 0 ? 99 : ia) - (ib < 0 ? 99 : ib);
  });
  for (const s of list) {
    const w = s.opts.filter((o) => o.access === "write");
    if (w.length > 1 && w.every((o) => o.restart)) s.hint = x.allRestart;
    if (s.opts.length > 1 && s.opts.every((o) => o.store === "env" || o.src === "env")) s.help = x.envSub;
  }
  return list;
}

/** Duas colunas equilibradas sem mudar a ordem (corte no ponto de menor diferenca). */
function splitCols(secs: Section[]): [Section[], Section[]] {
  const w = secs.map((s) => s.opts.length + 2.5);
  const total = w.reduce((a, b) => a + b, 0);
  let best = 0, bestD = total, acc = 0;
  for (let i = 1; i < secs.length; i++) {
    acc += w[i - 1];
    const d = Math.abs(total - 2 * acc);
    if (d < bestD) { bestD = d; best = i; }
  }
  // uma subsecao grande demais deixa um buraco: ela continua no topo da outra coluna (mesmo rotulo)
  if (bestD > 6 && total > 12) {
    let run = 0;
    for (let k = 0; k < secs.length; k++) {
      const s = secs[k];
      if (run + w[k] > total / 2 && s.opts.length >= 6 && !s.opts.some((o) => o.id === "settings:resolution")) {
        const cut = Math.max(1, Math.min(s.opts.length - 1, Math.round(total / 2 - run - 2.5 / 2)));
        const a: Section = { ...s, opts: s.opts.slice(0, cut), help: undefined };
        const b: Section = { ...s, key: `${s.key}:2`, opts: s.opts.slice(cut) };
        return [[...secs.slice(0, k), a], [b, ...secs.slice(k + 1)]];
      }
      run += w[k];
    }
  }
  if (best === 0) return [secs, []];
  return [secs.slice(0, best), secs.slice(best)];
}

type Ask =
  | { kind: "lower"; o: OptDef; v: string }
  | { kind: "profile"; o: OptDef; v: string }
  | { kind: "reset"; o: OptDef }
  | { kind: "undo"; o: OptDef; v: string | null }
  | { kind: "group"; name: string; ids: string[] }
  | { kind: "ultra"; list: { o: OptDef; from: string | null; to: Level }[]; low: boolean }
  | { kind: "ultraUndo"; ids: string[] }
  | { kind: "visual"; key: VisualKey; list: { o: OptDef; from: string | null; to: string | null }[]; skipped: number }
  | { kind: "visualUndo"; ids: string[] }
  | { kind: "quality"; o: OptDef; v: string };

/** Por que esta opcao nao pode ser escrita agora (null: pode). */
function blocked(o: OptDef, s: OptionsStatus | null, x: PageTxt): string | null {
  if (!s) return "";
  if (s.running) return x.running;
  if (s.kit_busy) return x.busy;
  // o modo do upscaler nao faz nada com o upscaler do titulo (off): nenhum modo para escolher
  if (o.key === "upscaler_mode" && !upscalerModes(o, s.values["settings:upscaler"]?.current).length) return x.noUpscaler;
  if ((o.store === "env" || o.store === "intro") && !s.kit_state) return x.noKit;
  if (o.store === "env" && !s.medir) return x.noMedir;
  return null;
}

/** O valor `cur` ja e o alvo de um visual (null = Padrao: sem escolha). */
function atTarget(o: OptDef, cur: string | null | undefined, to: string | null): boolean {
  return to === null ? chosen(o, cur) === null : sameValue(chosen(o, cur), to);
}

/** O que um visual muda agora: as opcoes que a tela grava (mesmos bloqueios das linhas) e fora do alvo;
 *  `skipped` conta as que precisariam mudar e nao podem ser gravadas agora (kit, tweak ligado, bloqueio). */
function visualPlan(key: VisualKey, s: OptionsStatus, x: PageTxt): { list: { o: OptDef; from: string | null; to: string | null }[]; skipped: number } {
  const list: { o: OptDef; from: string | null; to: string | null }[] = [];
  let skipped = 0;
  for (const [id, to] of Object.entries(VISUAL[key])) {
    const o = OPT_BY_ID.get(id);
    if (!o) { skipped++; continue; }
    const from = s.values[id]?.current ?? null;
    if (atTarget(o, from, to)) continue;
    let ok = canWrite(o, s) && !blocked(o, s, x);
    if (ok && to !== null) {
      const v = checkValue(o, to, s.builds ?? []);
      const vals = offered(o, s).rule?.values;
      ok = v !== null && (!vals?.length || vals.includes(v));
    }
    if (ok) list.push({ o, from, to }); else skipped++;
  }
  return { list, skipped };
}

/** O visual que bate com o estado de agora (so as opcoes que esta tela grava contam), ou null. */
function visualNow(s: OptionsStatus): VisualKey | null {
  return VISUAL_KEYS.find((k) => Object.entries(VISUAL[k]).every(([id, to]) => {
    const o = OPT_BY_ID.get(id);
    if (!o || (o.access !== "write" && !kitFree(o))) return true;
    return atTarget(o, s.values[id]?.current, to);
  })) ?? null;
}

function helpText(o: OptDef, lang: Lang, x: PageTxt, cur: string | null, showCur: boolean, auto: string | null = null): string {
  const h = x.help;
  const imp = [o.impact.quality && `${h.q}: ${tx(o.impact.quality, lang)}`, o.impact.performance && `${h.p}: ${tx(o.impact.performance, lang)}`, o.impact.latency && `${h.l}: ${tx(o.impact.latency, lang)}`].filter(Boolean).join("; ");
  const vals = o.rule?.values?.length ? o.rule.values.join(", ") : o.rule?.num ? rangeText(o.rule, lang) : o.rule?.keys ? x.keysHint : "";
  const marks = [o.native && x.b.native, o.restart && x.b.restart, o.nvidia && !NV_MIXED.has(o.id) && x.b.nvidia, o.amd && x.b.amd, o.store === "env" && x.b.env, o.latency && x.b.latency, o.lowers && x.b.lowers, o.section === "experimental" && x.b.exp].filter(Boolean).join(" · ");
  const alias = (ALIAS[o.id] ?? []).map((id) => OPT_BY_ID.get(id)).filter((a): a is OptDef => !!a)
    .map((a) => tx(a.label, lang));
  const c = chosen(o, cur);
  return [
    tx(o.desc, lang),
    showCur ? `${x.current}: ${c !== null ? valLabel(c, x, false) : auto !== null ? autoText(o, auto, x) : x.notSet} · ${x.def}: ${tx(o.def, lang)}` : `${x.def}: ${tx(o.def, lang)}`,
    alias.length > 0 && `${x.alsoFrom}: ${alias.join("; ")}`,
    o.apply && `${h.apply}: ${tx(o.apply, lang)}`,
    imp && `${h.impact}: ${imp}`,
    vals && `${h.values}: ${vals}`,
    o.gpu && `${h.gpu}: ${tx(o.gpu, lang)}`,
    o.f10 && `${h.f10}: ${tx(o.f10, lang)}`,
    // bastidor fica fora: variavel de abertura (LARP_*), chave de linha de comando, arquivo e ordem de quem vale
    // (o campo prec do catalogo) nao vao para o jogador; o selo "opcao de abertura" ja diz o que importa
    o.risk && `${h.risk}: ${tx(o.risk, lang)}`,
    o.conf && `${h.conf}: ${tx(o.conf, lang)}`,
    marks,
  ].filter(Boolean).join("\n\n");
}

function matches(o: OptDef, q: string): boolean {
  const s = q.toLowerCase();
  const all = [o, ...(ALIAS[o.id] ?? []).map((id) => OPT_BY_ID.get(id)).filter((a): a is OptDef => !!a)];
  return all.some((a) => [a.label.pt, a.label.en, a.key, a.env ?? "", a.desc.pt, a.desc.en].some((t) => t.toLowerCase().includes(s)));
}

/** "Automático: ligado nesta placa": o valor que a abertura poe sozinha numa linha sem escolha (auto_value). */
function autoText(o: OptDef, v: string, x: PageTxt): string {
  const bool = (o.rule?.values ?? []).includes("0");
  return x.autoNow.byVal[`${o.id}=${v}`] ?? tpl(x.autoNow.is, { v: valLabel(v, x, bool) });
}

/** Nome legivel de um valor do catalogo (off/on, 0/1 de liga-desliga, auto, default). */
function valLabel(v: string, x: PageTxt, bool: boolean): string {
  if (v === "off" || v === "Off" || (bool && v === "0")) return x.off;
  if (v === "on" || (bool && v === "1")) return x.on;
  if (v === "auto") return x.auto;
  if (v === "default") return x.dflt;
  return x.words[v] ?? v;
}

/** "1920x1080" -> "1080p" (ultrawide marcado) + "1920 x 1080". */
function resName(v: string, x: PageTxt): { n: string; d: string } {
  const m = /^(\d+)x(\d+)$/.exec(v);
  if (!m) return { n: v, d: "" };
  const w = Number(m[1]), h = Number(m[2]);
  const tag = w / h > 3 ? ` ${x.superUltra}` : w / h > 2 ? ` ${x.ultra}` : "";
  return { n: `${h}p${tag}`, d: `${w} × ${h}` };
}

/** `essentialsOnly`: so o topo "Essenciais" (com o Aplicar RECOMENDADAS), para o topo de Tecnologias. */
export function LarpOptions({ essentialsOnly = false }: { essentialsOnly?: boolean } = {}) {
  const { lang } = useI18n();
  const { toast, setTab, kitBusy, game, track, refreshKit, prefs, refreshPrefs, info } = useStore();
  const rtMode: RtMode = prefs?.rt_mode ?? "auto";
  const x = TXT[lang];
  const [stRaw, setSt] = useState<OptionsStatus | null>(null);
  // ação do kit ou jogo abertos agora (estado ao vivo do launcher): trava os controles na hora, sem esperar erro do backend
  const st = useMemo(() => (stRaw ? { ...stRaw, kit_busy: stRaw.kit_busy || kitBusy, running: stRaw.running || game.running } : null), [stRaw, kitBusy, game.running]);
  const [loading, setLoading] = useState(true);
  const [ti, setTi] = useState(0);
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const [warmSeen, setWarmSeen] = useState(() => typeof localStorage !== "undefined" && localStorage.getItem(WARM_KEY) === "1");

  const [pad, setPad] = useState<PadSdl | null>(null);
  // FSR e DLSS na pasta bin: sem nenhum dos dois, um aviso nas linhas de geracao de quadros e nitidez
  const [noFgLibs, setNoFgLibs] = useState(false);
  useEffect(() => {
    void api.pkgStatus().then((items) => {
      const libs = items.filter((i) => i.id === "fsr" || i.id === "dlss");
      setNoFgLibs(libs.length > 0 && libs.every((i) => i.status === "missing"));
    }, () => undefined);
  }, [kitBusy]);
  const loadPad = useCallback(() => { void api.padsdlStatus().then(setPad, () => undefined); }, []);
  // so a leitura pedida por ultimo entra na tela: uma que comecou antes de uma escrita e chegou depois
  // traria o valor antigo de volta (a selecao "voltava" ate trocar de aba)
  const seq = useRef(0);
  const load = useCallback(async () => {
    const n = ++seq.current;
    setLoading(true);
    let v: OptionsStatus | null = null;
    try { v = await readOptions(); } catch { v = null; }
    // so a leitura pedida por ultimo decide: uma descartada nao apaga o esqueleto (com st nulo viraria "nao pronta")
    if (n !== seq.current) return;
    setSt(v);
    loadPad();
    setLoading(false);
  }, [loadPad]);
  useEffect(() => { void load(); }, [load]);
  // quando a ação do kit termina, relê os arquivos (ela pode ter mudado opções)
  const wasBusy = useRef(kitBusy);
  useEffect(() => { if (wasBusy.current && !kitBusy) void load(); wasBusy.current = kitBusy; }, [kitBusy, load]);
  // o Aplicar RECOMENDADAS grava a qualidade por fora: relê
  useEffect(() => {
    const on = () => void load();
    window.addEventListener(OPTIONS_CHANGED, on);
    return () => window.removeEventListener(OPTIONS_CHANGED, on);
  }, [load]);

  const label = (o: OptDef) => tx(o.label, lang);
  const query = q.trim();
  const tab = TABS[ti];
  // as variaveis so da build nativa do kit (XeSS) aparecem so com ela no bin\larp.exe; as lidas so por
  // algumas builds (rc.4, nativa D/E) so com uma delas (Status.builds, options.rs build_tokens)
  const nat = !!st?.native;
  const toks = (st?.builds ?? []).join(",");
  const vendor = st?.gpu_vendor ?? "";
  const vis = useMemo(() => {
    const have = toks ? toks.split(",") : [];
    return OPTS.filter((o) => (!o.native || nat) && (!o.builds?.length || o.builds.some((b) => have.includes(b))) && !ALIASED.has(o.id)
      && !(AMD_ONLY.has(o.id) && vendor !== "amd"));
  }, [nat, toks, vendor]);
  const shown = useMemo(() => {
    if (query) return vis.filter((o) => matches(o, query));
    const hide = basicHides(vendor, vis.some((o) => o.id === "settings:antilag2"));
    return vis.filter((o) => tab.has(o) && !(tab.key === "basic" && hide.includes(o.id)));
  }, [query, tab, vis, vendor]);
  const isMod = (o: OptDef) => canWrite(o, st) && !!st?.values[o.id]?.modified;
  const modifiedIn = (t: TabDef) => vis.filter((o) => t.has(o) && isMod(o)).length;

  const sections = useMemo<Section[]>(() => {
    if (!query) return sectionsOf(tab, shown, lang, x);
    // busca: uma subsecao por aba, na ordem das abas
    return TABS.map((t) => ({ key: t.key, title: tx(t.label, lang), opts: shown.filter(t.has) })).filter((s) => s.opts.length);
  }, [query, tab, shown, lang, x]);
  const [colA, colB] = !query && tab.fixed ? [sections.filter((s) => s.col !== 1), sections.filter((s) => s.col === 1)] : splitCols(sections);

  /** Aplica o resultado de uma escrita: ja (otimista, o que o pedido diz), depois o que o backend devolve
   *  e por fim uma releitura dos arquivos, para nenhum controle ficar com o valor antigo. */
  const optimistic = (changes: OptChange[]) => setSt((s) => {
    if (!s) return s;
    const values = { ...s.values };
    for (const c of changes) {
      const v = values[c.id];
      if (c.op === "set") values[c.id] = { current: c.value, modified: true, undo: true, undo_value: v?.current ?? null };
      else if (c.op === "default") values[c.id] = { current: null, modified: false, undo: true, undo_value: v?.current ?? null };
      else if (v) values[c.id] = { current: v.undo_value, modified: !!v.undo_value && v.undo_value !== "default", undo: false, undo_value: null };
    }
    return { ...s, values };
  });
  const run = async (id: string, p: () => Promise<OptionsStatus>, ok: string, changes: OptChange[] = []): Promise<boolean> => {
    setBusy(id);
    const before = stRaw;
    // nenhuma leitura de antes da escrita entra mais na tela
    seq.current++;
    if (changes.length) optimistic(changes);
    let done = false;
    try {
      const r = await p();
      seq.current++;
      setSt(r);
      invalidateOptions();
      toast(ok, "ok");
      // releitura fresca aqui (ouvinte abaixo) e no Aplicar RECOMENDADAS da mesma tela
      window.dispatchEvent(new Event(OPTIONS_CHANGED));
      // em Tecnologias o estado do kit (ajuste de desempenho, qualidade) aparece junto: rele tambem
      if (essentialsOnly) void refreshKit();
      done = true;
    } catch { invalidateOptions(); if (before) setSt(before); await load(); }
    setBusy(null);
    return done;
  };
  const setValue = (o: OptDef, v: string, confirmed = false) => {
    const val = checkValue(o, v, st?.builds ?? []);
    if (val === null) { toast(`${x.invalid}: ${v}`, "warn"); return; }
    if (lowersTo(o, st?.values[o.id]?.current, val) && !confirmed) { setAsk({ kind: "lower", o, v: val }); return; }
    // o perfil de teclas reescreve todas as teclas do controls.ini (como o F10): confirma antes
    if (o.id === PROFILE_OPT && val !== "custom" && !confirmed) { setAsk({ kind: "profile", o, v: val }); return; }
    void run(o.id, () => api.optionsSet(o.id, val), tpl(o.store === "env" ? x.savedEnv : x.saved, { o: label(o), v: valLabel(val, x, false) }), [{ id: o.id, op: "set", value: val }]);
  };
  /** A escolha "Padrão" de um controle: tira a escolha (como "Restaurar padrão", sem perguntar; Desfazer volta). */
  const clearValue = (o: OptDef) => {
    if (chosen(o, st?.values[o.id]?.current) === null) return;
    void run(o.id, () => api.optionsReset([o.id], "default"), x.restored, [{ id: o.id, op: "default" }]);
  };
  const batch = (key: string, changes: OptChange[], ok: string) => run(key, () => api.optionsApply(changes), ok, changes);
  // o ultimo lote do "Qualidade ultra": id -> alvo gravado (o desfazer confere que cada um ainda esta no alvo)
  const [ultraBatch, setUltraBatch] = useState<Record<string, string | null>>(() => parseBatch(localStorage.getItem(ULTRA_KEY)));
  const keepUltra = (b: Record<string, string | null>) => {
    setUltraBatch(b);
    if (Object.keys(b).length) localStorage.setItem(ULTRA_KEY, JSON.stringify(b)); else localStorage.removeItem(ULTRA_KEY);
  };
  // o ultimo lote do seletor Visual (id -> alvo, null = Padrao), para o desfazer em lote
  const [visualBatch, setVisualBatch] = useState<Record<string, string | null>>(() => parseBatch(localStorage.getItem(VISUAL_KEY)));
  const keepVisual = (b: Record<string, string | null>) => {
    setVisualBatch(b);
    if (Object.keys(b).length) localStorage.setItem(VISUAL_KEY, JSON.stringify(b)); else localStorage.removeItem(VISUAL_KEY);
  };
  const doAsk = async () => {
    if (!ask) return;
    const a = ask;
    setAsk(null);
    if (a.kind === "lower" || a.kind === "profile") setValue(a.o, a.v, true);
    else if (a.kind === "quality") {
      // a qualidade presa pelo tweak desempenho: desliga o tweak pelo kit (copia antes) e grava a escolha
      setBusy(a.o.id);
      const r = await track(() => api.kitTweak("desempenho", false));
      setBusy(null);
      // sem resultado o erro ja foi para o toast (api): so o aviso amarelo quando o kit respondeu que nao
      if (!r?.ok) { if (r) toast(x.ess.qFail, "warn"); await load(); return; }
      void refreshKit();
      const saved = await run(a.o.id, () => api.optionsSet(a.o.id, a.v), tpl(x.ess.qDone, { v: valLabel(a.v, x, false) }), [{ id: a.o.id, op: "set", value: a.v }]);
      // a qualidade nao gravou: o tweak volta a ficar ligado, como estava antes do pedido
      if (!saved) { await track(() => api.kitTweak("desempenho", true)); void refreshKit(); await load(); }
    }
    else if (a.kind === "reset") await run(a.o.id, () => api.optionsReset([a.o.id], "default"), x.restored, [{ id: a.o.id, op: "default" }]);
    else if (a.kind === "undo") await run(a.o.id, () => api.optionsReset([a.o.id], "previous"), x.undone, [{ id: a.o.id, op: "previous" }]);
    else if (a.kind === "ultra") {
      const ch = a.list.map((c) => ({ id: c.o.id, op: "set" as const, value: c.to }));
      // so guarda o lote se a escrita valeu
      if (await run("ultra", () => api.optionsApply(ch), tpl(x.ult.done, { n: ch.length }), ch)) keepUltra(Object.fromEntries(ch.map((c) => [c.id, c.value])));
    } else if (a.kind === "ultraUndo") {
      const ch = a.ids.map((id) => ({ id, op: "previous" as const }));
      if (await run("ultra", () => api.optionsApply(ch), x.ult.undone, ch)) keepUltra({});
    } else if (a.kind === "visual") {
      const ch: OptChange[] = a.list.map((c) => (c.to === null ? { id: c.o.id, op: "default" as const } : { id: c.o.id, op: "set" as const, value: c.to }));
      const name = x.vis.names[a.key];
      const left = a.skipped === 1 ? x.vis.skippedOne : a.skipped > 1 ? tpl(x.vis.skippedN, { k: a.skipped }) : "";
      const msg = [tpl(x.vis.done, { v: name, n: ch.length }), left].filter(Boolean).join(". ");
      if (await run("visual", () => api.optionsApply(ch), msg, ch)) keepVisual(Object.fromEntries(a.list.map((c) => [c.o.id, c.to])));
    } else if (a.kind === "visualUndo") {
      const ch = a.ids.map((id) => ({ id, op: "previous" as const }));
      if (await run("visual", () => api.optionsApply(ch), x.vis.undone, ch)) keepVisual({});
    } else await run(`tab:${a.name}`, () => api.optionsReset(a.ids, "default"), x.restored, a.ids.map((id) => ({ id, op: "default" as const })));
  };

  const envAny = shown.some((o) => o.store === "env");
  const tabIds = vis.filter((o) => tab.has(o) && isMod(o)).map((o) => o.id);
  const banner = st?.running ? x.running : st?.kit_busy ? x.busy : null;
  // dentro de Tecnologias (essentialsOnly) o link "Abrir Tecnologias" apontaria para a mesma pagina: some
  const goTech = essentialsOnly ? undefined : () => setTab("tech");

  const rowProps = { st: st!, x, lang, busy: busy !== null, onSet: setValue, onClear: clearValue, onAsk: setAsk, goTech, onBatch: batch, noFgLibs };

  // "Qualidade ultra": predefinicao no cabecalho de Qualidade (Graficos), um alvo por opcao (o pesado em alto,
  // texturas em alto com menos de 10 GB); so sobe o que esta abaixo do alvo. Desfazer volta o lote inteiro
  const vramMb = info?.vram_mb ?? null;
  const ultraTodo = st
    ? ULTRA_OPTS.map((o) => ({ o, from: st.values[o.id]?.current ?? null, to: ultraTarget(o.key, vramMb) })).filter((c) => needsRaise(c.from, c.to))
    : [];
  const ultraWhy = ULTRA_OPTS.length ? blocked(ULTRA_OPTS[0], st, x) : "";
  const ultraIds = Object.keys(ultraBatch);
  const ultraUndoable = !!st && ultraIds.length > 0 && ultraIds.every((id) => st.values[id]?.undo && (st.values[id]?.current ?? null) === ultraBatch[id]);
  // seletor "Visual": aplica pelo mesmo lote com desfazer; o que bate com o estado de agora fica destacado
  const visNow = st ? visualNow(st) : null;
  const visualIds = Object.keys(visualBatch);
  const visualUndoable = !!st && visualIds.length > 0 && visualIds.every((id) => {
    const o = OPT_BY_ID.get(id);
    return !!o && !!st.values[id]?.undo && atTarget(o, st.values[id]?.current, visualBatch[id]);
  });
  const pickVisual = (k: VisualKey) => {
    if (!st) return;
    const p = visualPlan(k, st, x);
    if (!p.list.length) {
      toast(p.skipped === 1 ? x.vis.skippedOne : p.skipped > 1 ? tpl(x.vis.skippedN, { k: p.skipped }) : tpl(x.vis.none, { v: x.vis.names[k] }), p.skipped ? "warn" : "ok");
      return;
    }
    setAsk({ kind: "visual", key: k, ...p });
  };
  const ultraHead = (
    <span className="opt-preset">
      <span className="opt-vis" role="group" aria-label={x.vis.label}>
        <span className="opt-vis-l"><Eye size={12} aria-hidden />{x.vis.label}</span>
        {VISUAL_KEYS.map((k) => (
          <button
            key={k} type="button" className={`opt-pbtn${visNow === k ? " on" : ""}`} aria-pressed={visNow === k}
            disabled={!!ultraWhy || !!busy} title={ultraWhy || (visNow === k ? `${x.vis.tips[k]} ${x.vis.now}` : x.vis.tips[k])}
            onClick={() => pickVisual(k)}
          >
            {x.vis.names[k]}
          </button>
        ))}
      </span>
      {visualUndoable && (
        <button type="button" className="opt-pbtn" disabled={!!ultraWhy || !!busy} onClick={() => setAsk({ kind: "visualUndo", ids: visualIds })}>
          <Undo2 size={12} aria-hidden />{x.vis.undo}
        </button>
      )}
      {ultraUndoable && (
        <button type="button" className="opt-pbtn" disabled={!!ultraWhy || !!busy} onClick={() => setAsk({ kind: "ultraUndo", ids: ultraIds })}>
          <Undo2 size={12} aria-hidden />{x.ult.undo}
        </button>
      )}
      <button
        type="button" className="opt-pbtn" disabled={!!ultraWhy || !!busy || !ultraTodo.length}
        title={ultraWhy || (!ultraTodo.length ? x.ult.none : x.ult.tip)}
        onClick={() => setAsk({ kind: "ultra", list: ultraTodo, low: lowVram(vramMb) })}
      >
        <Sparkles size={12} aria-hidden />{x.ult.btn}
      </button>
    </span>
  );
  const headFor = (key: string) => (!query && tab.key === "gfx" && key === "s:Quality" ? ultraHead : undefined);
  // uma linha discreta abaixo do grupo que tem os ícones de botão (menu:prompts)
  const padLine = !pad ? null : pad.installed ? (pad.version ? tpl(x.pad.ok, { v: pad.version }) : x.pad.okNoVer) : pad.state === "foreign" && pad.wanted ? x.pad.foreign : null;
  const footFor = (s: Section) => (padLine && s.opts.some((o) => o.id === "menu:prompts") ? <p className="help-p">{padLine}</p> : undefined);

  // o que todo mundo quer, no topo (como o Clancy): resolucao, janela, upscaler, qualidade, FPS; e o
  // Aplicar RECOMENDADAS para esta maquina. Os mesmos controles das abas, com o mesmo Desfazer.
  const essentials = !query && st ? (
    <section className="pane opts-pane opts-ess" aria-label={x.ess.title}>
      <div className="opts-sec">
        <div className="lbl">
          <h2>{x.ess.title}</h2>
          <span className="lbl-hint">{x.ess.hint}</span>
          {/* em Tecnologias o botao ja esta no cabecalho da pagina */}
          {!essentialsOnly && <span className="opt-preset"><ApplyRecommended /></span>}
        </div>
        <div className="opt-rows">
          {ESSENTIALS.map((id) => OPT_BY_ID.get(id)).filter((o): o is OptDef => !!o && vis.includes(o)).map((o) => {
            if (o.id === FPS_OPT) return <FpsRow key={o.id} {...rowProps} />;
            // qualidade presa pelo tweak desempenho: escolhe aqui mesmo, o tweak desliga depois de confirmar
            if (kitFree(o) && st.tweak_on) {
              return <OptRow key={o.id} o={o} hideRestart={false} {...rowProps} st={{ ...st, tweak_on: false }} kitLine={x.ess.tweakLine} onSet={(oo, v) => setAsk({ kind: "quality", o: oo, v })} />;
            }
            return <OptRow key={o.id} o={o} hideRestart={false} {...rowProps} />;
          })}
          <RtRow st={st} x={x} busy={busy !== null} mode={rtMode}
            onPick={(m) => void run("rt", () => api.rtSetMode(m), tpl(x.rt.saved, { v: x.rt[m] })).then(() => refreshPrefs())} />
        </div>
      </div>
    </section>
  ) : null;
  const askModal = ask ? (
    <Modal
      title={ask.kind === "lower" ? x.lowerTitle : ask.kind === "profile" ? x.prof.title : ask.kind === "reset" ? x.resetOneTitle : ask.kind === "undo" ? x.undoTitle
        : ask.kind === "ultra" ? x.ult.title : ask.kind === "ultraUndo" ? x.ult.undoTitle : ask.kind === "visual" ? tpl(x.vis.title, { v: x.vis.names[ask.key] })
        : ask.kind === "visualUndo" ? x.vis.undoTitle : ask.kind === "quality" ? x.ess.qTitle : x.resetGroupTitle}
      onClose={() => setAsk(null)}
      onConfirm={() => void doAsk()}
      confirmLabel={ask.kind === "quality" ? x.ess.qOk : ask.kind === "lower" ? x.lowerOk : ask.kind === "profile" ? x.prof.ok : ask.kind === "undo" || ask.kind === "ultraUndo" || ask.kind === "visualUndo" ? x.undo : ask.kind === "ultra" ? x.ult.ok : ask.kind === "visual" ? x.vis.ok : x.reset}
      tone={ask.kind === "lower" || ask.kind === "ultra" ? "warn" : "normal"}
      enterConfirms
    >
      <p>
        {ask.kind === "lower" && tpl(x.lowerLead, { o: label(ask.o), v: ask.v, q: tx(ask.o.impact.quality, lang) || tx(ask.o.risk, lang) })}
        {ask.kind === "profile" && `${valLabel(ask.v, x, false)}: ${ask.v === "modern" ? x.prof.modern : ask.v === "classic" ? x.prof.classic : x.prof.custom} ${x.undoHint}`}
        {ask.kind === "reset" && tpl(x.resetOneLead, { o: label(ask.o), d: tx(ask.o.def, lang), c: st?.values[ask.o.id]?.current ?? x.notSet })}
        {ask.kind === "reset" && ask.o.id === PROFILE_OPT && ` ${x.prof.classic}`}
        {ask.kind === "undo" && tpl(x.undoLead, { o: label(ask.o), v: ask.v ?? x.larpDefault })}
        {ask.kind === "group" && tpl(x.resetGroupLead, { n: ask.ids.length, g: ask.name })}
        {ask.kind === "ultra" && tpl(x.ult.lead, { n: ask.list.length })}
        {ask.kind === "ultraUndo" && tpl(x.ult.undoLead, { n: ask.ids.length })}
        {ask.kind === "visual" && tpl(x.vis.lead, { n: ask.list.length, v: x.vis.names[ask.key] })}
        {ask.kind === "visualUndo" && tpl(x.vis.undoLead, { n: ask.ids.length })}
        {ask.kind === "quality" && tpl(x.ess.qLead, { v: valLabel(ask.v, x, false) })}
      </p>
      {ask.kind === "ultra" && (
        <>
          {ask.low && <p>{x.ult.lowVram}</p>}
          <p className="opts-lat">{x.ult.impact}</p>
          <ul className="opt-changes">
            {ask.list.map(({ o, from, to }) => (
              <li key={o.id}>
                <span>{label(o)}</span>
                <span className="opt-chg"><i>{from === null || from === "default" ? x.ult.titleDef : valLabel(from, x, false)}</i> <ArrowRight size={11} aria-hidden /> <b>{valLabel(to, x, false)}</b></span>
              </li>
            ))}
          </ul>
        </>
      )}
      {ask.kind === "visual" && (
        <>
          {ask.skipped > 0 && <p className="opts-lat">{ask.skipped === 1 ? x.vis.skippedOne : tpl(x.vis.skippedN, { k: ask.skipped })}</p>}
          <ul className="opt-changes">
            {ask.list.map(({ o, from, to }) => (
              <li key={o.id}>
                <span>{label(o)}</span>
                <span className="opt-chg"><i>{chosen(o, from) === null ? x.ult.titleDef : valLabel(from as string, x, false)}</i> <ArrowRight size={11} aria-hidden /> <b>{to === null ? x.ult.titleDef : valLabel(to, x, false)}</b></span>
              </li>
            ))}
          </ul>
        </>
      )}
      {ask.kind === "lower" && ask.o.latency && <p className="opts-lat">{tpl(x.latencyNote, { l: tx(ask.o.impact.latency, lang) })}</p>}
    </Modal>
  ) : null;
  if (essentialsOnly) return <div className="opts opts-embed">{essentials}{askModal}</div>;

  return (
    <div className="opts">
      <PageHead title={x.title} sub={x.sub} />

      {essentials}

      <div className="opts-bar">
        <ScrollTabs
          className={`opts-tabs${query ? " dim" : ""}`} label={x.tabs} prevLabel={x.tabsPrev} nextLabel={x.tabsNext}
          active={query ? -1 : ti} onPick={(i) => { setTi(i); setQ(""); }}
          tabs={TABS.map((t) => {
            const n = modifiedIn(t);
            const Ico = t.icon;
            return {
              key: t.key, className: t.tone,
              content: (
                <>
                  <Ico size={14} aria-hidden />
                  <span>{tx(t.label, lang)}</span>
                  {n > 0 && <span className="opts-n" title={tpl(x.modifiedN, { n })}>{n}<span className="sr-only"> {tpl(x.modifiedN, { n })}</span></span>}
                </>
              ),
            };
          })}
        />
        <div className="opts-tools">
          <label className="opts-search">
            <Search size={14} aria-hidden />
            <input type="search" value={q} placeholder={x.search} aria-label={x.search} onChange={(e) => setQ(e.target.value)} />
          </label>
          <button type="button" className="opts-icon" onClick={() => { invalidateOptions(); void load(); }} disabled={loading} aria-label={x.refresh} title={x.refresh}>
            <RefreshCw size={14} aria-hidden className={loading ? "spinning" : undefined} />
          </button>
        </div>
      </div>

      {banner && (st?.kit_busy && !st.running
        ? <p className="opts-banner wait" role="status" aria-live="polite"><Loader2 size={14} className="spinning" aria-hidden />{x.busy}</p>
        : <p className="opts-banner bad" role="status">{banner}</p>)}
      {st && envAny && st.kit_state && !st.medir && <p className="opts-banner">{x.noMedir}</p>}
      {!query && tab.tone === "exp" && <p className="opts-banner">{x.expWarn}</p>}
      {!query && tab.tone === "dev" && <p className="opts-banner muted">{x.devWarn}</p>}

      {(envAny || query) && st && !warmSeen && (
        <div className="opts-warm" role="note">
          <TriangleAlert size={15} aria-hidden />
          <div><b>{x.warmTitle}</b><span>{x.warm}</span></div>
          <button type="button" className="btn sub sm" onClick={() => { localStorage.setItem(WARM_KEY, "1"); setWarmSeen(true); }}>{x.warmOk}</button>
        </div>
      )}

      <div className="opts-meta">
        {query ? (
          <span className="opts-found">{shown.length ? tpl(x.results, { n: shown.length }) : x.noResults}</span>
        ) : (
          <span className="opts-legend" aria-hidden>
            <span className="opt-mk rs"><RotateCw size={11} /></span> {x.legend.split(" · ")[0]}
            <i /><span className="opt-mk lat">{x.mkLat}</span> {x.legend.split(" · ")[1]}
            <i /><span className="opt-mk low">{x.mkLow}</span> {x.legend.split(" · ")[2]}
            <i /><b className="opt-pdot" /> {x.defMark}
          </span>
        )}
        {st && (envAny || query) && (
          <span className={`opts-envline${st.kit_state ? "" : " warn"}`}>
            {!st.kit_state ? x.noKit : st.env_active.length ? tpl(x.envLine, { list: st.env_active.map((e) => envLabel(e, lang)).join(" · ") }) : x.envNone}
          </span>
        )}
        {!query && st && tabIds.length > 0 && (
          <button type="button" className="btn sub sm opts-gbtn" disabled={!!banner || !!busy}
            onClick={() => setAsk({ kind: "group", name: tx(tab.label, lang), ids: tabIds })}>
            <RotateCcw size={13} aria-hidden />{x.resetGroup}
          </button>
        )}
      </div>

      {!query && tab.key === "perf" && st && <AutoTunePane running={st.running} />}

      {!st ? (loading ? <Skeleton h={300} /> : <Pane><NotReady /></Pane>) : sections.length > 0 && (
        <div className="panes opts-panes" role={query ? undefined : "tabpanel"} aria-label={query ? undefined : tx(tab.label, lang)}>
          {[colA, colB].filter((c) => c.length).map((col, ci) => (
            <div className="col" key={ci}>
              <section className="pane opts-pane">
                {col.map((s) => <SectionView key={s.key} s={s} head={headFor(s.key)} foot={footFor(s)} {...rowProps} />)}
              </section>
            </div>
          ))}
        </div>
      )}

      {askModal}
    </div>
  );
}

type RowProps = {
  st: OptionsStatus; x: PageTxt; lang: Lang; busy: boolean;
  onSet: (o: OptDef, v: string) => void; onClear: (o: OptDef) => void; onAsk: (a: Ask) => void; goTech?: () => void;
  onBatch: (key: string, changes: OptChange[], ok: string) => void;
  /** Nem o pacote FSR nem o DLSS na pasta bin (so um aviso: nada fica bloqueado, DLSS sozinho basta). */
  noFgLibs?: boolean;
};

function SectionView({ s, head, foot, ...p }: { s: Section; head?: ReactNode; foot?: ReactNode } & RowProps) {
  const res = s.opts.find((o) => o.id === "settings:resolution");
  // limite de FPS: options.ini (30/40/60/120/240) e a variavel livre numa linha so
  const fpsPair = s.opts.some((o) => o.id === FPS_OPT) && s.opts.some((o) => o.id === FPS_ENV);
  const rest = s.opts.filter((o) => o !== res && !(fpsPair && o.id === FPS_ENV));
  const allRestart = !!s.hint;
  return (
    <div className="opts-sec">
      <div className="lbl">
        <h2>{s.title}</h2>
        {res ? <ResHint o={res} {...p} /> : s.hint && <span className="lbl-hint">{s.hint}</span>}
        {head}
      </div>
      {res && <ResBlock o={res} {...p} />}
      {rest.length > 0 && (
        <div className="opt-rows">
          {rest.map((o) => (fpsPair && o.id === FPS_OPT
            ? <FpsRow key={o.id} {...p} />
            : <OptRow key={o.id} o={o} hideRestart={allRestart} {...p} />))}
        </div>
      )}
      {s.help && <p className="help-p">{s.help}</p>}
      {foot}
    </div>
  );
}

/** Desfazer + restaurar: icones pequenos, aparecem no hover ou no foco da linha. */
function RowActs({ o, st, x, busy, onAsk, why }: { o: OptDef; why: string | null } & Pick<RowProps, "st" | "x" | "busy" | "onAsk">) {
  const val = st.values[o.id];
  if (!canWrite(o, st) || (!val?.undo && !val?.modified)) return null;
  const dis = !!why || busy;
  return (
    <span className="opt-acts">
      {val?.undo && (
        <button type="button" className="opts-icon sm" disabled={dis} title={x.undo} aria-label={`${x.undo}: ${o.label.pt}`} onClick={() => onAsk({ kind: "undo", o, v: val.undo_value })}>
          <Undo2 size={13} aria-hidden />
        </button>
      )}
      {val?.modified && (
        <button type="button" className="opts-icon sm" disabled={dis} title={x.reset} aria-label={`${x.reset}: ${o.label.pt}`} onClick={() => onAsk({ kind: "reset", o })}>
          <RotateCcw size={13} aria-hidden />
        </button>
      )}
    </span>
  );
}

/** Opcoes marcadas NVIDIA no catalogo que tambem servem em outras placas: a marca vai so nos valores da NVIDIA
 *  (NV_VALUES), nunca na linha inteira. Quantos quadros gerados vale para FSR, XeSS e MVFG: sem marca nenhuma. */
const NV_MIXED = new Set(["settings:upscaler", "settings:frame_generator", "settings:frame_generation"]);
const NV_VALUES: Record<string, string[]> = { "settings:upscaler": ["dlss"], "settings:frame_generator": ["dlss"] };
/** Os valores da opcao que esta placa nao roda (DLSS fora da NVIDIA); vazio sem leitura da placa. */
function nvValuesNa(id: string, vendor: string): string[] {
  return vendor && vendor !== "nvidia" ? NV_VALUES[id] ?? [] : [];
}

/** A placa certa para a opcao: numa placa de outra marca, as so NVIDIA (DLSS, Reflex) dizem "nao disponivel
 *  nesta placa" e as so AMD (Anti-Lag 2) dizem "so AMD". Sem leitura da placa, so a marca "so AMD". */
function VendorMark({ o, vendor, x }: { o: OptDef; vendor: string; x: PageTxt }) {
  // linhas com escolhas de qualquer placa (Upscaler: FSR, XeSS...): so o valor da NVIDIA leva a marca (Control)
  if (o.nvidia && NV_MIXED.has(o.id)) return null;
  if (o.nvidia && vendor && vendor !== "nvidia") return <span className="opt-nat na" title={x.b.nvidia}>{x.b.nvidiaNa}</span>;
  if (o.amd && vendor !== "amd") return <span className="opt-nat" title={x.b.amd}>{x.b.amd}</span>;
  return null;
}

/** Um marcador so por linha: reduz grafico > latencia > reinicia (o resto fica no "?"). */
function Marker({ o, x, lang, hideRestart }: { o: OptDef; x: PageTxt; lang: Lang; hideRestart: boolean }) {
  if (o.access !== "write" && o.access !== "profile" && o.access !== "kit") return null;
  if (o.lowers) return <span className="opt-mk low" title={`${x.b.lowers}: ${tx(o.impact.quality, lang)}`}>{x.mkLow}</span>;
  if (o.latency) return <span className="opt-mk lat" title={tpl(x.latencyNote, { l: tx(o.impact.latency, lang) })}>{x.mkLat}</span>;
  if (o.restart && !hideRestart) return <span className="opt-mk rs" title={x.b.restart}><RotateCw size={11} aria-hidden /><span className="sr-only">{x.b.restart}</span></span>;
  return null;
}

function OptRow({ o, st, x, lang, busy, onSet, onClear, onAsk, goTech, hideRestart, kitLine, noFgLibs }: { o: OptDef; hideRestart: boolean; kitLine?: string } & RowProps) {
  const val = st.values[o.id];
  const cur = val?.current ?? null;
  // sem escolha do jogador: o que a abertura poe sozinha (placa, RAM, build); a linha mostra isso e nao "Padrão"
  const auto = chosen(o, cur) === null ? val?.auto_value ?? null : null;
  // uma linha de arquivo que o Ajuste automatico segura agora (autotune.rs): automatica, nao escolha do jogador nem do kit
  const tunedV = st.tuned?.[o.id];
  const tuned = tunedV != null && tunedV === cur ? tunedV : null;
  // a escolha do tweak do kit: grava como as outras com o tweak desligado
  const free = canWrite(o, st);
  const why = free ? blocked(o, st, x) : null;
  const note = st.notes[o.id];
  const showCur = free || READS.has(o.src);
  const mod = val?.modified && free && tuned === null;
  // observacoes: as curtas ficam embaixo do controle (uma linha); as longas vao para o "?"
  const extra = [o.note && tx(o.note, lang), o.nativeNote && st.native && tx(o.nativeNote, lang)].filter((s): s is string => !!s);
  const lines: ReactNode[] = [];
  if (note) lines.push(<span key="n" className="warn">{note[lang]}</span>);
  if (noFgLibs && FG_LIB_ROWS.has(o.id)) lines.push(<span key="fg" className="warn">{x.noFgLibs}</span>);
  if (o.access === "profile") lines.push(<span key="p">{x.profileNote}{goTech && <> <button type="button" className="opt-link" onClick={goTech}>{x.goTech}<ArrowRight size={12} aria-hidden /></button></>}</span>);
  if (tuned !== null) lines.push(<span key="tuned" className="opt-auto"><Sparkles size={12} aria-hidden />{tpl(x.autoNow.is, { v: `${fmtNum(tuned, lang)} MB` })}</span>);
  else if (o.access === "kit" && o.link && free) lines.push(<span key="k">{why === x.noUpscaler ? why : kitLine ?? x.kitFree}</span>);
  else if (o.access === "kit" && o.link) lines.push(<span key="k">{x.kitNote[o.link]}{goTech && <> <button type="button" className="opt-link" onClick={goTech}>{x.goTech}<ArrowRight size={12} aria-hidden /></button></>}</span>);
  const under = !lines.length ? extra.filter((s) => s.length <= SHORT_NOTE).slice(0, 1) : [];
  under.forEach((s, i) => lines.push(<span key={`o${i}`}>{s}</span>));
  if (auto !== null && free) lines.push(<span key="auto" className="opt-auto"><Sparkles size={12} aria-hidden />{autoText(o, auto, x)}</span>);
  const help = [helpText(o, lang, x, cur, showCur, auto), ...extra.filter((s) => !under.includes(s))].join("\n\n");
  return (
    <div className={`opt-row${mod ? " mod" : ""}${!free ? " ro" : ""}`}>
      <div className="opt-l">
        {mod && <span className="opt-dot" title={x.b.modified} aria-label={x.b.modified} />}
        <span className="opt-name">
          {tx(o.label, lang)}
          <span className="opt-tail">
            <Tooltip text={help} label={tx(o.label, lang)} />
            {o.builds?.length ? (
              <span className="opt-nat" title={tpl(x.buildsTip, { list: o.builds.map((b) => x.buildLong[b] ?? b).join(" / ") })}>{o.builds.map((b) => x.buildShort[b] ?? b).join(" / ")}</span>
            ) : o.native && <span className="opt-nat" title={x.nativeTip}>{x.b.native}</span>}
            <VendorMark o={o} vendor={st.gpu_vendor ?? ""} x={x} />
            <Marker o={o} x={x} lang={lang} hideRestart={hideRestart} />
          </span>
        </span>
        <RowActs o={o} st={st} x={x} busy={busy} onAsk={onAsk} why={why} />
      </div>
      <div className="opt-c" title={why || undefined}>
        {free
          ? <Control o={offered(o, st)} cur={cur} auto={auto} disabled={!!why || busy} x={x} lang={lang} onSet={(v) => onSet(o, v)} onClear={() => onClear(o)} na={nvValuesNa(o.id, st.gpu_vendor ?? "")} />
          : <ReadOnly o={o} cur={cur} x={x} st={st} lang={lang} />}
      </div>
      {lines.length > 0 && <div className="opt-sub">{lines}</div>}
    </div>
  );
}

/** Limite de FPS: 30/40/60/120/240 no options.ini (o launch.ps1 do pacote so aceita esses) ou um valor
 *  livre (1 a 1000) como LARP_FRAME_RATE na abertura, que vence o options.ini. Trocar de volta para
 *  uma escolha do arquivo tira a variavel no mesmo lote. */
/** "Ray tracing" (rt.rs): Automatico (padrao, segue a qualidade do upscaler), Ligado, Desligado. A escolha fica
 *  no launcher; o backend ajusta as linhas de ray tracing do jogo agora e de novo a cada Jogar. */
function RtRow({ st, x, busy, mode, onPick }: { st: OptionsStatus; x: PageTxt; busy: boolean; mode: RtMode; onPick: (m: RtMode) => void }) {
  const why = st.running ? x.running : st.kit_busy ? x.busy : null;
  const up = st.values["settings:upscaler"]?.current ?? null;
  const um = st.values["settings:upscaler_mode"]?.current ?? null;
  // como rt.rs auto_lowers: upscaler ligado em equilibrado/desempenho (ou no modo do jogo, desempenho)
  const lowers = up !== "off" && (um === null || ["", "default", "balanced", "performance", "ultra performance"].includes(um));
  const opts: PillOpt[] = (["auto", "on", "off"] as const).map((v) => ({ v, l: x.rt[v], dis: !!why || busy, d: v === "auto", title: x.rt[v] }));
  return (
    <div className={`opt-row${mode !== "auto" ? " mod" : ""}`}>
      <div className="opt-l">
        {mode !== "auto" && <span className="opt-dot" title={x.b.modified} aria-label={x.b.modified} />}
        <span className="opt-name">
          {x.rt.label}
          <span className="opt-tail"><Tooltip text={x.rt.help} label={x.rt.label} /></span>
        </span>
      </div>
      <div className="opt-c" title={why ?? undefined}>
        <Pills label={x.rt.label} defLabel={x.defMark} disabled={false} value={mode} options={opts} onPick={(v) => { if (v !== mode) onPick(v as RtMode); }} />
      </div>
      <div className="opt-sub">
        {mode === "off" ? <span className="warn"><TriangleAlert size={12} aria-hidden /> {x.rt.offWarn}</span>
          : mode === "auto" ? <span>{lowers ? x.rt.nowLow : x.rt.nowFull}</span> : <span>{x.rt.nowFull}</span>}
      </div>
    </div>
  );
}

function FpsRow({ st, x, lang, busy, onAsk, onBatch }: RowProps) {
  const oO = OPT_BY_ID.get(FPS_OPT)!;
  const oE = OPT_BY_ID.get(FPS_ENV)!;
  const optCur = chosen(oO, st.values[FPS_OPT]?.current);
  const envCur = chosen(oE, st.values[FPS_ENV]?.current);
  const optWhy = blocked(oO, st, x);
  const envWhy = blocked(oE, st, x);
  const [other, setOther] = useState(false);
  const [draft, setDraft] = useState(envCur ?? "");
  useEffect(() => { setDraft(envCur ?? ""); }, [envCur]);
  const eff = envCur ?? optCur ?? "60";
  const isOther = other || envCur !== null;
  const value = isOther ? "other" : eff;
  const lowDis = !!optWhy || busy || (envCur !== null && !!envWhy);
  const highDis = !!envWhy || busy;
  const ok = (v: string) => tpl(x.fps.saved, { v });
  const pick = (v: string) => {
    if (v === "other") { setOther(true); return; }
    setOther(false);
    if (FPS_FILE.includes(v)) {
      const ch: OptChange[] = [];
      if (optCur !== v) ch.push({ id: FPS_OPT, op: "set", value: v });
      if (envCur !== null) ch.push({ id: FPS_ENV, op: "default" });
      if (ch.length) onBatch(FPS_OPT, ch, ok(v));
    } else if (envCur !== v) onBatch(FPS_OPT, [{ id: FPS_ENV, op: "set", value: v }], ok(v));
  };
  const norm = checkValue(oE, draft);
  const go = () => { if (norm !== null && norm !== envCur && !highDis) { onBatch(FPS_OPT, [{ id: FPS_ENV, op: "set", value: norm }], ok(norm)); setOther(false); } };
  const mod = !!(st.values[FPS_OPT]?.modified || st.values[FPS_ENV]?.modified);
  const help = `${helpText(oO, lang, x, optCur, true)}\n\n${tx(oE.label, lang)}: ${tx(oE.desc, lang)}\n${x.current}: ${envCur ?? x.notSet}\n\n${x.fps.envNote}`;
  const fpsDef = defaultValue(oO) ?? "60";
  const opts = [
    ...FPS_FILE.map((v) => ({ v, l: v, dis: lowDis, d: v === fpsDef })),
    { v: "other", l: x.fps.other, dis: highDis },
  ];
  return (
    <div className={`opt-row${mod ? " mod" : ""}`}>
      <div className="opt-l">
        {mod && <span className="opt-dot" title={x.b.modified} aria-label={x.b.modified} />}
        <span className="opt-name">
          {tx(oO.label, lang)}
          <span className="opt-tail">
            <Tooltip text={help} label={tx(oO.label, lang)} />
            <span className="opt-mk lat" title={tpl(x.latencyNote, { l: tx(oO.impact.latency, lang) })}>{x.mkLat}</span>
          </span>
        </span>
        <RowActs o={oO} st={st} x={x} busy={busy} onAsk={onAsk} why={optWhy} />
        <RowActs o={oE} st={st} x={x} busy={busy} onAsk={onAsk} why={envWhy} />
      </div>
      <div className="opt-c" title={(optWhy || envWhy) ?? undefined}>
        <Pills label={tx(oO.label, lang)} defLabel={x.defMark} disabled={false} value={value} options={opts} onPick={(v) => { if (v !== value || v === "other") pick(v); }} />
      </div>
      {isOther && (
        <div className="opt-sub">
          <div className="opt-field">
            <input
              className={`opt-in${draft && norm === null ? " bad" : ""}`} value={draft} disabled={highDis} inputMode="numeric"
              aria-label={x.fps.custom} placeholder={x.fps.custom} onChange={(e) => setDraft(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") go(); }}
            />
            <button type="button" className="btn sub sm opt-apply" disabled={highDis || norm === null || norm === envCur} onClick={go}>{x.fps.apply}</button>
          </div>
        </div>
      )}
    </div>
  );
}

/** Linhas sem escrita: perfil/kit (controle desligado com o valor), referencia, fixas, diagnostico. */
function ReadOnly({ o, cur, x, st, lang }: { o: OptDef; cur: string | null; x: PageTxt; st: OptionsStatus; lang: Lang }) {
  const known = READS.has(o.src);
  const c = chosen(o, cur);
  if (o.access === "profile" || o.access === "kit") {
    let shown: string;
    if (o.id === "options:stream_budget") {
      // o orcamento de streaming: options.ini (o do kit, vira --stream-budget), senao a linha do F10, senao o do jogo
      const menu = chosen(o, st.values["menu:stream_budget"]?.current);
      shown = c && /^\d+$/.test(c) ? `${c} MB` : menu && /^\d+$/.test(menu) ? tpl(x.streamFrom, { v: menu, f: "F10" }) : x.streamGame;
    } else shown = known && c ? fmtNum(valLabel(c, x, false), lang) : o.access === "profile" ? x.b.profile : x.b.kit;
    return <div className="pills opt-pills opt-fake"><button type="button" className="on" disabled>{shown}</button></div>;
  }
  if (o.src === "hotkey") return <kbd className="opt-kbd">{o.key}</kbd>;
  if (o.ui === "path" && o.access === "fixed") {
    return <div className="pathbox"><div className="pathfield dis"><span className="pathfield-v empty">{tx(o.def, lang) || x.fixedPath}</span></div><div className="fstatus"><i aria-hidden />{x.fixedPath}</div></div>;
  }
  if (known) return <span className="opt-val"><code>{c !== null ? valLabel(c, x, false) : x.larpDefault}</code></span>;
  return <span className="opt-val muted">{o.access === "fixed" ? x.b.fixed : o.access === "dev" ? x.b.dev : x.b.info}</span>;
}

// ---------- resolucao: lista de cartoes radio ----------

/** A variavel de abertura que fixa a saida, na ordem do LARP (larp-hle settings.rs:239-245):
 *  LARP_NATIVE_OUTPUT, depois LARP_NATIVE_SIZE, depois LARP_RESOLUTION; todas vencem o settings.ini. */
/** "LARP_X=v" das opcoes de abertura ativas, como o jogador ve: o nome da opcao e o valor (nunca a variavel). */
function envLabel(e: string, lang: Lang): string {
  const i = e.indexOf("=");
  const name = i < 0 ? e : e.slice(0, i);
  const o = OPT_BY_ID.get(`env:${name}`);
  const v = i < 0 ? "" : e.slice(i + 1);
  const label = o ? tx(o.label, lang) : lang === "pt" ? "outra opção" : "other option";
  return v ? `${label}: ${v}` : label;
}

function resOverride(st: OptionsStatus): { name: string; v: string } | null {
  for (const name of ["LARP_NATIVE_OUTPUT", "LARP_NATIVE_SIZE", "LARP_RESOLUTION"]) {
    const v = st.values[`env:${name}`]?.current ?? st.env_active.find((e) => e.startsWith(`${name}=`))?.slice(name.length + 1);
    if (v) return { name, v };
  }
  return null;
}

function ResHint({ o, st, x, lang, busy, onAsk }: { o: OptDef } & RowProps) {
  const cur = st.values[o.id]?.current ?? null;
  const c = chosen(o, cur);
  const why = blocked(o, st, x);
  const env = resOverride(st);
  const shownRes = env ? `${resName(env.v, x).n} (${x.b.env})` : c ? resName(c, x).n : x.resTitle;
  return (
    <>
      <span className="lbl-hint">{tpl(x.resNow, { v: shownRes })}</span>
      <Tooltip text={helpText(o, lang, x, cur, true)} label={tx(o.label, lang)} place="left" />
      <RowActs o={o} st={st} x={x} busy={busy} onAsk={onAsk} why={why} />
    </>
  );
}

function ResBlock({ o, st, x, lang, busy, onSet, onClear }: { o: OptDef } & RowProps) {
  const c = chosen(o, st.values[o.id]?.current);
  const why = blocked(o, st, x);
  const dis = !!why || busy;
  // primeiro cartao: o padrao (sem linha no settings.ini), como o "Auto" do Doomsday
  // so os tamanhos que o larp.exe instalado le (rule.only: 3840x1200 desde o rc.4, os do C05-07 so na build Z)
  const shown = offered(o, st).rule?.values ?? [];
  const cards = [{ v: DEF, n: x.resDef, d: x.resDefSub }, ...shown.map((v) => ({ v, ...resName(v, x) })),
    ...(c !== null && !shown.includes(c) ? [{ v: c, ...resName(c, x) }] : [])];
  const sel = c === null ? DEF : c;
  const known = cards.some((k) => k.v === sel);
  const ref = useRef<HTMLDivElement>(null);
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowDown" || e.key === "ArrowRight" ? 1 : e.key === "ArrowUp" || e.key === "ArrowLeft" ? -1 : 0;
    if (!step || dis) return;
    e.preventDefault();
    const i = Math.max(0, cards.findIndex((k) => k.v === sel));
    const n = (i + step + cards.length) % cards.length;
    ref.current?.querySelectorAll<HTMLButtonElement>("[role=radio]")[n]?.focus();
  };
  return (
    <div className="rlist opt-res" role="radiogroup" aria-label={tx(o.label, lang)} aria-disabled={dis || undefined} ref={ref} onKeyDown={onKey} title={why || undefined}>
      {cards.map((k, i) => {
        const on = k.v === sel;
        return (
          <button
            key={k.v} type="button" role="radio" aria-checked={on} aria-disabled={dis || undefined}
            tabIndex={on || (!known && i === 0) ? 0 : -1}
            className={`rrow${on ? " on" : ""}`} onClick={() => { if (dis || on) return; if (k.v === DEF) onClear(o); else onSet(o, k.v); }}
          >
            <span className="rdot" aria-hidden />
            <span className="rrow-n">{k.n}</span>
            <span className="rrow-v">{k.d}</span>
          </button>
        );
      })}
    </div>
  );
}

// ---------- controles ----------

/** Todo controle mostra o valor que vale: o escolhido, ou sem escolha o padrao do LARP (marcado com o
 *  ponto de "padrão") quando ele e um dos valores; senao uma escolha "Padrão" propria, que tira a linha. */
function Control({ o, cur, auto = null, disabled, x, lang, onSet, onClear, na = [] }: {
  o: OptDef; cur: string | null; auto?: string | null; disabled: boolean; x: PageTxt; lang: Lang; onSet: (v: string) => void; onClear: () => void;
  /** Valores que esta placa nao roda (DLSS fora da NVIDIA): marcados "nao disponivel nesta placa" e sem clique. */
  na?: string[];
}) {
  const r = o.rule ?? {};
  const vals = r.values ?? [];
  // um rotulo que o F10 da build Z gravou (gamma "2.40") vale o passo dele; gravado fica como esta
  const set = unlabel(o, chosen(o, cur));
  const dv = defaultValue(o);
  const defTxt = tx(o.def, lang).trim();
  const [draft, setDraft] = useState(set ?? "");
  useEffect(() => { setDraft(set ?? ""); }, [set]);
  const [slide, setSlide] = useState<number | null>(null);
  // sem escolha, o valor que vale na abertura: o automatico (quando e um dos valores) antes do padrao do LARP
  const live = set ?? (auto !== null && (r.values ?? []).includes(auto) ? auto : null);
  // clicar no valor que ja vale (o escolhido, ou o automatico) nao grava: o automatico segue a placa/RAM
  const pick = (v: string) => { if (na.includes(v)) return; if (v === DEF) onClear(); else if (v !== live) onSet(v); };

  // melhoria da 0.4.7: "padrao" (sem a variavel, ligado) e os valores com rotulo proprio; Desligado grava o
  // valor que o motor le como desligado (0, 127...), nunca tira a linha. Um valor gravado fora da lista
  // aparece como esta.
  if (o.pick && vals.length && !r.num) {
    const pk = o.pick;
    const pills: PillOpt[] = [
      { v: DEF, l: pk.def[lang], d: true, title: tpl(x.defTitle, { d: defTxt }) },
      ...(set !== null && !vals.includes(set) ? [{ v: set, l: set }] : []),
      ...vals.map((v) => ({ v, l: pk.v[v]?.[lang] ?? v })),
    ];
    return <Pills label={tx(o.label, lang)} defLabel={x.defMark} disabled={disabled} value={set ?? DEF} options={pills} onPick={pick} />;
  }

  // so valores: pilulas, controle deslizante de passos ou lista
  if (vals.length && !r.num) {
    const numish = (v: string) => /^[+-]?\d/.test(v);
    // 0/1 (sem outros numeros) sao Desligado/Ligado, mesmo ao lado de palavras (0 | Mapa | Auto)
    const boolish = vals.includes("0") && !vals.some((v) => numish(v) && v !== "0" && v !== "1");
    // Nitidez das texturas: auto-soft = Suave, auto = Forte; sem a variavel = Desligado
    const mip = o.id === "env:LARP_MIP_BIAS";
    const lab = (v: string) => mip ? (v === "auto" ? x.words.strong : x.mipSoft) : fmtNum(valLabel(v, x, boolish), lang);
    if (o.ui === "slider" && vals.length > 5) {
      // passos do catalogo em ordem numerica ("off" antes); grava ao soltar
      const steps = [...vals].sort((a, b) => (Number.isFinite(Number(a)) ? Number(a) : -Infinity) - (Number.isFinite(Number(b)) ? Number(b) : -Infinity));
      const base = live !== null ? steps.indexOf(live) : dv !== null ? steps.indexOf(dv) : -1;
      const idx = slide ?? base;
      const commit = () => {
        if (slide === null) return;
        const v = steps[slide];
        setSlide(null);
        if (v !== (live ?? dv)) onSet(v);
      };
      const shownV = idx >= 0 ? steps[idx] : null;
      const isDef = slide === null && live === null;
      return (
        <div className="opt-slide">
          <input
            type="range" min={0} max={steps.length - 1} step={1} value={idx >= 0 ? idx : 0} disabled={disabled}
            aria-label={tx(o.label, lang)} aria-valuetext={shownV !== null ? lab(shownV) : x.dflt} className={idx < 0 ? "unset" : undefined}
            onChange={(e) => setSlide(Number(e.target.value))} onPointerUp={commit} onKeyUp={commit} onBlur={commit}
          />
          <span className="opt-sv">
            {shownV !== null ? lab(shownV) : x.dflt}
            {isDef && <i className="opt-pdot" title={x.defMark} aria-label={x.defMark} />}
          </span>
        </div>
      );
    }
    // liga-desliga: Desligado antes de Ligado
    const ordered = vals.length === 2 && ((boolish && vals.includes("1")) || (vals.includes("off") && vals.includes("on")))
      ? [...vals].sort((a) => (a === "0" || a === "off" ? -1 : 1)) : vals;
    const known = set === null || vals.includes(set);
    const pills: PillOpt[] = [
      ...(dv === null ? [{ v: DEF, l: mip ? x.off : x.dflt, title: tpl(x.defTitle, { d: defTxt }) }] : []),
      ...ordered.map((v) => ({ v, l: lab(v), d: v === dv, ...(na.includes(v) ? { dis: true, title: `${lab(v)}: ${x.b.nvidiaNa}` } : {}) })),
    ];
    // ate 5 escolhas curtas: pilulas (quebram em duas linhas se a coluna for estreita); senao a lista
    const chars = pills.reduce((n, p) => n + p.l.length, 0);
    if (known && pills.length <= 5 && chars + pills.length * 3 <= 44) {
      return <Pills label={tx(o.label, lang)} defLabel={x.defMark} disabled={disabled} value={live ?? dv ?? DEF} options={pills} onPick={pick} />;
    }
    const res = o.id === "env:LARP_NATIVE_OUTPUT" || o.id === "env:LARP_NATIVE_SIZE";
    const items = vals.map((v) => ({
      id: v, label: res ? resName(v, x).n : lab(v),
      meta: na.includes(v) ? x.b.nvidiaNa : /^\d+x\d+$/.test(v) ? resName(v, x).d : v === dv ? x.defMark : undefined,
    }));
    const RAW = "\u0000cur";
    const list = [
      ...(dv === null ? [{ id: DEF, label: defLabel(o, x, lang), meta: undefined }] : []),
      ...(!known ? [{ id: RAW, label: set ?? "", meta: undefined }] : []),
      ...items,
    ];
    return (
      <fieldset className="opt-fs" disabled={disabled}>
        <Dropdown items={list} value={!known ? RAW : live ?? dv ?? DEF} label={tx(o.label, lang)} onChange={(v) => { if (v !== RAW) pick(v); }} />
      </fieldset>
    );
  }

  // numero (com ou sem lista de palavras), teclas ou caminho: campo + Aplicar. Campo vazio = padrao.
  const empty = draft.trim() === "";
  const norm = empty ? null : checkValue(o, draft);
  const ok = empty || norm !== null;
  // "0,5" e "0.5" sao o mesmo valor; vazio sem escolha tambem e "nada a aplicar"
  const same = empty ? set === null : norm === set;
  const go = () => { if (!ok || same || disabled) return; if (empty) onClear(); else onSet(draft); };
  const shortDef = dv !== null ? fmtNum(dv, lang) : defTxt.length <= 18 ? defTxt : "";
  const ph = shortDef ? tpl(x.defPh, { v: shortDef }) : x.larpDefault;

  if (r.path) {
    const inner = /\(([^)]*)\)/.exec(defTxt)?.[1];
    return (
      <div className="pathbox">
        <div className={`pathfield${!ok ? " bad" : ""}`}>
          <input
            className="pathfield-in" value={draft} disabled={disabled} aria-label={tx(o.label, lang)} placeholder={inner ? `${x.larpDefault} (${inner})` : x.larpDefault}
            onChange={(e) => setDraft(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") go(); }}
          />
          <button type="button" className="pathfield-btn" disabled={disabled} onClick={() => { void api.pickFolder(x.pathPick).then((p) => { if (p) setDraft(p); }, () => { /* o erro ja foi para o toast (api) */ }); }}>{x.browse}</button>
          {!same && <button type="button" className="pathfield-btn hi" disabled={disabled || !ok} onClick={go}>{x.apply}</button>}
        </div>
        <div className={`fstatus${set ? " ok" : ""}`}><i aria-hidden />{set ? tpl(x.inUse, { v: set }) : inner ? `${x.larpDefault} (${inner})` : x.larpDefault}</div>
      </div>
    );
  }

  const slider = r.num && o.ui === "slider" && r.min !== undefined && r.max !== undefined && !vals.length;
  const draftNum = Number(norm ?? draft.trim().replace(",", "."));
  const defNum = dv !== null ? Number(dv) : NaN;
  const sliderVal = !empty && Number.isFinite(draftNum) ? draftNum : Number.isFinite(defNum) ? defNum : r.min!;
  const shownDraft = lang === "pt" ? draft.replace(/^(-?\d+)\.(\d+)$/, "$1,$2") : draft;
  const range = r.num ? rangeText(r, lang) + (vals.length ? ` · ${vals.map((v) => lab0(v, x)).join(", ")}` : "") : "";
  return (
    <div className={`opt-field${slider ? " sl" : ""}`}>
      {slider && (
        <input type="range" min={r.min} max={r.max} step={r.num === "int" ? 1 : (r.max! - r.min!) / 100}
          value={Math.min(r.max!, Math.max(r.min!, sliderVal))} className={empty ? "unset" : undefined}
          disabled={disabled} aria-label={tx(o.label, lang)} onChange={(e) => setDraft(r.num === "int" ? e.target.value : String(Math.round(Number(e.target.value) * 100) / 100))} />
      )}
      <span className="opt-inw">
        <input
          className={`opt-in${!ok ? " bad" : ""}${r.keys ? " keys" : ""}`} value={shownDraft} disabled={disabled} aria-label={tx(o.label, lang)}
          placeholder={ph} title={range || (r.keys ? x.keysHint : undefined)}
          list={r.keys ? `keys-${o.id}` : undefined}
          onChange={(e) => setDraft(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") go(); }}
        />
        {range && empty && !slider && <span className="opt-rng" aria-hidden>{range}</span>}
      </span>
      {r.labels && labelOf(o, norm ?? set ?? dv) && <span className="opt-rng">{tpl(x.gammaIs, { v: fmtNum(labelOf(o, norm ?? set ?? dv)!, lang) })}</span>}
      {/* teclas: so os nomes que o LARP conhece (mouse.rs parse_vk), sugeridos pelo pedaco digitado */}
      {r.keys && <datalist id={`keys-${o.id}`}>{keySuggestions(draft).map((s) => <option key={s} value={s} />)}</datalist>}
      <button type="button" className={`btn sub sm opt-apply${same ? " idle" : ""}`} disabled={disabled || !ok || same} onClick={go}>{x.apply}</button>
    </div>
  );
}

/** Palavra de uma lista ao lado de um numero (low/medium/high/max), no rotulo da tela. */
function lab0(v: string, x: PageTxt): string {
  return valLabel(v, x, false);
}

/** "Padrão: do título (16)": o padrao do LARP dito na propria lista, quando o texto e curto. */
function defLabel(o: OptDef, x: PageTxt, lang: Lang): string {
  const d = tx(o.def, lang).trim();
  return d && d.length <= 26 ? `${x.dflt}: ${d}` : x.larpDefault;
}

/** Numero com virgula no pt-BR ("0.25" -> "0,25"); o valor gravado continua com ponto. */
function fmtNum(s: string, lang: Lang): string {
  return lang === "pt" && /^-?\d+\.\d+$/.test(s) ? s.replace(".", ",") : s;
}

type PillOpt = { v: string; l: string; dis?: boolean; d?: boolean; title?: string };

/** Pilulas de escolha unica (mesmo visual de .pills do app): cada uma do tamanho do proprio texto (nunca
 *  corta nem encolhe a fonte), esticadas ate a borda; se nao cabem na coluna, quebram em duas linhas.
 *  `d`: o padrao do LARP, marcado com um ponto pequeno fora do texto. */
function Pills({ label, value, options, onPick, disabled, defLabel: defL }: {
  label: string; value: string | null; options: PillOpt[]; onPick: (v: string) => void; disabled: boolean; defLabel: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const [wrap, setWrap] = useState(false);
  const sig = options.map((o) => o.l).join("|");
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const check = () => {
      // mede em uma linha: a soma das larguras naturais cabe na coluna?
      const labels = Array.from(el.querySelectorAll<HTMLElement>(".pl"));
      const need = labels.reduce((n, l) => n + l.offsetWidth + 24, 0) + 6 * (labels.length - 1);
      setWrap(need > el.clientWidth + 1);
    };
    check();
    const ro = new ResizeObserver(check);
    ro.observe(el);
    return () => ro.disconnect();
  }, [sig]);
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const step = e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step || disabled) return;
    e.preventDefault();
    const i = Math.max(0, options.findIndex((o) => o.v === value));
    const n = (i + step + options.length) % options.length;
    e.currentTarget.querySelectorAll<HTMLButtonElement>("button")[n]?.focus();
  };
  const sel = options.some((o) => o.v === value);
  return (
    <div
      className={`pills opt-pills${wrap ? " wrap" : ""}`} role="radiogroup" aria-label={label} onKeyDown={onKey} ref={ref}
      style={wrap ? ({ "--pc": Math.ceil(options.length / 2) } as CSSProperties) : undefined}
    >
      {options.map((o, i) => (
        <button
          key={o.v} type="button" role="radio" aria-checked={value === o.v} disabled={disabled || o.dis}
          tabIndex={value === o.v || (!sel && i === 0) ? 0 : -1} className={value === o.v ? "on" : ""}
          title={o.title ?? (o.d ? `${o.l} (${defL})` : o.l !== o.v && o.v !== DEF ? o.v : undefined)} onClick={() => onPick(o.v)}
        >
          <span className="pl">{o.l}</span>
          {o.d && <><i className="opt-pdot" aria-hidden /><span className="sr-only"> ({defL})</span></>}
        </button>
      ))}
    </div>
  );
}
