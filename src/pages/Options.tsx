import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type KeyboardEvent, type ReactNode } from "react";
import {
  ArrowRight, ChevronRight, Clock, Cpu, Gamepad2, Gauge, Image, Info, Loader2, Monitor, RotateCcw, ScanLine, Search, Sparkles, TriangleAlert, Undo2, Volume2, Wrench,
  type LucideIcon } from "lucide-react";
import { api, type Lang, type OptChange, type OptionsStatus, type PadSdl, type RtMode } from "../api";
import { Dropdown } from "../components/Dropdown";
import { ApplyRecommended, OPTIONS_CHANGED } from "../components/ApplyRecommended";
import { AutoTunePane } from "../components/AutoTune";
import { Modal } from "../components/Modal";
import { Pane } from "../components/Panel";
import { NotReady } from "../components/NotReady";
import { Skeleton } from "../components/Skeleton";
import { Tooltip } from "../components/Tooltip";
import { tpl, useI18n } from "../i18n";
import { OPT_BY_ID, OPT_GROUPS, OPTS, canWrite, checkValue, chosen, fitsBuilds, defaultValue, invalidateOptions, keySuggestions, kitFree, labelOf, lowersTo, offered, rangeText, readOptions, tx, unlabel, upscalerModes, type OptDef, type T2 } from "../lib/larpOptions";
import {
  INT8_PLAN, PERF, PERF_KEYS, VISUAL, VISUAL_KEYS, fgMults, fgPlan, fgTechOf, fgTechs, isRtx2030, lowVram, needsRaise, parseBatch, perfKeyOf, sameValue, ultraTarget,
  type FgGpu, type FgTech, type Level, type PerfKey, type VisualKey, type VisualPlan } from "../lib/qualityPlan";
import { gpuClass } from "../lib/gpu";
import { takeOptionsTab } from "../lib/optsNav";
import { pkgFailText } from "../components/PkgPane";
import { useStore } from "../state/store";
import "../styles/options.css";

// Opcoes do LARP: todas as opcoes que o LARP 1.3.0 tem, do catalogo verificado, e nada alem delas.
// A escrita e do backend (options.rs): lista branca do catalogo, jogo fechado, copia do arquivo e valor
// anterior guardados ("Desfazer"), "Restaurar padrão" por opcao e por grupo. Chaves do perfil so leitura;
// escolhas do kit levam ao cartao delas; opcoes de desenvolvedor so listadas.
// Layout: abas por importancia, dois paineis por aba (um abaixo de 1000 px), subsecoes com rotulo em
// maiusculas e uma linha por opcao (rotulo a esquerda, controle a direita, tudo na mesma grade).

/** Os textos de um lote com desfazer (Visual, perfis de desempenho, atalho INT8). */
type FamTxt = { title: string; lead: string; none: string; undo: string; undoTitle: string; undoLead: string; done: string; undone: string };

/** Textos da tela v2: abas em lista, cartoes, cascata, indicador da proxima abertura. */
type V2Txt = {
  title: string; search: string; undo: string; undoTip: string; recent: string;
  next: { one: string; many: string; oneRun: string; manyRun: string; title: string; reset: string; tip: string };
  more: string; keys: string; clock: string; noResults: string; clear: string; tabCount: string;
  advLead: string; advWarn: string; advTag: string; adv: Record<AdvKey, string>;
  prof: { label: string; lead: string; custom: string; diff: string; back: string };
  vis: string; visDesc: string; pad: string;
  up: { summary: string; dlssNa: string; tech: string; techDesc: string; mult: string; multDesc: string; needUp: string;
    why: { rtx: string; rtx40: string }; multNa: string; fsrMax: string; xessMax: string; pkgTitle: string; pkgLead: string; pkgOk: string;
    saved: string; reflexOn: string; multFix: string; multFixBtn: string; alt: string; altDesc: string; altNone: string; names: Record<FgTech | "other", string> };
  lat: { reflexDesc: string; dlssNeeds: string; xess: string; xessTxt: string; none: string; noneTxt: string; al2Desc: string };
  status: { noKit: string };
};

type PageTxt = {
  v: V2Txt;
  title: string; search: string; noResults: string;
  running: string; noKit: string; noMedir: string; busy: string;
  current: string; def: string; larpDefault: string; notSet: string; undo: string; reset: string; apply: string; browse: string;
  resetGroupTitle: string; resetGroupLead: string; resetOneTitle: string; resetOneLead: string; undoTitle: string; undoLead: string;
  lowerTitle: string; lowerLead: string; lowerOk: string; latencyNote: string;
  exp: string; dev: string;
  b: { restart: string; nvidia: string; nvidiaNa: string; amd: string; exp: string; latency: string; lowers: string; env: string; modified: string; profile: string; kit: string; fixed: string; info: string; dev: string; native: string };
  keysHint: string;
  /** opcoes lidas so por algumas builds (rc.4, nativa D/E): a marca curta e a dica com a lista */
  gammaIs: string;
  prof: { title: string; ok: string; classic: string; modern: string; custom: string }; undoHint: string;
  /** A escolha do tweak com ele desligado; o modo do upscaler sem upscaler (off). */
  noUpscaler: string;
  help: { apply: string; gpu: string; f10: string; risk: string; conf: string; impact: string; q: string; p: string; l: string; env: string; values: string };
  invalid: string; saved: string; savedEnv: string; restored: string; undone: string; modifiedN: string; pathPick: string;
  on: string; off: string; auto: string; dflt: string; inUse: string;
  words: Record<string, string>; mipSoft: string;
  /** Sem escolha: o valor que o launcher poe sozinho na abertura (auto_value). `is` vale para os outros valores. */
  autoNow: { is: string; byVal: Record<string, string> };
  fps: { other: string; custom: string; apply: string; envNote: string; saved: string; desc: string };
  rt: { label: string; auto: string; on: string; off: string; help: string; nowFull: string; nowLow: string; offWarn: string; saved: string };
  ult: { btn: string; undo: string; title: string; tip: string; lead: string; lowVram: string; impact: string; ok: string; none: string; undoTitle: string; undoLead: string; done: string; undone: string; titleDef: string };
  /** Seletor "Visual" (Bonito / Equilibrado / Rapido) no cabecalho de Qualidade. */
  vis: { label: string; names: Record<VisualKey, string>; tips: Record<VisualKey, string>; title: string; lead: string; ok: string; none: string;
    skippedOne: string; skippedN: string; undo: string; undoTitle: string; undoLead: string; done: string; undone: string };
  /** Perfis de desempenho (Padrao / Console equilibrado / Maximo FPS): opcoes que pesam na placa, rebaixadas juntas. */
  perf: FamTxt & { label: string; names: Record<PerfKey, string>; tips: Record<PerfKey, string>; sug: string };
  /** Atalho "Geracao de quadros 2x + DLSS INT8" das RTX 20 e 30: baixa o pacote e grava as escolhas num clique. */
  int8: FamTxt & { btn: string; tip: string; dl: string; dlFail: string };
  ultra: string; superUltra: string; fixedPath: string; tabs: string;
  alsoFrom: string; defPh: string; defMark: string; defTitle: string; streamGame: string; streamFrom: string;
  /** Suporte a controle PlayStation (SDL3.dll do kit em bin): uma linha discreta no grupo de controles. */
  pad: { ok: string; okNoVer: string; foreign: string };
  /** O topo da pagina: o que todo mundo quer mudar primeiro, sem procurar nas abas. */
  ess: { title: string; qTitle: string; qLead: string; qOk: string; qDone: string; qFail: string };
};

/** Idiomas do jogo pelo proprio nome (iguais nas duas linguas da tela). */
const LANGS: Record<string, string> = {
  en: "English", de: "Deutsch", fr: "Français", pl: "Polski", tr: "Türkçe", "zh-CN": "简体中文", "zh-TW": "繁體中文",
  es: "Español", "pt-BR": "Português (Brasil)", ru: "Русский", it: "Italiano",
};

const PT: PageTxt = {
  v: {
    title: "Opções", search: "Buscar opção", undo: "Desfazer", undoTip: "Desfaz a última mudança feita nesta tela", recent: "Desfeito",
    next: {
      one: "1 mudança na próxima abertura", many: "{n} mudanças na próxima abertura",
      oneRun: "1 mudança ao reabrir o jogo", manyRun: "{n} mudanças ao reabrir o jogo",
      title: "Na próxima abertura", reset: "Restaurar todas", tip: "Escolhas que entram quando o jogo abrir de novo pelo Jogar",
    },
    more: "Mais opções ({n})", keys: "Teclas ({n})", clock: "Vale na próxima abertura", noResults: "Nada encontrado para \"{q}\".", clear: "Limpar busca",
    tabCount: "{n} resultados",
    advLead: "Opções para quem quer ir fundo. O padrão funciona bem para a maioria.",
    advWarn: "Pode deixar o jogo instável. Use Restaurar se algo der errado.", advTag: "Avançado",
    adv: { exp: "Experimental", upadv: "Upscaling e quadros avançado", perf: "Desempenho avançado", native: "Versão nativa", paths: "Pastas e arquivos", diag: "Diagnóstico" },
    prof: { label: "Perfil", lead: "Muda várias opções de uma vez. Cada uma continua editável.", custom: "Personalizado", diff: "Difere em {n}.", back: "Voltar para {v}" },
    vis: "Estilo visual", visDesc: "Detalhe, nitidez e modo do upscaler juntos", pad: "Controle PlayStation",
    up: {
      summary: "Saída {o}, imagem interna {i} ({p}%)", dlssNa: "DLSS precisa de placa NVIDIA RTX",
      tech: "Geração de quadros", techDesc: "Quem cria os quadros extras", mult: "Multiplicador", multDesc: "Quadros gerados para cada quadro do jogo",
      needUp: "Ligue um upscaler para gerar quadros",
      why: { rtx: "Precisa de placa NVIDIA RTX", rtx40: "Precisa de NVIDIA RTX 40 ou mais nova" },
      multNa: "Indisponível: {l}. {m}", fsrMax: "O FSR gera até 2x.", xessMax: "Esta placa gera até 2x com XeSS.",
      pkgTitle: "Baixar o pacote DLSS INT8", pkgLead: "O pacote DLSS INT8 ainda não está no PC. Ele é baixado agora e a geração de quadros liga em seguida.", pkgOk: "Baixar e ligar",
      saved: "Geração de quadros: {v}", reflexOn: " e Reflex ligado",
      multFix: "O jogo está em {a}, mas {t} vai até {b}.", multFixBtn: "Usar {b}",
      alt: "Gerador alternativo", altDesc: "Outros geradores de quadros. Escolher um troca a Geração de quadros.", altNone: "Nenhum",
      names: { off: "Desligado", dlss: "DLSS", "dlss-int8": "DLSS INT8 (RTX 20 e 30)", fsr: "FSR", xess: "XeSS", other: "Outro gerador" },
    },
    lat: {
      reflexDesc: "Menos atraso entre o comando e a tela", dlssNeeds: "A geração DLSS precisa do Reflex ligado",
      xess: "Baixa latência Intel", xessTxt: "Automática com a geração XeSS", none: "Baixa latência", noneTxt: "Indisponível nesta placa",
      al2Desc: "Menos atraso entre o comando e a tela",
    },
    status: { noKit: "Instale o kit para usar as opções que valem na abertura." },
  },
  ess: {
    title: "Essenciais",
    qTitle: "Mudar a qualidade do upscaler",
    qLead: "O ajuste desempenho do kit segura a qualidade. Para gravar {v}, ele desliga primeiro: a qualidade e a distância de detalhe voltam ao que eram antes do ajuste (com cópia do arquivo) e depois a qualidade fica em {v}. Dá para religar o ajuste em Tecnologias.",
    qOk: "Desligar o ajuste e gravar", qDone: "Qualidade: {v} (ajuste desempenho desligado).", qFail: "O kit não desligou o ajuste desempenho: nada foi gravado.",
  },
  title: "Opções do jogo",
  search: "Buscar opção", noResults: "Nenhuma opção com esse nome.",
  running: "O jogo está aberto: feche para mudar opções (o jogo regravaria os arquivos).",
  noKit: "As opções de abertura ficam nos registros do kit: instale o kit para usá-las.",
  noMedir: "Falta a parte do kit que aplica as opções de abertura: reinstale o kit.",
  busy: "Aguarde: uma ação do kit está rodando. As opções liberam sozinhas quando ela terminar.",
  current: "Agora", def: "Padrão", larpDefault: "padrão do jogo", notSet: "não definido", undo: "Desfazer", reset: "Restaurar padrão",
  apply: "Aplicar", browse: "Procurar",
  resetGroupTitle: "Restaurar o padrão da aba", resetGroupLead: "Volta {n} opções mudadas de \"{g}\" ao padrão do jogo. Cada arquivo é copiado antes e o valor anterior fica guardado.",
  resetOneTitle: "Restaurar o padrão", resetOneLead: "\"{o}\" volta ao padrão do jogo ({d}). O valor atual ({c}) fica guardado para Desfazer.",
  undoTitle: "Desfazer a mudança do launcher", undoLead: "\"{o}\" volta para {v}, o valor de antes da última mudança feita por aqui.",
  lowerTitle: "Isto reduz a qualidade visual", lowerLead: "\"{o}\" = {v}. Efeito na imagem: {q}", lowerOk: "Aplicar mesmo assim",
  latencyNote: "Latência: {l}",
  exp: "Experimental",
  dev: "Desenvolvedor",
  b: { restart: "precisa reiniciar o jogo", nvidia: "só NVIDIA", nvidiaNa: "não disponível nesta placa", amd: "só AMD", exp: "experimental", latency: "afeta latência", lowers: "reduz gráfico", env: "opção de abertura", modified: "mudada", profile: "do perfil", kit: "do kit", fixed: "fixa do pacote", info: "informativa", dev: "só diagnóstico", native: "build do ShieldSix" },
  gammaIs: "gamma {v}",
  keysHint: "Teclas do jogo: letra ou número, MOUSE1 a MOUSE5, SPACE, SHIFT, CTRL, ALT, TAB, F1 a F12, NUM0 a NUM9, 0xNN... separadas por vírgula (até 6), ou none.",
  prof: {
    title: "Trocar o perfil de teclas", ok: "Trocar perfil",
    classic: "Como no F10 > Controles: grava todas as teclas do Classic PC no arquivo de controles, no lugar das atuais (sensibilidade e outras opções ficam).",
    modern: "Como no F10 > Controles: tira todas as teclas do arquivo de controles e o jogo usa as teclas do Modern PC (sensibilidade e outras opções ficam).",
    custom: "Só marca o perfil como personalizado: as teclas ficam como estão.",
  },
  undoHint: "O arquivo é copiado antes e \"Desfazer\" volta o arquivo inteiro.",
  noUpscaler: "Sem efeito com o upscaler desligado (off): escolha DLSS, FSR, DittoSR ou XeSS no upscaler.",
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
  words: { mvfg: "MVFG", ditto: "DittoSR", low: "Baixa", medium: "Média", high: "Alta", ultra: "Ultra", max: "Máxima", full: "Cheio", "1 level down": "1 nível abaixo", "2 levels down": "2 níveis abaixo", centered: "Centralizado", "screen edges": "Bordas da tela", windowed: "Janela", borderless: "Sem borda", classic: "Clássico", modern: "Moderno", custom: "Personalizado", new: "Novo", small: "Pequeno", large: "Grande", xlarge: "Muito grande", boost: "Boost", below: "Abaixo", normal: "Normal", all: "Todos", process: "Processo", title: "Título", fast: "Rápidos", free: "Livre", strong: "Forte", weak: "Fraca", wheel: "Roda", direct: "Direto", stick: "Stick", split: "Dividido", map: "Mapa", verify: "Verificar", mini: "Mini", keys: "Teclado", wall: "Rígida", dynamic: "Dinâmica", blue: "Azul", red: "Vermelha", amber: "Âmbar", magenta: "Magenta", white: "Branca",
    mnk: "Mouse e teclado", pad: "Controle", xbox: "Xbox", playstation: "PlayStation", "series-x": "Series X", "series-s": "Series S",
    black: "Preto", plum: "Ameixa", graphite: "Grafite", navy: "Marinho", petrol: "Petróleo", forest: "Floresta", wine: "Vinho", violet: "Violeta", brown: "Marrom", midnight: "Meia-noite",
    xess: "XeSS", dlss: "DLSS", fsr: "FSR", dittosr: "DittoSR", "auto-int8": "Automático (INT8)", balanced: "Equilibrado", performance: "Desempenho", quality: "Qualidade", "ultra-performance": "Ultra desempenho", "ultra performance": "Ultra desempenho", "ultra quality": "Ultra qualidade", native: "Nativo",
    "top-left": "Topo à esquerda", "top-right": "Topo à direita", "bottom-left": "Embaixo à esquerda", "bottom-right": "Embaixo à direita",
    ...LANGS }, inUse: "Em uso: {v}",
  rt: {
    label: "Ray tracing", auto: "Automático", on: "Ligado", off: "Desligado",
    help: "Automático segue a qualidade do upscaler: em Ultra qualidade e Qualidade o ray tracing fica nos valores do console; em Equilibrado, Desempenho e Ultra desempenho as sombras do sol em ray tracing vão para o mínimo e o resto fica como está, então os interiores mantêm a luz.\n\nLigado: sempre nos valores do console.\n\nDesligado: sem ray tracing (sombras do sol e de luzes no mínimo, luzes distantes e objetos em movimento sem sombra). Mais FPS e menos memória de vídeo.\n\nVale na próxima abertura do jogo. O Jogar confere de novo antes de abrir, inclusive o que mudou no F10. Uma sombra de ray tracing mudada à mão depois continua como você deixou.",
    nowFull: "Agora: ray tracing nos valores do console.", nowLow: "Agora: sombras do sol no mínimo, porque a qualidade do upscaler está abaixo de Qualidade.",
    offWarn: "Sem ray tracing a iluminação de alguns interiores pode ficar errada (mais escura ou com luz vazando). Se notar, volte para Automático.",
    saved: "Ray tracing: {v}",
  },
  fps: { desc: "Teto de quadros do jogo", other: "Personalizado", custom: "Limite personalizado (1 a 1000)", apply: "Aplicar", envNote: "30, 40, 60, 120 e 240 ficam salvos no launcher; outro valor (144, por exemplo) vai como opção de abertura. Com geração de quadros o ritmo do jogo vai até 250 FPS de base.", saved: "Limite de FPS: {v}" },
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
    title: "Aplicar visual {v}", lead: "Muda {n} opções para o visual {v}. Cada arquivo é copiado antes e \"Desfazer visual\" volta tudo de uma vez.",
    ok: "Aplicar", none: "O visual {v} já está assim.",
    skippedOne: "1 opção ficou de fora: não dá para gravar agora (é do kit ou está bloqueada).",
    skippedN: "{k} opções ficaram de fora: não dá para gravar agora (são do kit ou estão bloqueadas).",
    undo: "Desfazer visual", undoTitle: "Desfazer visual", undoLead: "Volta {n} opções ao valor de antes do visual.",
    done: "Visual {v} aplicado ({n} opções)", undone: "Visual desfeito",
  },
  perf: {
    label: "Desempenho", names: { stock: "Padrão", console: "Console equilibrado", maxfps: "Máximo FPS" },
    tips: {
      stock: "Sombras, grama, água, névoa e cabelo como o jogo deixa.",
      console: "Baixa o que mais pesa na placa (sombras de luzes, grama, árvores, água, névoa e cabelo) e mantém a iluminação. Bom para placas de 8 GB.",
      maxfps: "Tudo do Console equilibrado e mais: sombras do sol, sombras longas, água, névoa e cabelo no mínimo. O maior ganho de FPS, com a imagem mais simples.",
    },
    sug: "Sugerido para esta placa",
    title: "Aplicar perfil {v}", lead: "Muda {n} opções para o perfil {v}. Cada arquivo é copiado antes e \"Desfazer perfil\" volta tudo de uma vez.",
    none: "O perfil {v} já está assim.",
    undo: "Desfazer perfil", undoTitle: "Desfazer perfil", undoLead: "Volta {n} opções ao valor de antes do perfil.",
    done: "Perfil {v} aplicado ({n} opções)", undone: "Perfil desfeito",
  },
  int8: {
    btn: "Geração de quadros 2x + DLSS INT8",
    tip: "Para RTX 20 e 30: o pacote DLSS INT8 acelera o DLSS e gera um quadro a cada quadro do jogo. Baixa o pacote se faltar e grava tudo num clique.",
    title: "Ligar geração de quadros 2x com DLSS INT8", lead: "Muda {n} opções para a geração de quadros 2x do pacote DLSS INT8. Cada arquivo é copiado antes e \"Desfazer INT8\" volta tudo de uma vez.",
    dl: "Baixando o pacote DLSS INT8...", dlFail: "O pacote DLSS INT8 não baixou ({r}): nada foi gravado.",
    none: "A geração de quadros 2x com DLSS INT8 já está ligada.",
    undo: "Desfazer INT8", undoTitle: "Desfazer DLSS INT8", undoLead: "Volta {n} opções ao valor de antes do atalho.",
    done: "Geração de quadros 2x com DLSS INT8 ligada ({n} opções)", undone: "DLSS INT8 desfeito",
  },
  ultra: "ultrawide", superUltra: "super ultrawide",
  fixedPath: "Fixa do pacote: a build define sozinha.", tabs: "Grupos de opções",
  alsoFrom: "Também pode vir de", defPh: "padrão: {v}", defMark: "padrão", defTitle: "Padrão do jogo: {d}. Escolher esta volta ao padrão.",
  streamGame: "Do jogo (6236 MB, Series S 3977)", streamFrom: "{v} MB ({f})",
  pad: { ok: "Suporte a controle PlayStation instalado (SDL3 {v}).", okNoVer: "Suporte a controle PlayStation instalado.", foreign: "Controle PlayStation: já existe outro SDL3 na pasta do jogo, o launcher não mexe nele e não instala o do kit." },
};

const EN: PageTxt = {
  v: {
    title: "Options", search: "Search option", undo: "Undo", undoTip: "Undoes the last change made on this screen", recent: "Undone",
    next: {
      one: "1 change on the next start", many: "{n} changes on the next start",
      oneRun: "1 change when the game reopens", manyRun: "{n} changes when the game reopens",
      title: "On the next start", reset: "Restore all", tip: "Choices that apply the next time Play starts the game",
    },
    more: "More options ({n})", keys: "Keys ({n})", clock: "Applies on the next start", noResults: "Nothing found for \"{q}\".", clear: "Clear search",
    tabCount: "{n} results",
    advLead: "Options for those who want to go deep. The default works well for most.",
    advWarn: "May make the game unstable. Use Restore if something goes wrong.", advTag: "Advanced",
    adv: { exp: "Experimental", upadv: "Advanced upscaling and frames", perf: "Advanced performance", native: "Native version", paths: "Folders and files", diag: "Diagnostics" },
    prof: { label: "Profile", lead: "Changes several options at once. Each one stays editable.", custom: "Custom", diff: "Differs in {n}.", back: "Back to {v}" },
    vis: "Visual style", visDesc: "Detail, sharpening and upscaler mode together", pad: "PlayStation controller",
    up: {
      summary: "Output {o}, internal image {i} ({p}%)", dlssNa: "DLSS needs an NVIDIA RTX card",
      tech: "Frame generation", techDesc: "Who makes the extra frames", mult: "Multiplier", multDesc: "Generated frames for each game frame",
      needUp: "Turn on an upscaler to generate frames",
      why: { rtx: "Needs an NVIDIA RTX card", rtx40: "Needs an NVIDIA RTX 40 or newer" },
      multNa: "Unavailable: {l}. {m}", fsrMax: "FSR makes up to 2x.", xessMax: "This card makes up to 2x with XeSS.",
      pkgTitle: "Download the DLSS INT8 package", pkgLead: "The DLSS INT8 package is not on this PC yet. It is downloaded now and frame generation turns on right after.", pkgOk: "Download and turn on",
      saved: "Frame generation: {v}", reflexOn: " and Reflex on",
      multFix: "The game is at {a}, but {t} goes up to {b}.", multFixBtn: "Use {b}",
      alt: "Alternative generator", altDesc: "Other frame generators. Picking one replaces Frame generation.", altNone: "None",
      names: { off: "Off", dlss: "DLSS", "dlss-int8": "DLSS INT8 (RTX 20 and 30)", fsr: "FSR", xess: "XeSS", other: "Other generator" },
    },
    lat: {
      reflexDesc: "Less delay between input and screen", dlssNeeds: "DLSS frame generation needs Reflex on",
      xess: "Intel low latency", xessTxt: "Automatic with XeSS frame generation", none: "Low latency", noneTxt: "Not available on this card",
      al2Desc: "Less delay between input and screen",
    },
    status: { noKit: "Install the kit to use the options that apply at start." },
  },
  ess: {
    title: "Essentials",
    qTitle: "Change the upscaler quality",
    qLead: "The kit's performance tweak holds the quality. To save {v} it turns off first: quality and detail distance go back to what they were before the tweak (with a copy of the file), then quality is set to {v}. You can turn the tweak back on in Technologies.",
    qOk: "Turn the tweak off and save", qDone: "Quality: {v} (performance tweak off).", qFail: "The kit did not turn the performance tweak off: nothing was saved.",
  },
  title: "Game options",
  search: "Search options", noResults: "No option with that name.",
  running: "The game is open: close it to change options (the game would write the files again).",
  noKit: "Start options live in the kit's records: install the kit to use them.",
  noMedir: "The part of the kit that applies the start options is missing: reinstall the kit.",
  busy: "Please wait: a kit action is running. Options unlock by themselves when it finishes.",
  current: "Now", def: "Default", larpDefault: "game default", notSet: "not set", undo: "Undo", reset: "Restore default",
  apply: "Apply", browse: "Browse",
  resetGroupTitle: "Restore the tab's defaults", resetGroupLead: "Puts {n} changed options of \"{g}\" back to the game's default. Each file is copied first and the previous value is kept.",
  resetOneTitle: "Restore the default", resetOneLead: "\"{o}\" goes back to the game's default ({d}). The current value ({c}) is kept for Undo.",
  undoTitle: "Undo the launcher's change", undoLead: "\"{o}\" goes back to {v}, the value before the last change made here.",
  lowerTitle: "This lowers visual quality", lowerLead: "\"{o}\" = {v}. Effect on the picture: {q}", lowerOk: "Apply anyway",
  latencyNote: "Latency: {l}",
  exp: "Experimental",
  dev: "Developer",
  b: { restart: "needs a game restart", nvidia: "NVIDIA only", nvidiaNa: "not available on this card", amd: "AMD only", exp: "experimental", latency: "affects latency", lowers: "lowers graphics", env: "start option", modified: "changed", profile: "profile", kit: "kit", fixed: "fixed by package", info: "info", dev: "diagnosis only", native: "ShieldSix build" },
  gammaIs: "gamma {v}",
  keysHint: "Game keys: a letter or digit, MOUSE1 to MOUSE5, SPACE, SHIFT, CTRL, ALT, TAB, F1 to F12, NUM0 to NUM9, 0xNN... comma separated (up to 6), or none.",
  prof: {
    title: "Switch the key profile", ok: "Switch profile",
    classic: "As in F10 > Controls: writes every Classic PC key to the controls file in place of the current ones (sensitivity and other options stay).",
    modern: "As in F10 > Controls: takes every key out of the controls file and the game uses the Modern PC keys (sensitivity and other options stay).",
    custom: "Only marks the profile as custom: the keys stay as they are.",
  },
  undoHint: "The file is copied first and \"Undo\" puts the whole file back.",
  noUpscaler: "No effect with the upscaler off: pick DLSS, FSR, DittoSR or XeSS as the upscaler.",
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
  words: { mvfg: "MVFG", ditto: "DittoSR", low: "Low", medium: "Medium", high: "High", ultra: "Ultra", max: "Max", full: "Full", centered: "Centered", "screen edges": "Screen edges", windowed: "Windowed", borderless: "Borderless", classic: "Classic", modern: "Modern", custom: "Custom", new: "New", small: "Small", large: "Large", xlarge: "Extra large", boost: "Boost", below: "Below", normal: "Normal", all: "All", fast: "Fast", free: "Free", strong: "Strong", weak: "Weak", verify: "Verify", dynamic: "Dynamic", process: "Process", title: "Title", wheel: "Wheel", direct: "Direct", stick: "Stick", split: "Split", map: "Map", mini: "Mini", keys: "Keyboard", wall: "Rigid", blue: "Blue", red: "Red", amber: "Amber", magenta: "Magenta", white: "White",
    mnk: "Mouse and keyboard", pad: "Controller", xbox: "Xbox", playstation: "PlayStation", "series-x": "Series X", "series-s": "Series S",
    black: "Black", plum: "Plum", graphite: "Graphite", navy: "Navy", petrol: "Petrol", forest: "Forest", wine: "Wine", violet: "Violet", brown: "Brown", midnight: "Midnight",
    xess: "XeSS", dlss: "DLSS", fsr: "FSR", dittosr: "DittoSR", "auto-int8": "Automatic (INT8)", balanced: "Balanced", performance: "Performance", quality: "Quality", "ultra-performance": "Ultra performance", "ultra performance": "Ultra performance", "ultra quality": "Ultra quality", native: "Native",
    "top-left": "Top left", "top-right": "Top right", "bottom-left": "Bottom left", "bottom-right": "Bottom right", "1 level down": "1 level down", "2 levels down": "2 levels down",
    ...LANGS }, inUse: "In use: {v}",
  rt: {
    label: "Ray tracing", auto: "Automatic", on: "On", off: "Off",
    help: "Automatic follows the upscaler quality: on Ultra quality and Quality ray tracing stays at the console's values; on Balanced, Performance and Ultra performance the sun's ray-traced shadows go to the lowest step and everything else stays as it is, so interiors keep their light.\n\nOn: always at the console's values.\n\nOff: no ray tracing (sun and light shadows at the lowest step, no shadows from distant lights and moving objects). More FPS and less video memory.\n\nTakes effect on the next game start. Play checks again before starting, including what changed in F10. A ray-traced shadow you change by hand afterwards stays as you left it.",
    nowFull: "Now: ray tracing at the console's values.", nowLow: "Now: sun shadows at the lowest step, because the upscaler quality is below Quality.",
    offWarn: "Without ray tracing some interiors may light wrong (darker, or light leaking). If you notice it, go back to Automatic.",
    saved: "Ray tracing: {v}",
  },
  fps: { desc: "The game's frame cap", other: "Custom", custom: "Custom limit (1 to 1000)", apply: "Apply", envNote: "30, 40, 60, 120 and 240 are saved in the launcher; any other value (144, for example) goes as a start option. With frame generation the game's pacing tops out at 250 base FPS.", saved: "FPS limit: {v}" },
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
    title: "Apply the {v} look", lead: "Changes {n} options to the {v} look. Each file is copied first and \"Undo look\" puts everything back at once.",
    ok: "Apply", none: "The {v} look is already set.",
    skippedOne: "1 option was left out: it cannot be written now (it belongs to the kit or is blocked).",
    skippedN: "{k} options were left out: they cannot be written now (they belong to the kit or are blocked).",
    undo: "Undo look", undoTitle: "Undo look", undoLead: "Puts {n} options back to their value before the look.",
    done: "{v} look applied ({n} options)", undone: "Look undone",
  },
  perf: {
    label: "Performance", names: { stock: "Default", console: "Balanced console", maxfps: "Maximum FPS" },
    tips: {
      stock: "Shadows, grass, water, fog and hair as the game leaves them.",
      console: "Lowers what weighs most on the card (light shadows, grass, trees, water, fog and hair) and keeps the lighting. Good for 8 GB cards.",
      maxfps: "Everything in Balanced console and more: sun shadows, long shadows, water, fog and hair at the lowest. The biggest FPS gain, with a plainer picture.",
    },
    sug: "Suggested for this card",
    title: "Apply the {v} profile", lead: "Changes {n} options to the {v} profile. Each file is copied first and \"Undo profile\" puts everything back at once.",
    none: "The {v} profile is already set.",
    undo: "Undo profile", undoTitle: "Undo profile", undoLead: "Puts {n} options back to their value before the profile.",
    done: "{v} profile applied ({n} options)", undone: "Profile undone",
  },
  int8: {
    btn: "2x frame generation + DLSS INT8",
    tip: "For RTX 20 and 30: the DLSS INT8 package speeds up DLSS and makes one frame for each frame of the game. Downloads the package if it is missing and saves everything in one click.",
    title: "Turn on 2x frame generation with DLSS INT8", lead: "Changes {n} options to the DLSS INT8 package's 2x frame generation. Each file is copied first and \"Undo INT8\" puts everything back at once.",
    dl: "Downloading the DLSS INT8 package...", dlFail: "The DLSS INT8 package did not download ({r}): nothing was saved.",
    none: "2x frame generation with DLSS INT8 is already on.",
    undo: "Undo INT8", undoTitle: "Undo DLSS INT8", undoLead: "Puts {n} options back to their value before the shortcut.",
    done: "2x frame generation with DLSS INT8 on ({n} options)", undone: "DLSS INT8 undone",
  },
  ultra: "ultrawide", superUltra: "super ultrawide",
  fixedPath: "Fixed by the package: the build sets it on its own.", tabs: "Option groups",
  alsoFrom: "Can also come from", defPh: "default: {v}", defMark: "default", defTitle: "Game default: {d}. Picking this goes back to the default.",
  streamGame: "The game's own (6236 MB, Series S 3977)", streamFrom: "{v} MB ({f})",
  pad: { ok: "PlayStation controller support installed (SDL3 {v}).", okNoVer: "PlayStation controller support installed.", foreign: "PlayStation controller: another SDL3 is already in the game folder, the launcher leaves it alone and does not install the kit's." },
};

const TXT: Record<Lang, PageTxt> = { pt: PT, en: EN };
const READS = new Set(["settings.ini", "menu_style.ini", "controls.ini", "options.ini"]);
const ULTRA_KEY = "shieldsix.opts.ultraIds";
const VISUAL_KEY = "shieldsix.opts.visualBatch";
/** Os lotes com desfazer: o Estilo visual, os perfis de desempenho e o atalho INT8, cada um com o seu. */
type Fam = "vis" | "perf" | "int8";
const FAMS: Fam[] = ["vis", "perf", "int8"];
const BATCH_KEY: Record<Fam, string> = { vis: VISUAL_KEY, perf: "shieldsix.opts.perfBatch", int8: "shieldsix.opts.int8Batch" };
const PLANS: Record<Fam, Record<string, VisualPlan>> = { vis: VISUAL, perf: PERF, int8: { on: INT8_PLAN } };
const FAM_KEYS: Record<Fam, string[]> = { vis: VISUAL_KEYS, perf: PERF_KEYS, int8: ["on"] };
const famTxt = (fam: Fam, x: PageTxt): FamTxt => (fam === "vis" ? x.vis : fam === "perf" ? x.perf : x.int8);
const famName = (fam: Fam, key: string, x: PageTxt): string =>
  fam === "vis" ? x.vis.names[key as VisualKey] : fam === "perf" ? x.perf.names[key as PerfKey] : x.int8.btn;
const FPS_OPT = "options:frame_rate";
const FPS_ENV = "env:LARP_FRAME_RATE";
/** As escolhas que o launch.ps1 do pacote aceita no options.ini (o resto vai como variavel de abertura). */
const FPS_FILE = ["30", "40", "60", "120", "240"];
const PROFILE_OPT = "controls:profile";
/** A escolha "Padrão" (sem linha no arquivo) dos controles cujo padrao nao e um dos valores. */
const DEF = "\u0000default";
/** As opcoes de qualidade do jogo (low/medium/high/ultra) que o "Qualidade ultra" sobe juntas, cada uma ate o
 *  seu alvo (qualityPlan.ultraTarget: ultra no leve, alto no pesado). */
const ULTRA_OPTS = OPTS.filter((o) => o.access === "write" && o.section === "experimental" && o.rule?.values?.join(",") === "low,medium,high,ultra");

/** Uma linha por conceito: as outras fontes do mesmo valor (linha de comando, variavel, outro arquivo)
 *  ficam no "?" da linha principal ("Também pode vir de"), nao como linhas repetidas. */
const ALIAS: Record<string, string[]> = {
  "options:stream_budget": ["menu:stream_budget", "cli:run:--stream-budget"],
  "menu:console": ["launch:-SeriesS", "cli:run:--console"],
  "menu:card_budget": ["cli:run:--card-budget"],
  "settings:language": ["cli:run:--lang"],
};
const ALIASED = new Set(Object.values(ALIAS).flat());
/** So aparecem numa placa AMD lida (Versao do FSR): nas outras a escolha nao faz nada. */
const AMD_ONLY = new Set(["env:LARP_FSR_VERSION"]);

// ---------- abas, cartoes e cascata ----------
// Oito abas numa lista vertical; cada aba e uma pilha de cartoes com titulo; cada chave do catalogo vive numa
// aba so. Linhas que nao sao uma chave so (Estilo visual, Ray tracing, Geracao de quadros, Baixa latencia,
// Ajuste automatico) sao pseudo ids com "@".

type TabKey = "display" | "gfx" | "upscale" | "latency" | "perf" | "controls" | "ui" | "adv";
type AdvKey = "exp" | "upadv" | "perf" | "native" | "paths" | "diag";
/** `more`: linhas que ficam no "Mais opções" do cartao; `moreRe` + `moreT`: um fold proprio (Teclas). */
type CardDef = { key: string; t: T2; ids: string[]; more?: string[]; moreRe?: RegExp; moreT?: "keys" };
type TabDef = { key: TabKey; label: T2; icon: LucideIcon; cards: CardDef[] };

const VIS_ROW = "@vis", RT_ROW = "@rt", FG_ROW = "@fg", LAT_ROW = "@lat", AUTO_ROW = "@autotune", ALT_FG_ROW = "@fgalt";
const C = (key: string, pt: string, en: string, ids: string[], extra: Partial<CardDef> = {}): CardDef => ({ key, t: { pt, en }, ids, ...extra });

const TABS: TabDef[] = [
  { key: "display", label: { pt: "Tela", en: "Display" }, icon: Monitor, cards: [
    C("out", "Saída", "Output", ["settings:resolution", "menu:display_mode", "menu:stretch"]),
    C("pic", "Imagem", "Picture", ["env:LARP_HDR", "env:LARP_HDR_MAX_NITS", "env:LARP_HDR_PAPER_WHITE", "settings:sync_interval"]),
    C("cam", "Câmera", "Camera", ["settings:first_person", "settings:fov_third_on_foot", "settings:fov_third_vehicle", "settings:fov_first_on_foot", "settings:fov_first_vehicle"]),
    C("intro", "Abertura", "Startup", ["launch:-Intro", "env:LARP_SKIP_INTRO", "env:LARP_SKIP_BINK", "env:LARP_DARK_TITLE", "env:LARP_BORDERLESS_COMPOSED", "env:LARP_BORDERLESS_EXACT", "env:LARP_KEEP_DISPLAY"]),
  ] },
  { key: "gfx", label: { pt: "Gráficos", en: "Graphics" }, icon: Image, cards: [
    C("q", "Qualidade", "Quality", [VIS_ROW, "settings:texture_detail", RT_ROW, "env:LARP_MIP_BIAS", "settings:scaling_mode", "settings:taa", "env:LARP_VRS"], { more: ["env:LARP_RT", "menu:graphics_preset"] }),
    C("pic", "Imagem", "Picture", ["settings:exposure", "settings:gamma"]),
    C("world", "Mundo", "World", ["settings:draw_scale", "settings:crowd_density", "settings:traffic_density"]),
    C("fx", "Efeitos", "Effects", ["settings:motion_blur", "settings:motion_blur_limit", "settings:motion_blur_scale", "settings:vignette", "settings:film_grain"]),
  ] },
  { key: "upscale", label: { pt: "Upscaling e quadros", en: "Upscaling and frames" }, icon: ScanLine, cards: [
    C("up", "Upscaler", "Upscaler", ["settings:upscaler", "settings:upscaler_mode", "settings:upscaler_sharpening", "env:LARP_SHARPENER", "env:LARP_DLSS_PRESET", "env:LARP_DLSS_INT8", "env:LARP_FSR_VERSION"]),
    C("fg", "Geração de quadros", "Frame generation", [FG_ROW, FPS_OPT], { more: ["env:LARP_FG_HUDLESS", "env:LARP_XEFG_HUDLESS", "env:LARP_FG_PACE_MADE"] }),
  ] },
  { key: "latency", label: { pt: "Latência", en: "Latency" }, icon: Gauge, cards: [
    C("lat", "Baixa latência", "Low latency", [LAT_ROW]),
    C("pace", "Ritmo", "Pacing", ["env:LARP_NO_TEARING", "env:LARP_CORES"], { more: ["env:LARP_REFLEX_SLEEP", "env:LARP_WAIT_SPIN_US", "settings:frame_rate"] }),
  ] },
  { key: "perf", label: { pt: "Desempenho", en: "Performance" }, icon: Cpu, cards: [
    C("vram", "Memória de vídeo", "Video memory", ["menu:console", "options:stream_budget", "menu:card_budget", "settings:nvapi_cvv", "env:LARP_TEX_TOP_MIP_DROP", "env:LARP_IDLE_TRIM"]),
    C("cpu", "Processador", "Processor", ["env:LARP_DEFER_LISTS", "env:LARP_NO_ECOQOS", "env:LARP_ASYNC_COMPUTE", "settings:preload_threads", "env:LARP_SUBRENDER_WORKERS", "settings:keep_graphics_pipelines"]),
    C("auto", "Ajuste automático", "Automatic adjustment", [AUTO_ROW]),
  ] },
  { key: "controls", label: { pt: "Controles", en: "Controls" }, icon: Gamepad2, cards: [
    C("in", "Entrada", "Input", ["menu:controls", "menu:prompts", "controls:enabled"]),
    C("mouse", "Mouse", "Mouse", ["controls:sensitivity", "controls:ads_sensitivity", "controls:invert_y", "controls:wheel_invert"], { more: [
      "controls:walk", "controls:walk_scale", "controls:lmb_melee", "controls:stick_drag_range", "controls:wheel_radial_panels", "env:LARP_MOUSE_CAMERA",
      "env:LARP_MOUSE_CAMERA_SENS", "env:LARP_MAP_MOUSE", "env:LARP_MAP_WHEEL_INVERT", "env:LARP_MAP_DRAG_INVERT", "env:LARP_MAP_DRAG_SENS", "env:LARP_IME_DETACH"] }),
    C("veh", "Veículos e voo", "Vehicles and flight", ["controls:vehicle_auto_center", "controls:keyboard_driving", "controls:flight_mouse"]),
    C("pad", "Controle e DualSense", "Controller and DualSense", ["menu:ds_triggers", "menu:ds_trigger_strength", "menu:ds_lightbar", "menu:ds_haptics", "menu:haptics_gain", "env:LARP_DS_TRIGGER_RUMBLE", "env:LARP_DS_TOUCHPAD", "env:LARP_DUALSENSE"]),
    C("keys", "Teclas", "Keys", [PROFILE_OPT], { moreRe: /^controls:bind:/, moreT: "keys" }),
  ] },
  { key: "ui", label: { pt: "Som e interface", en: "Sound and interface" }, icon: Volume2, cards: [
    C("lang", "Idioma", "Language", ["settings:language"]),
    C("hud", "HUD e radar", "HUD and radar", ["settings:hud_placement", "settings:hud_scale", "menu:perf_overlay", "menu:advisor", "menu:panel_scale", "menu:panel_corner", "menu:panel_opacity", "menu:panel_color"],
      { more: ["menu:panel_small_detail", "menu:panel_shown", "env:LARP_EXPERIMENTAL_VIRTUAL_HUD", "env:LARP_LOADING_SCREEN"] }),
    C("menu", "Menu do jogo", "Game menu", ["menu:style", "menu:see", "menu:text", "hotkey:F10", "hotkey:F9"]),
    C("snd", "Som", "Sound", ["env:LARP_AUDIO_LOCK", "env:LARP_DSP_REVERB", "env:LARP_XMA_PRIORITY", "env:LARP_AUDIO_ASYNC"]),
  ] },
  { key: "adv", label: { pt: "Avançado", en: "Advanced" }, icon: Wrench, cards: [] },
];
const TAB_IDX = new Map(TABS.map((t, i) => [t.key, i]));
const ADV_KEYS: AdvKey[] = ["exp", "upadv", "perf", "native", "paths", "diag"];
/** O grupo do Avançado de cada aba de catalogo (g): o grupo 1 que nao esta no cartao vai para "Upscaling e quadros avançado". */
const G_TAB: Record<number, TabKey> = { 0: "gfx", 1: "upscale", 2: "latency", 3: "perf", 4: "display", 5: "display", 6: "controls", 7: "controls", 8: "ui", 9: "ui" };
/** Chaves que a tela grava por uma linha propria (Geracao de quadros, Baixa latencia, Limite de FPS): nunca soltas. */
const OWNED: Record<string, string> = {
  "settings:frame_generator": FG_ROW, "settings:frame_generation": FG_ROW, "env:LARP_DLSS_INT8_FG": FG_ROW,
  [FPS_ENV]: FPS_OPT, "settings:reflex": LAT_ROW, "settings:antilag2": LAT_ROW,
};
const CARD_TAB = new Map<string, TabKey>();
for (const t of TABS) for (const c of t.cards) for (const id of [...c.ids, ...(c.more ?? [])]) CARD_TAB.set(id, t.key);
for (const [id, row] of Object.entries(OWNED)) CARD_TAB.set(id, CARD_TAB.get(row) ?? "upscale");

/** Variantes que brigam com uma linha da vista (outra Resolucao, o mesmo preparo de shaders na abertura):
 *  ficam no Avancado, com nome proprio, para a vista ter uma fonte so por opcao. */
const FORCE_ADV: Record<string, AdvKey> = {
  "env:LARP_NATIVE_OUTPUT": "exp", "env:LARP_NATIVE_SIZE": "exp", "env:LARP_PRELOAD_THREADS": "perf",
};

function advGroup(o: OptDef): AdvKey | null {
  if (FORCE_ADV[o.id]) return FORCE_ADV[o.id];
  if (CARD_TAB.has(o.id) || o.id.startsWith("controls:bind:")) return null;
  if (o.section === "dev" || o.g === 11) return "diag";
  if (o.section === "experimental") return "exp";
  if (o.g === 10) return "paths";
  if (o.g === 12) return "native";
  if (o.g === 1) return "upadv";
  // Desempenho: so os cartoes ficam na aba; o resto (internos do motor) vai para o Avancado
  if (G_TAB[o.g] === "perf") return "perf";
  return null;
}
function tabOf(o: OptDef): TabKey {
  return CARD_TAB.get(o.id) ?? (o.id.startsWith("controls:bind:") ? "controls" : advGroup(o) ? "adv" : G_TAB[o.g] ?? "adv");
}

/** Cascata: o filho so aparece (recuado, abaixo do pai) quando o valor do pai pede. */
const isOn = (v: string | null) => v !== null && v !== "0" && v !== "off";
/** `up`: alem do pai, o upscaler escolhido tambem precisa pedir (o filtro de nitidez e filho da Nitidez so com DLSS ou XeSS). */
const PARENT: Record<string, { p: string; when: (v: string | null) => boolean; up?: (v: string | null) => boolean }> = {
  "env:LARP_HDR_MAX_NITS": { p: "env:LARP_HDR", when: (v) => v === "1" },
  "env:LARP_HDR_PAPER_WHITE": { p: "env:LARP_HDR", when: (v) => v === "1" },
  "settings:motion_blur_limit": { p: "settings:motion_blur", when: (v) => v === null || isOn(v) },
  "settings:motion_blur_scale": { p: "settings:motion_blur", when: (v) => v === null || isOn(v) },
  "settings:upscaler_mode": { p: "settings:upscaler", when: (v) => v !== "off" },
  "settings:upscaler_sharpening": { p: "settings:upscaler", when: (v) => v === null || v === "dlss" || v === "fsr" || v === "xess" },
  "env:LARP_SHARPENER": { p: "settings:upscaler_sharpening", when: () => true, up: (v) => v === null || v === "dlss" || v === "xess" },
  "env:LARP_DLSS_PRESET": { p: "settings:upscaler", when: (v) => v === "dlss" },
  "env:LARP_DLSS_INT8": { p: "settings:upscaler", when: (v) => v === "dlss" },
  "env:LARP_FSR_VERSION": { p: "settings:upscaler", when: (v) => v === "fsr" },
};
/** Quantas linhas um cartao mostra antes do "Mais opções". */
const CARD_MAX = 8;
/** Fracao da imagem interna por modo do upscaler (o resumo do topo de Upscaling e quadros). */
const MODE_SCALE: Record<string, number> = { native: 1, "ultra quality": 0.77, quality: 2 / 3, balanced: 0.58, performance: 0.5, "ultra performance": 1 / 3 };

type Ask =
  | { kind: "lower"; o: OptDef; v: string }
  | { kind: "profile"; o: OptDef; v: string }
  | { kind: "reset"; o: OptDef }
  | { kind: "undo"; o: OptDef; v: string | null }
  | { kind: "group"; name: string; ids: string[] }
  | { kind: "ultra"; list: { o: OptDef; from: string | null; to: Level }[]; low: boolean }
  | { kind: "ultraUndo"; ids: string[] }
  | { kind: "visual"; fam: Fam; key: string; list: { o: OptDef; from: string | null; to: string | null }[]; skipped: number; pkg?: boolean }
  | { kind: "visualUndo"; fam: Fam; ids: string[] }
  | { kind: "quality"; o: OptDef; v: string }
  | { kind: "fgPkg"; tech: FgTech; mult: string | null };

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
function visualPlan(plan: VisualPlan, s: OptionsStatus, x: PageTxt): { list: { o: OptDef; from: string | null; to: string | null }[]; skipped: number } {
  const list: { o: OptDef; from: string | null; to: string | null }[] = [];
  let skipped = 0;
  for (const [id, to] of Object.entries(plan)) {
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

/** O plano da familia que bate com o estado de agora (so as opcoes que esta tela grava contam), ou null. */
function visualNow(fam: Fam, s: OptionsStatus): string | null {
  return FAM_KEYS[fam].find((k) => Object.entries(PLANS[fam][k]).every(([id, to]) => {
    const o = OPT_BY_ID.get(id);
    if (!o || (o.access !== "write" && !kitFree(o))) return true;
    return atTarget(o, s.values[id]?.current, to);
  })) ?? null;
}

/** O padrao do catalogo em texto de jogador: "default (off)" vira "Desligado", "default" vira "Padrão". */
function defText(o: OptDef, lang: Lang, x: PageTxt): string {
  const d = tx(o.def, lang).trim();
  const m = /^default\s*(?:\((.*)\))?$/i.exec(d);
  if (!m) return d;
  if (!m[1]) return x.dflt;
  const inner = m[1].trim();
  return /^[\w.-]+$/.test(inner) ? valLabel(inner, x, (o.rule?.values ?? []).includes("0")) : inner;
}

function helpText(o: OptDef, lang: Lang, x: PageTxt, cur: string | null, showCur: boolean, auto: string | null = null): string {
  const h = x.help;
  const imp = [o.impact.quality && `${h.q}: ${tx(o.impact.quality, lang)}`, o.impact.performance && `${h.p}: ${tx(o.impact.performance, lang)}`, o.impact.latency && `${h.l}: ${tx(o.impact.latency, lang)}`].filter(Boolean).join("; ");
  const marks = [o.restart && x.b.restart, o.nvidia && !NV_MIXED.has(o.id) && x.b.nvidia, o.amd && x.b.amd, o.latency && x.b.latency, o.lowers && x.b.lowers, o.section === "experimental" && x.b.exp].filter(Boolean).join(" · ");
  const alias = (ALIAS[o.id] ?? []).map((id) => OPT_BY_ID.get(id)).filter((a): a is OptDef => !!a)
    .map((a) => tx(a.label, lang));
  const c = chosen(o, cur);
  return [
    tx(o.desc, lang),
    showCur ? `${x.current}: ${c !== null ? valLabel(c, x, false) : auto !== null ? autoText(o, auto, x) : x.notSet} · ${x.def}: ${defText(o, lang, x)}` : `${x.def}: ${defText(o, lang, x)}`,
    alias.length > 0 && `${x.alsoFrom}: ${alias.join("; ")}`,
    imp && `${h.impact}: ${imp}`,
    // a lista crua de valores, os conflitos e a placa do catalogo ficam fora: so o que o jogador usa
    o.rule?.keys && x.keysHint,
    o.risk && `${h.risk}: ${tx(o.risk, lang)}`,
    marks,
  ].filter(Boolean).join("\n\n");
}

/** Busca: sem acento e sem maiusculas, por comeco de palavra, no rotulo e na descricao (PT e EN). */
const fold = (s: string) => s.normalize("NFD").replace(/[̀-ͯ]/g, "").toLowerCase();
function matches(o: OptDef, q: string): boolean {
  const toks = fold(q).split(/\s+/).filter(Boolean);
  if (!toks.length) return false;
  const all = [o, ...(ALIAS[o.id] ?? []).map((id) => OPT_BY_ID.get(id)).filter((a): a is OptDef => !!a)];
  const words = all.flatMap((a) => [a.label.pt, a.label.en, a.desc.pt, a.desc.en]).flatMap((t) => fold(t).split(/[^a-z0-9]+/)).filter(Boolean);
  return toks.every((t) => words.some((w) => w.startsWith(t)));
}

/** "Automático: ligado nesta placa": o valor que a abertura poe sozinha numa linha sem escolha (auto_value). */
function autoText(o: OptDef, v: string, x: PageTxt): string {
  const bool = (o.rule?.values ?? []).includes("0");
  return x.autoNow.byVal[`${o.id}=${v}`] ?? tpl(x.autoNow.is, { v: valLabel(v, x, bool) });
}

/** Nomes de valor proprios de uma opcao (os numeros que o jogo grava viram o nome do menu). */
const VAL_T: Record<string, Record<string, T2>> = {
  "settings:sync_interval": { "1": { pt: "Todo quadro", en: "Every frame" }, "2": { pt: "A cada 2", en: "Every 2" }, "3": { pt: "A cada 3", en: "Every 3" }, "4": { pt: "A cada 4", en: "Every 4" } },
  "settings:taa": { "0": { pt: "Desligado", en: "Off" } },
  "env:LARP_SKIP_BINK": { "1": { pt: "Logos", en: "Logos" } },
  "env:LARP_CORES": { title: { pt: "Console", en: "Console" } },
};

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

/** Uma linha de cartao: a opcao (ou pseudo linha) e se e filha de cascata. */
type Entry = { id: string; o?: OptDef; child: boolean };

export function LarpOptions() {
  const { lang } = useI18n();
  const { toast, kitBusy, game, track, refreshKit, prefs, refreshPrefs, info, kit } = useStore();
  const rtMode: RtMode = prefs?.rt_mode ?? "auto";
  const x = TXT[lang];
  const v = x.v;
  const [stRaw, setSt] = useState<OptionsStatus | null>(null);
  // ação do kit ou jogo abertos agora (estado ao vivo do launcher): trava os controles na hora, sem esperar erro do backend
  const st = useMemo(() => (stRaw ? { ...stRaw, kit_busy: stRaw.kit_busy || kitBusy, running: stRaw.running || game.running } : null), [stRaw, kitBusy, game.running]);
  const [loading, setLoading] = useState(true);
  const [ti, setTi] = useState(() => {
    const k = takeOptionsTab();
    return k ? TAB_IDX.get(k as TabKey) ?? 0 : 0;
  });
  const [q, setQ] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  // os folds abertos ("Mais opções" de cada cartao, grupos do Avancado): fechados por padrao
  const [open, setOpen] = useState<Set<string>>(() => new Set());
  const toggle = (k: string) => setOpen((s) => { const n = new Set(s); if (n.has(k)) n.delete(k); else n.add(k); return n; });
  // a linha que o popover da proxima abertura pediu: abre o fold dela, rola ate ela e pisca
  const [focusId, setFocusId] = useState<string | null>(null);
  // a ultima mudanca feita por aqui (ids que mudaram): o Desfazer do cabecalho volta todas juntas
  const [lastIds, setLastIds] = useState<string[]>([]);

  const [pad, setPad] = useState<PadSdl | null>(null);
  // o pacote DLSS INT8 (opcional): escolher DLSS INT8 baixa antes de gravar quando falta
  const [int8Missing, setInt8Missing] = useState<boolean | null>(null);
  const [pkgTick, setPkgTick] = useState(0);
  useEffect(() => {
    void api.pkgStatus().then((items) => {
      const i8 = items.find((i) => i.id === "dlss-int8");
      setInt8Missing(i8 ? i8.status === "missing" : null);
    }, () => undefined);
  }, [kitBusy, pkgTick]);
  // o perfil que o ajuste automatico sugere para esta placa (autotune.rs suggest_profile): so uma marca
  const [perfSug, setPerfSug] = useState<PerfKey | null>(null);
  useEffect(() => { void api.autotuneStatus().then((a) => setPerfSug(perfKeyOf(a.suggest?.profile)), () => undefined); }, []);
  const loadPad = useCallback(() => { void api.padsdlStatus().then(setPad, () => undefined); }, []);
  // so a leitura pedida por ultimo entra na tela: uma que comecou antes de uma escrita e chegou depois
  // traria o valor antigo de volta
  const seq = useRef(0);
  const load = useCallback(async () => {
    const n = ++seq.current;
    setLoading(true);
    let r: OptionsStatus | null = null;
    try { r = await readOptions(); } catch { r = null; }
    if (n !== seq.current) return;
    setSt(r);
    loadPad();
    setLoading(false);
  }, [loadPad]);
  useEffect(() => { void load(); }, [load]);
  // quando a ação do kit termina, relê os arquivos (ela pode ter mudado opções)
  const wasBusy = useRef(kitBusy);
  useEffect(() => { if (wasBusy.current && !kitBusy) void load(); wasBusy.current = kitBusy; }, [kitBusy, load]);
  // o Recomendado grava por fora: relê
  useEffect(() => {
    const on = () => void load();
    window.addEventListener(OPTIONS_CHANGED, on);
    return () => window.removeEventListener(OPTIONS_CHANGED, on);
  }, [load]);

  // busca: Ctrl+F e "/" levam ao campo; Esc limpa e, de novo, sai do campo
  const searchRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      const typing = e.target instanceof HTMLElement && (e.target.tagName === "INPUT" || e.target.tagName === "TEXTAREA" || e.target.isContentEditable);
      if ((e.ctrlKey && e.key.toLowerCase() === "f") || (e.key === "/" && !typing)) { e.preventDefault(); searchRef.current?.focus(); searchRef.current?.select(); }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const label = (o: OptDef) => tx(o.label, lang);
  const query = q.trim();
  const tab = TABS[ti];
  // as variaveis so da build nativa do kit aparecem so com ela; as lidas so por algumas builds so com uma delas
  const nat = !!st?.native;
  const toks = (st?.builds ?? []).join(",");
  const vendor = st?.gpu_vendor ?? "";
  const vis = useMemo(() => {
    const have = toks ? toks.split(",") : [];
    return OPTS.filter((o) => (!o.native || nat) && fitsBuilds(o, have) && !ALIASED.has(o.id)
      && !(AMD_ONLY.has(o.id) && vendor !== "amd"));
  }, [nat, toks, vendor]);
  const visIds = useMemo(() => new Set(vis.map((o) => o.id)), [vis]);
  const isMod = (o: OptDef) => canWrite(o, st) && !!st?.values[o.id]?.modified;
  const modifiedIn = (t: TabDef) => vis.filter((o) => tabOf(o) === t.key && isMod(o)).length;

  // a placa para a geracao de quadros: classe (kit ou leitura do Windows), nome, desbloqueio do kit e INT8 na build
  const cls = gpuClass(info, kit);
  const cur = (id: string) => st?.values[id]?.current ?? null;
  // o desbloqueio vale so com a DLL na instalacao E ligado no menu do perfil (mfg_unlocker = 1)
  const unlockOn = /^(1|true|on|yes)$/i.test((cur("menu:mfg_unlocker") ?? kit?.menu?.mfg_unlocker ?? "").trim());
  const fgGpu: FgGpu = { cls, name: info?.gpu ?? kit?.gpu?.name ?? "", unlocker: !!kit?.capabilities?.mfg_unlocker && unlockOn, int8: visIds.has("env:LARP_DLSS_INT8") };
  const techNow = fgTechOf(cur, fgGpu);

  /** Aplica o resultado de uma escrita: ja (otimista, o que o pedido diz), depois o que o backend devolve
   *  e por fim uma releitura dos arquivos, para nenhum controle ficar com o valor antigo. */
  const optimistic = (changes: OptChange[]) => setSt((s) => {
    if (!s) return s;
    const values = { ...s.values };
    for (const c of changes) {
      const val = values[c.id];
      if (c.op === "set") values[c.id] = { current: c.value, modified: true, undo: true, undo_value: val?.current ?? null };
      else if (c.op === "default") values[c.id] = { current: null, modified: false, undo: true, undo_value: val?.current ?? null };
      else if (val) values[c.id] = { current: val.undo_value, modified: !!val.undo_value && val.undo_value !== "default", undo: false, undo_value: null };
    }
    return { ...s, values };
  });
  const run = async (id: string, p: () => Promise<OptionsStatus>, ok: string, changes: OptChange[] = [], undoable = true): Promise<boolean> => {
    setBusy(id);
    const before = stRaw;
    seq.current++;
    if (changes.length) optimistic(changes);
    let done = false;
    try {
      const r = await p();
      seq.current++;
      setSt(r);
      invalidateOptions();
      toast(ok, "ok");
      // o Desfazer do cabecalho: o que mudou nesta escrita e a tela grava
      if (undoable && before) {
        const ids = Object.keys(r.values).filter((k) => (before.values[k]?.current ?? null) !== (r.values[k]?.current ?? null) && r.values[k]?.undo
          && !!OPT_BY_ID.get(k) && canWrite(OPT_BY_ID.get(k)!, r));
        if (ids.length) setLastIds(ids);
      }
      window.dispatchEvent(new Event(OPTIONS_CHANGED));
      done = true;
    } catch { invalidateOptions(); if (before) setSt(before); await load(); }
    setBusy(null);
    return done;
  };
  const setValue = (o: OptDef, val0: string, confirmed = false) => {
    const val = checkValue(o, val0, st?.builds ?? []);
    if (val === null) { toast(`${x.invalid}: ${val0}`, "warn"); return; }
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
  /** Geracao de quadros: tecnologia + multiplicador num lote so do backend (options.rs fg_changes). */
  const pickFg = async (tech: FgTech, mult: string | null, pkgOk = false) => {
    if (tech === "dlss-int8" && int8Missing === true && !pkgOk) { setAsk({ kind: "fgPkg", tech, mult }); return; }
    const plan = fgPlan(tech, mult, cur);
    const ch: OptChange[] = Object.entries(plan).map(([id, val]) => (val === null ? { id, op: "default" as const } : { id, op: "set" as const, value: val }));
    const shown = tech === "off" ? v.up.names.off : `${v.up.names[tech]} ${plan["settings:frame_generation"] ?? ""}`.trim();
    // o Reflex que o lote liga junto (a geracao DLSS nao roda sem ele): o aviso conta as duas mudancas
    const msg = tpl(v.up.saved, { v: shown }) + (plan["settings:reflex"] === "on" ? v.up.reflexOn : "");
    await run(FG_ROW, () => api.optionsSetFrameGeneration(tech, mult), msg, ch);
  };
  /** Gerador alternativo (MVFG, DittoSR) do Avancado: gerador e multiplicador no mesmo lote (2x se estava desligado). */
  const pickAltFg = (gen: string) => {
    if (gen === "none") { if (techNow === "other") void pickFg("off", null); return; }
    const m = (cur("settings:frame_generation") ?? "").trim().toLowerCase();
    const ch: OptChange[] = [{ id: "settings:frame_generator", op: "set", value: gen }];
    if (!/^[2-6]x$/.test(m)) ch.push({ id: "settings:frame_generation", op: "set", value: "2x" });
    if (cur("env:LARP_DLSS_INT8_FG")) ch.push({ id: "env:LARP_DLSS_INT8_FG", op: "default" });
    void batch(FG_ROW, ch, tpl(v.up.saved, { v: valLabel(gen, x, false) }));
  };
  // o ultimo lote do "Qualidade ultra": id -> alvo gravado (o desfazer confere que cada um ainda esta no alvo)
  const [ultraBatch, setUltraBatch] = useState<Record<string, string | null>>(() => parseBatch(localStorage.getItem(ULTRA_KEY)));
  const keepUltra = (b: Record<string, string | null>) => {
    setUltraBatch(b);
    if (Object.keys(b).length) localStorage.setItem(ULTRA_KEY, JSON.stringify(b)); else localStorage.removeItem(ULTRA_KEY);
  };
  // o ultimo lote de cada familia (Estilo visual, perfil de desempenho, INT8: id -> alvo, null = Padrao)
  const [batches, setBatches] = useState<Record<Fam, Record<string, string | null>>>(
    () => Object.fromEntries(FAMS.map((f) => [f, parseBatch(localStorage.getItem(BATCH_KEY[f]))])) as Record<Fam, Record<string, string | null>>);
  const keepBatch = (fam: Fam, b: Record<string, string | null>) => {
    setBatches((m) => ({ ...m, [fam]: b }));
    if (Object.keys(b).length) localStorage.setItem(BATCH_KEY[fam], JSON.stringify(b)); else localStorage.removeItem(BATCH_KEY[fam]);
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
      if (!r?.ok) { if (r) toast(x.ess.qFail, "warn"); await load(); return; }
      void refreshKit();
      const saved = await run(a.o.id, () => api.optionsSet(a.o.id, a.v), tpl(x.ess.qDone, { v: valLabel(a.v, x, false) }), [{ id: a.o.id, op: "set", value: a.v }]);
      if (!saved) { await track(() => api.kitTweak("desempenho", true)); void refreshKit(); await load(); }
    }
    else if (a.kind === "fgPkg") {
      // DLSS INT8 sem o pacote no PC: baixa primeiro; sem o pacote nada e gravado
      setBusy(FG_ROW);
      toast(x.int8.dl);
      const r = await track(() => api.pkgInstall(["dlss-int8"]));
      setBusy(null);
      const out = r?.find((y) => y.id === "dlss-int8");
      setPkgTick((n) => n + 1);
      if (!out?.ok) { if (r) toast(tpl(x.int8.dlFail, { r: pkgFailText(out?.code, lang) }), "warn"); return; }
      void refreshKit();
      await pickFg(a.tech, a.mult, true);
    }
    else if (a.kind === "reset") await run(a.o.id, () => api.optionsReset([a.o.id], "default"), x.restored, [{ id: a.o.id, op: "default" }]);
    else if (a.kind === "undo") await run(a.o.id, () => api.optionsReset([a.o.id], "previous"), x.undone, [{ id: a.o.id, op: "previous" }], false);
    else if (a.kind === "ultra") {
      const ch = a.list.map((c) => ({ id: c.o.id, op: "set" as const, value: c.to }));
      if (await run("ultra", () => api.optionsApply(ch), tpl(x.ult.done, { n: ch.length }), ch)) keepUltra(Object.fromEntries(ch.map((c) => [c.id, c.value])));
    } else if (a.kind === "ultraUndo") {
      const ch = a.ids.map((id) => ({ id, op: "previous" as const }));
      if (await run("ultra", () => api.optionsApply(ch), x.ult.undone, ch, false)) keepUltra({});
    } else if (a.kind === "visual") {
      const ch: OptChange[] = a.list.map((c) => (c.to === null ? { id: c.o.id, op: "default" as const } : { id: c.o.id, op: "set" as const, value: c.to }));
      const name = famName(a.fam, a.key, x);
      const left = a.skipped === 1 ? x.vis.skippedOne : a.skipped > 1 ? tpl(x.vis.skippedN, { k: a.skipped }) : "";
      const msg = [tpl(famTxt(a.fam, x).done, { v: name, n: ch.length }), left].filter(Boolean).join(". ");
      if (await run(`visual:${a.fam}`, () => api.optionsApply(ch), msg, ch)) keepBatch(a.fam, Object.fromEntries(a.list.map((c) => [c.o.id, c.to])));
    } else if (a.kind === "visualUndo") {
      const ch = a.ids.map((id) => ({ id, op: "previous" as const }));
      if (await run(`visual:${a.fam}`, () => api.optionsApply(ch), famTxt(a.fam, x).undone, ch, false)) keepBatch(a.fam, {});
    } else await run(`tab:${a.name}`, () => api.optionsReset(a.ids, "default"), x.restored, a.ids.map((id) => ({ id, op: "default" as const })));
  };

  // o Desfazer do cabecalho: so enquanto cada valor ainda e o que esta tela gravou
  const undoIdsNow = st && lastIds.length && lastIds.every((id) => st.values[id]?.undo) ? lastIds : null;
  const undoLast = () => {
    if (!undoIdsNow) return;
    const ch = undoIdsNow.map((id) => ({ id, op: "previous" as const }));
    void run("undo", () => api.optionsApply(ch), v.recent, ch, false).then((ok) => { if (ok) setLastIds([]); });
  };

  // estado: uma faixa so (jogo aberto > kit ocupado > sem a parte do kit > sem kit)
  const strip = !st ? null : st.running ? { t: x.running, tone: "bad" } : st.kit_busy ? { t: x.busy, tone: "wait" }
    : st.kit_state && !st.medir ? { t: x.noMedir, tone: "warn" } : !st.kit_state ? { t: v.status.noKit, tone: "muted" } : null;

  // "Qualidade ultra": no Experimental do Avancado (um alvo por opcao; so sobe o que esta abaixo)
  const vramMb = info?.vram_mb ?? null;
  const ultraTodo = st
    ? ULTRA_OPTS.map((o) => ({ o, from: st.values[o.id]?.current ?? null, to: ultraTarget(o.key, vramMb) })).filter((c) => needsRaise(c.from, c.to))
    : [];
  const ultraWhy = ULTRA_OPTS.length ? blocked(ULTRA_OPTS[0], st, x) : "";
  const ultraIds = Object.keys(ultraBatch);
  const ultraUndoable = !!st && ultraIds.length > 0 && ultraIds.every((id) => st.values[id]?.undo && (st.values[id]?.current ?? null) === ultraBatch[id]);
  const famNow = (fam: Fam) => (st ? visualNow(fam, st) : null);
  const visNow = famNow("vis");
  const perfNow = famNow("perf");
  const pickPlan = (fam: Fam, k: string) => {
    if (!st) return;
    const p = visualPlan(PLANS[fam][k], st, x);
    if (!p.list.length) {
      toast(p.skipped === 1 ? x.vis.skippedOne : p.skipped > 1 ? tpl(x.vis.skippedN, { k: p.skipped }) : tpl(famTxt(fam, x).none, { v: famName(fam, k, x) }), p.skipped ? "warn" : "ok");
      return;
    }
    setAsk({ kind: "visual", fam, key: k, ...p });
  };
  // perfil de agora; sem nenhum, "Personalizado" e quanto difere do ultimo aplicado por aqui
  const perfOpt = OPT_BY_ID.get(Object.keys(PERF.stock)[0]);
  const perfWhy = perfOpt ? blocked(perfOpt, st, x) : "";
  const lastPerf = PERF_KEYS.find((k) => {
    const b = batches.perf;
    const ids = Object.keys(b);
    return ids.length > 0 && ids.every((id) => (PERF[k][id] ?? null) === b[id]);
  }) ?? null;
  const perfDiff = st && !perfNow && lastPerf
    ? Object.entries(PERF[lastPerf]).filter(([id, to]) => { const o = OPT_BY_ID.get(id); return !!o && o.access === "write" && !atTarget(o, st.values[id]?.current, to); }).length
    : 0;

  // proxima abertura: so as escolhas do jogador (o que o launcher poe sozinho nao conta nem aparece)
  const nextList = useMemo(() => (st?.env_active ?? []).map((e) => {
    const i = e.indexOf("=");
    const name = i < 0 ? e : e.slice(0, i);
    const o = OPT_BY_ID.get(`env:${name}`);
    return o && chosen(o, st?.values[o.id]?.current) !== null ? { o, val: i < 0 ? "" : e.slice(i + 1) } : null;
  }).filter((e): e is { o: OptDef; val: string } => !!e), [st]);

  // ir ate uma opcao (popover, busca): troca de aba, abre o fold dela, rola e pisca
  const jump = (id: string) => {
    const o = OPT_BY_ID.get(id);
    if (!o) return;
    const row = OWNED[id] ?? id;
    setQ("");
    setTi(TAB_IDX.get(tabOf(o)) ?? 0);
    setFocusId(row);
  };
  // trocar de aba volta a rolagem ao topo (o main guarda a da aba anterior); o pulo para uma opcao rola depois
  useLayoutEffect(() => { document.getElementById("main")?.scrollTo({ top: 0 }); }, [ti]);
  useEffect(() => {
    if (!focusId) return;
    const t = window.setTimeout(() => {
      const el = document.querySelector<HTMLElement>(`[data-opt="${CSS.escape(focusId)}"]`);
      if (el) { el.scrollIntoView({ block: "center", behavior: "smooth" }); el.classList.add("flash"); window.setTimeout(() => el.classList.remove("flash"), 1200); }
      setFocusId(null);
    }, 60);
    return () => window.clearTimeout(t);
  }, [focusId, ti]);

  const rowProps = { st: st!, x, lang, busy: busy !== null, onSet: setValue, onClear: clearValue, onAsk: setAsk, onBatch: batch };
  const padLine = !pad ? null : pad.installed ? (pad.version ? tpl(x.pad.ok, { v: pad.version }) : x.pad.okNoVer) : pad.state === "foreign" && pad.wanted ? x.pad.foreign : null;

  /** Valor do pai para a cascata: o escolhido, ou o padrao do jogo quando e um dos valores. */
  const parentVal = (id: string): string | null => {
    const o = OPT_BY_ID.get(id);
    if (!o) return null;
    const c = chosen(o, cur(id));
    return c !== null ? c.trim().toLowerCase() : defaultValue(o);
  };
  /** As linhas de uma lista com a cascata: filho logo abaixo do pai e so quando o pai pede. */
  const entries = (ids: string[]): Entry[] => {
    const here = new Set(ids);
    const out: Entry[] = [];
    for (const id of ids) {
      if (id.startsWith("@")) { out.push({ id, child: false }); continue; }
      if (id === FPS_OPT && !visIds.has(FPS_OPT)) continue;
      // a aceleracao INT8 e so das RTX 20 e 30
      if (id === "env:LARP_DLSS_INT8" && !isRtx2030(fgGpu.name)) continue;
      const o = OPT_BY_ID.get(id);
      if (!o || !visIds.has(id) || OWNED[id]) continue;
      const par = PARENT[id];
      if (par && here.has(par.p) && visIds.has(par.p)) {
        if (!par.when(parentVal(par.p)) || (par.up && !par.up(parentVal("settings:upscaler")))) continue;
        out.push({ id, o, child: true });
      } else out.push({ id, o, child: false });
    }
    return out;
  };

  // ---------- linhas especiais ----------
  const upNa = cls !== "rtx" && (info || kit) ? ["dlss"] : [];
  const rowFor = (e: Entry): ReactNode => {
    if (!st) return null;
    const key = e.id;
    if (key === VIS_ROW) return <PresetRow key={key} id={key} label={v.vis} desc={v.visDesc} names={x.vis.names} keys={VISUAL_KEYS} now={visNow}
      tips={x.vis.tips} dis={!!ultraWhy || busy !== null} onPick={(k) => pickPlan("vis", k)} />;
    if (key === RT_ROW) return <RtRow key={key} st={st} x={x} busy={busy !== null} mode={rtMode}
      onPick={(m) => void run("rt", () => api.rtSetMode(m), tpl(x.rt.saved, { v: x.rt[m] }), [], false).then(() => refreshPrefs())} />;
    if (key === FG_ROW) return <FgRows key={key} st={st} x={x} lang={lang} gpu={fgGpu} busy={busy !== null} tech={techNow} onPick={(t, m) => void pickFg(t, m)} />;
    if (key === ALT_FG_ROW) return <AltFgRow key={key} st={st} x={x} busy={busy !== null} tech={techNow} onPick={pickAltFg} />;
    if (key === LAT_ROW) return <LatRow key={key} {...rowProps} tech={techNow} cls={cls} hasAl2={visIds.has("settings:antilag2")} />;
    if (key === AUTO_ROW) return <div key={key} className="opt-row opt-wide" data-opt={key}><AutoTunePane running={st.running} onProfile={(k) => pickPlan("perf", k)} profileNow={perfNow} perfNames={x.perf.names} /></div>;
    const o = e.o!;
    if (o.id === FPS_OPT) return <FpsRow key={key} {...rowProps} />;
    // o modo preso pelo ajuste desempenho do kit: escolhe aqui mesmo, o ajuste desliga depois de confirmar
    if (kitFree(o) && st.tweak_on) return <OptRow key={key} o={o} child={e.child} {...rowProps} st={{ ...st, tweak_on: false }} onSet={(oo, val) => setAsk({ kind: "quality", o: oo, v: val })} />;
    if (o.id === "settings:upscaler") return <OptRow key={key} o={o} child={e.child} {...rowProps} na={upNa} naNote={upNa.length ? v.up.dlssNa : undefined} />;
    return <OptRow key={key} o={o} child={e.child} {...rowProps} />;
  };

  /** Um cartao: titulo, ate CARD_MAX linhas e o resto (ou `more`) num "Mais opções (N)" fechado. */
  const cardView = (k: string, title: string, ids: string[], more: string[] = [], moreLabel?: string, foot?: ReactNode) => {
    const main = entries(ids);
    const tops = main.filter((e) => !e.child).length;
    let shown = main, extra: Entry[] = [];
    if (tops > CARD_MAX) {
      let n = 0, cut = main.length;
      for (let i = 0; i < main.length; i++) { if (!main[i].child) n++; if (n > CARD_MAX) { cut = i; break; } }
      shown = main.slice(0, cut); extra = main.slice(cut);
    }
    extra = [...extra, ...entries(more)];
    if (!shown.length && !extra.length) return null;
    const fk = `${tab.key}:${k}`;
    const isOpen = open.has(fk) || (!!focusId && extra.some((e) => e.id === focusId));
    return (
      <section className="o2-card" key={k} aria-label={title}>
        <h2 className="o2-ct">{title}</h2>
        <div className="o2-rows">{shown.map(rowFor)}</div>
        {foot}
        {extra.length > 0 && (
          <div className="o2-fold">
            <button type="button" className="o2-fbtn" aria-expanded={isOpen} onClick={() => toggle(fk)}>
              <ChevronRight size={15} aria-hidden className="o2-chev" />
              <span>{tpl(moreLabel ?? v.more, { n: extra.filter((e) => !e.child).length })}</span>
            </button>
            {isOpen && <div className="o2-rows o2-inset">{extra.map(rowFor)}</div>}
          </div>
        )}
      </section>
    );
  };

  /** As opcoes da aba que nenhum cartao lista vao para um ultimo cartao "Mais opções" (fechado). */
  const leftovers = (t: TabDef): string[] => {
    const listed = new Set(t.cards.flatMap((c) => [...c.ids, ...(c.more ?? [])]));
    return vis.filter((o) => tabOf(o) === t.key && !listed.has(o.id) && !OWNED[o.id] && !t.cards.some((c) => c.moreRe?.test(o.id))).map((o) => o.id);
  };

  const tabBody = (t: TabDef): ReactNode => {
    if (!st) return null;
    if (t.key === "adv") return advBody();
    const cards = t.cards.map((c) => {
      const moreRe = c.moreRe;
      const reIds = moreRe ? vis.filter((o) => moreRe.test(o.id)).map((o) => o.id) : [];
      const foot = c.key === "in" && padLine ? <p className="o2-note">{padLine}</p> : undefined;
      return cardView(c.key, tx(c.t, lang), c.ids, [...(c.more ?? []), ...reIds], c.moreT === "keys" ? v.keys : undefined, foot);
    });
    const rest = leftovers(t);
    return (
      <>
        {t.key === "gfx" && <ProfileBar x={x} names={x.perf.names} tips={x.perf.tips} now={perfNow} sug={perfSug} last={lastPerf} diff={perfDiff}
          dis={!!perfWhy || busy !== null} why={perfWhy} onPick={(k) => pickPlan("perf", k)} />}
        {t.key === "upscale" && upSummary()}
        {cards}
        {rest.length > 0 && cardView("rest", tx({ pt: "Outras", en: "Others" }, lang), [], rest)}
      </>
    );
  };

  /** "Saída 2560x1440, imagem interna 1707x960 (67%)": so com upscaler ligado e saida escolhida. */
  const upSummary = () => {
    const res = chosen(OPT_BY_ID.get("settings:resolution")!, cur("settings:resolution"));
    const up = parentVal("settings:upscaler");
    const mode = (chosen(OPT_BY_ID.get("settings:upscaler_mode")!, cur("settings:upscaler_mode")) ?? "performance").toLowerCase();
    const m = res ? /^(\d+)x(\d+)$/.exec(res) : null;
    const f = MODE_SCALE[mode];
    if (!m || up === "off" || !f) return null;
    const w = Math.round(Number(m[1]) * f), h = Math.round(Number(m[2]) * f);
    return <p className="o2-sum">{tpl(v.up.summary, { o: `${m[1]}x${m[2]}`, i: `${w}x${h}`, p: Math.round(f * 100) })}</p>;
  };

  // Avancado: cada grupo um fold fechado; o Experimental agrupado pelo grupo do catalogo
  const advBody = () => {
    const groups = ADV_KEYS.map((g) => ({ g, opts: vis.filter((o) => tabOf(o) === "adv" && advGroup(o) === g) })).filter((x2) => x2.opts.length);
    return (
      <>
        <p className="o2-lead">{v.advLead}</p>
        {groups.map(({ g, opts }) => {
          const fk = `adv:${g}`;
          const isOpen = open.has(fk) || (!!focusId && opts.some((o) => o.id === focusId));
          const byG = g === "exp" ? [...new Set(opts.map((o) => o.g))] : [null];
          return (
            <section className="o2-card o2-adv" key={g}>
              <button type="button" className="o2-fbtn big" aria-expanded={isOpen} onClick={() => toggle(fk)}>
                <ChevronRight size={16} aria-hidden className="o2-chev" />
                <span>{v.adv[g]}</span>
                <span className="o2-count">{opts.length}</span>
              </button>
              {isOpen && (
                <div className="o2-inset">
                  {(g === "exp" || g === "diag") && <p className="o2-warn"><Info size={13} aria-hidden />{v.advWarn}</p>}
                  {g === "exp" && (
                    <div className="o2-advacts">
                      {ultraUndoable && (
                        <button type="button" className="opt-pbtn" disabled={!!ultraWhy || !!busy} onClick={() => setAsk({ kind: "ultraUndo", ids: ultraIds })}>
                          <Undo2 size={12} aria-hidden />{x.ult.undo}
                        </button>
                      )}
                      <button type="button" className="opt-pbtn" disabled={!!ultraWhy || !!busy || !ultraTodo.length} title={ultraWhy || (!ultraTodo.length ? x.ult.none : x.ult.tip)}
                        onClick={() => setAsk({ kind: "ultra", list: ultraTodo, low: lowVram(vramMb) })}>
                        <Sparkles size={12} aria-hidden />{x.ult.btn}
                      </button>
                    </div>
                  )}
                  {byG.map((gg) => {
                    const list = gg === null ? opts : opts.filter((o) => o.g === gg);
                    return (
                      <div key={String(gg)} className="o2-sub">
                        {gg !== null && byG.length > 1 && <h3 className="o2-st">{tx(OPT_GROUPS[gg], lang)}</h3>}
                        <div className="o2-rows">{entries([...(g === "upadv" ? [ALT_FG_ROW] : []), ...list.map((o) => o.id)]).map(rowFor)}</div>
                      </div>
                    );
                  })}
                </div>
              )}
            </section>
          );
        })}
      </>
    );
  };

  // busca: resultados agrupados por aba, cada um com o pai da cascata acima
  const found = useMemo(() => {
    if (!query) return null;
    const hit = vis.filter((o) => matches(o, query));
    const ids = new Set<string>();
    for (const o of hit) {
      const own = OWNED[o.id];
      if (own) { ids.add(own); continue; }
      const par = PARENT[o.id];
      if (par && visIds.has(par.p)) ids.add(par.p);
      ids.add(o.id);
    }
    return TABS.map((t) => ({ t, ids: [...ids].filter((id) => {
      if (id === FG_ROW) return t.key === "upscale";
      if (id === LAT_ROW) return t.key === "latency";
      const o = OPT_BY_ID.get(id);
      return !!o && tabOf(o) === t.key;
    }) })).filter((g) => g.ids.length);
  }, [query, vis, visIds]);
  const foundIn = (t: TabDef) => found?.find((g) => g.t.key === t.key)?.ids.length ?? 0;
  const searchRows = (ids: string[]): Entry[] => ids.map((id) => {
    if (id.startsWith("@")) return { id, child: false };
    const o = OPT_BY_ID.get(id)!;
    const par = PARENT[id];
    return { id, o, child: !!par && ids.includes(par.p) };
  });

  const askModal = ask ? (
    <Modal
      title={ask.kind === "lower" ? x.lowerTitle : ask.kind === "profile" ? x.prof.title : ask.kind === "reset" ? x.resetOneTitle : ask.kind === "undo" ? x.undoTitle
        : ask.kind === "ultra" ? x.ult.title : ask.kind === "ultraUndo" ? x.ult.undoTitle : ask.kind === "visual" ? tpl(famTxt(ask.fam, x).title, { v: famName(ask.fam, ask.key, x) })
        : ask.kind === "visualUndo" ? famTxt(ask.fam, x).undoTitle : ask.kind === "quality" ? x.ess.qTitle : ask.kind === "fgPkg" ? v.up.pkgTitle : x.resetGroupTitle}
      onClose={() => setAsk(null)}
      onConfirm={() => void doAsk()}
      confirmLabel={ask.kind === "quality" ? x.ess.qOk : ask.kind === "fgPkg" ? v.up.pkgOk : ask.kind === "lower" ? x.lowerOk : ask.kind === "profile" ? x.prof.ok : ask.kind === "undo" || ask.kind === "ultraUndo" || ask.kind === "visualUndo" ? x.undo : ask.kind === "ultra" ? x.ult.ok : ask.kind === "visual" ? x.vis.ok : x.reset}
      tone={ask.kind === "lower" || ask.kind === "ultra" ? "warn" : "normal"}
      enterConfirms
    >
      <p>
        {ask.kind === "lower" && tpl(x.lowerLead, { o: label(ask.o), v: ask.v, q: tx(ask.o.impact.quality, lang) || tx(ask.o.risk, lang) })}
        {ask.kind === "profile" && `${valLabel(ask.v, x, false)}: ${ask.v === "modern" ? x.prof.modern : ask.v === "classic" ? x.prof.classic : x.prof.custom} ${x.undoHint}`}
        {ask.kind === "reset" && tpl(x.resetOneLead, { o: label(ask.o), d: defText(ask.o, lang, x), c: st?.values[ask.o.id]?.current ?? x.notSet })}
        {ask.kind === "reset" && ask.o.id === PROFILE_OPT && ` ${x.prof.classic}`}
        {ask.kind === "undo" && tpl(x.undoLead, { o: label(ask.o), v: ask.v ?? x.larpDefault })}
        {ask.kind === "group" && tpl(x.resetGroupLead, { n: ask.ids.length, g: ask.name })}
        {ask.kind === "ultra" && tpl(x.ult.lead, { n: ask.list.length })}
        {ask.kind === "ultraUndo" && tpl(x.ult.undoLead, { n: ask.ids.length })}
        {ask.kind === "visual" && tpl(famTxt(ask.fam, x).lead, { n: ask.list.length, v: famName(ask.fam, ask.key, x) })}
        {ask.kind === "visualUndo" && tpl(famTxt(ask.fam, x).undoLead, { n: ask.ids.length })}
        {ask.kind === "quality" && tpl(x.ess.qLead, { v: valLabel(ask.v, x, false) })}
        {ask.kind === "fgPkg" && v.up.pkgLead}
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
                <span className="opt-chg"><i>{chosen(o, from) === null ? x.ult.titleDef : valLabel(from as string, x, o.ui === "toggle")}</i> <ArrowRight size={11} aria-hidden /> <b>{to === null ? x.ult.titleDef : valLabel(to, x, o.ui === "toggle")}</b></span>
              </li>
            ))}
          </ul>
        </>
      )}
      {ask.kind === "lower" && ask.o.latency && <p className="opts-lat">{tpl(x.latencyNote, { l: tx(ask.o.impact.latency, lang) })}</p>}
    </Modal>
  ) : null;

  return (
    <div className="o2">
      <header className="o2-head">
        <h1 className="page">{v.title}</h1>
        <label className="opts-search o2-search">
          <Search size={14} aria-hidden />
          <input ref={searchRef} type="search" value={q} placeholder={v.search} aria-label={v.search} onChange={(e) => setQ(e.target.value)}
            onKeyDown={(e) => { if (e.key === "Escape") { if (q) { e.preventDefault(); setQ(""); } else e.currentTarget.blur(); } }} />
          <kbd className="o2-kbd" aria-hidden>Ctrl+F</kbd>
        </label>
        <div className="o2-acts">
          <button type="button" className="btn sub sm o2-undo" disabled={!undoIdsNow || !!busy || !!strip && strip.tone === "bad"} title={v.undoTip} onClick={undoLast}>
            <Undo2 size={13} aria-hidden />{v.undo}
          </button>
          <ApplyRecommended />
          {st && <NextOpen x={x} lang={lang} list={nextList} running={st.running} busy={!!busy || st.running || st.kit_busy}
            onJump={(id) => jump(id)} onReset={(ids) => void run("next", () => api.optionsReset(ids, "default"), x.restored, ids.map((id) => ({ id, op: "default" as const })))} />}
        </div>
      </header>
      {strip && (
        <p className={`o2-strip ${strip.tone}`} role="status" aria-live="polite">
          {strip.tone === "wait" ? <Loader2 size={14} className="spinning" aria-hidden /> : <Info size={14} aria-hidden />}{strip.t}
        </p>
      )}

      <div className="o2-body">
        <nav className="o2-nav" aria-label={x.tabs}>
          {TABS.map((t, i) => {
            const n = query ? foundIn(t) : modifiedIn(t);
            const Ico = t.icon;
            const on = !query && i === ti;
            return (
              <button key={t.key} type="button" className={`o2-tab${on ? " on" : ""}${query && !n ? " dim" : ""}`} aria-current={on ? "page" : undefined}
                title={tx(t.label, lang)} onClick={() => { setTi(i); setQ(""); }}>
                <Ico size={16} aria-hidden />
                <span className="o2-tl">{tx(t.label, lang)}</span>
                {n > 0 && <span className="opts-n" title={query ? tpl(v.tabCount, { n }) : tpl(x.modifiedN, { n })}>{n}</span>}
              </button>
            );
          })}
        </nav>
        <div className="o2-main" role={query ? undefined : "tabpanel"} aria-label={query ? undefined : tx(tab.label, lang)}>
          {!st ? (loading ? <Skeleton h={300} /> : <Pane><NotReady /></Pane>) : found ? (
            found.length ? found.map(({ t, ids }) => (
              <section className="o2-card" key={t.key}>
                <h2 className="o2-ct">{tx(t.label, lang)}{t.key === "adv" && <span className="o2-tag">{v.advTag}</span>}</h2>
                <div className="o2-rows">{searchRows(ids).map(rowFor)}</div>
              </section>
            )) : (
              <p className="o2-empty">{tpl(v.noResults, { q: query })} <button type="button" className="opt-link" onClick={() => setQ("")}>{v.clear}</button></p>
            )
          ) : tabBody(tab)}
        </div>
      </div>
      {askModal}
    </div>
  );
}

/** Perfis de desempenho no topo de Graficos (segmentado grande); sem nenhum, "Personalizado" e o caminho de volta. */
function ProfileBar({ x, names, tips, now, sug, last, diff, dis, why, onPick }: {
  x: PageTxt; names: Record<PerfKey, string>; tips: Record<PerfKey, string>; now: PerfKey | string | null; sug: PerfKey | null; last: PerfKey | null; diff: number;
  dis: boolean; why: string | null; onPick: (k: PerfKey) => void;
}) {
  const v = x.v;
  return (
    <div className="o2-prof">
      <span className="o2-pl">{v.prof.label}</span>
      <div className="o2-pc">
        <div className="pills opt-pills o2-seg" role="radiogroup" aria-label={v.prof.label}>
          {PERF_KEYS.map((k) => (
            <button key={k} type="button" role="radio" aria-checked={now === k} className={now === k ? "on" : ""} disabled={dis}
              title={why || [tips[k], sug === k && now !== k && x.perf.sug].filter(Boolean).join(" ")} onClick={() => { if (now !== k) onPick(k); }}>
              <span className="pl">{names[k]}</span>{sug === k && now !== k && <i className="opt-pdot" aria-hidden />}
            </button>
          ))}
          {!now && <button type="button" role="radio" aria-checked className="on" disabled><span className="pl">{v.prof.custom}</span></button>}
        </div>
        <span className="o2-pd">
          {!now && last && diff > 0
            ? <>{tpl(v.prof.diff, { n: diff })} <button type="button" className="opt-link" disabled={dis} onClick={() => onPick(last)}>{tpl(v.prof.back, { v: names[last] })}</button></>
            : v.prof.lead}
        </span>
      </div>
    </div>
  );
}

/** "Estilo visual": tres escolhas que mudam varias opcoes juntas (com o modal de previa e Desfazer em lote). */
function PresetRow({ id, label, desc, names, keys, now, tips, dis, onPick }: {
  id: string; label: string; desc: string; names: Record<VisualKey, string>; keys: VisualKey[]; now: string | null; tips: Record<VisualKey, string>; dis: boolean; onPick: (k: VisualKey) => void;
}) {
  return (
    <div className="opt-row" data-opt={id}>
      <div className="opt-l"><span className="opt-name">{label}</span><span className="opt-desc">{desc}</span></div>
      <div className="opt-c">
        <div className="pills opt-pills" role="radiogroup" aria-label={label}>
          {keys.map((k) => (
            <button key={k} type="button" role="radio" aria-checked={now === k} className={now === k ? "on" : ""} disabled={dis} title={tips[k]} onClick={() => { if (now !== k) onPick(k); }}>
              <span className="pl">{names[k]}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

/** Geracao de quadros: Tecnologia (pai) e Multiplicador (filho), gravados juntos pelo backend. */
function FgRows({ st, x, lang, gpu, busy, tech, onPick }: { st: OptionsStatus; x: PageTxt; lang: Lang; gpu: FgGpu; busy: boolean; tech: FgTech | "other"; onPick: (t: FgTech, m: string | null) => void }) {
  const v = x.v;
  const oGen = OPT_BY_ID.get("settings:frame_generation")!;
  const why = blocked(oGen, st, x);
  const up = (st.values["settings:upscaler"]?.current ?? "").trim().toLowerCase();
  const upOff = up === "off";
  const multNow = (chosen(oGen, st.values["settings:frame_generation"]?.current) ?? "2x").toLowerCase();
  const avail = fgTechs(gpu).filter((a) => !a.hidden);
  const items = [
    // sem upscaler so "Desligado" fica clicavel: a geracao que ja estava ligada sempre tem como sair
    ...avail.map((a) => ({ id: a.tech, label: v.up.names[a.tech], meta: a.why ? v.up.why[a.why] : undefined, dis: a.tech !== tech && (!!a.why || (upOff && a.tech !== "off")) })),
    ...(tech === "other" ? [{ id: "other", label: `${v.up.names.other}: ${valLabel((st.values["settings:frame_generator"]?.current ?? "").trim(), x, false)}`, meta: undefined, dis: true }] : []),
  ];
  const curWhy = avail.find((a) => a.tech === tech)?.why ?? null;
  const dis = !!why || busy;
  const mults = tech === "off" || tech === "other" ? { all: [], ok: [] } : fgMults(tech, gpu);
  const locked = mults.all.filter((m) => !mults.ok.includes(m));
  // multiplicador gravado que esta tecnologia nao gera (perfil ou versao antiga): marca o maximo permitido
  // e oferece gravar ele (o clique na pilula marcada tambem grava, porque difere do arquivo)
  const maxOk = mults.ok[mults.ok.length - 1] ?? null;
  const badMult = !!maxOk && !mults.ok.includes(multNow);
  const multShown = badMult ? maxOk : multNow;
  const mod = tech !== "off";
  return (
    <>
      <div className={`opt-row${mod ? " mod" : ""}`} data-opt={FG_ROW}>
        <div className="opt-l">
          {mod && <span className="opt-dot" aria-hidden />}
          <span className="opt-name">{v.up.tech}<span className="opt-tail"><Tooltip text={helpText(oGen, lang, x, st.values["settings:frame_generation"]?.current ?? null, true)} label={v.up.tech} /></span></span>
          <span className="opt-desc">{v.up.techDesc}</span>
        </div>
        <div className="opt-c opt-cc" title={why || undefined}>
          <fieldset className="opt-fs" disabled={dis}>
            <Dropdown items={items} value={tech} label={v.up.tech} onChange={(t) => { if (t !== tech && t !== "other") onPick(t as FgTech, multNow); }} />
          </fieldset>
        </div>
        {(upOff || curWhy) && <div className="opt-sub"><span className="warn"><Info size={12} aria-hidden />{upOff ? v.up.needUp : v.up.why[curWhy!]}</span></div>}
      </div>
      {mults.all.length > 0 && (
        <div className="opt-row child" data-opt="@fgmult">
          <div className="opt-l"><span className="opt-name">{v.up.mult}</span><span className="opt-desc">{v.up.multDesc}</span></div>
          <div className="opt-c">
            <div className="pills opt-pills" role="radiogroup" aria-label={v.up.mult}>
              {mults.all.map((m) => (
                <button key={m} type="button" role="radio" aria-checked={multShown === m} className={multShown === m ? "on" : ""} disabled={dis || upOff || locked.includes(m)}
                  onClick={() => { if (m !== multNow) onPick(tech as FgTech, m); }}><span className="pl">{m}</span></button>
              ))}
            </div>
          </div>
          {badMult ? (
            <div className="opt-sub">
              <span className="warn"><Info size={12} aria-hidden />{tpl(v.up.multFix, { a: multNow, t: v.up.names[tech as FgTech], b: maxOk })}</span>
              <button type="button" className="btn sub sm" disabled={dis} onClick={() => onPick(tech as FgTech, maxOk)}>{tpl(v.up.multFixBtn, { b: maxOk })}</button>
            </div>
          ) : locked.length > 0 && <div className="opt-sub"><span className="warn"><Info size={12} aria-hidden />{tpl(v.up.multNa, { l: locked.join(", "), m: tech === "fsr" ? v.up.fsrMax : v.up.xessMax })}</span></div>}
        </div>
      )}
    </>
  );
}

/** Gerador alternativo (Avancado): MVFG e DittoSR, que a Geracao de quadros da aba nao lista. */
function AltFgRow({ st, x, busy, tech, onPick }: { st: OptionsStatus; x: PageTxt; busy: boolean; tech: FgTech | "other"; onPick: (gen: string) => void }) {
  const v = x.v;
  const oGen = OPT_BY_ID.get("settings:frame_generator");
  const why = oGen ? blocked(oGen, st, x) : "";
  const gen = (st.values["settings:frame_generator"]?.current ?? "").trim().toLowerCase();
  const now = tech === "other" && (gen === "mvfg" || gen === "ditto") ? gen : "none";
  const opts: PillOpt[] = (["none", "mvfg", "ditto"] as const).map((k) => ({ v: k, l: k === "none" ? v.up.altNone : valLabel(k, x, false), dis: !!why || busy, d: k === "none" }));
  return (
    <div className={`opt-row${now !== "none" ? " mod" : ""}`} data-opt={ALT_FG_ROW}>
      <div className="opt-l">
        {now !== "none" && <span className="opt-dot" title={x.b.modified} aria-label={x.b.modified} />}
        <span className="opt-name">{v.up.alt}</span>
        <span className="opt-desc">{v.up.altDesc}</span>
      </div>
      <div className="opt-c" title={why || undefined}>
        <Pills label={v.up.alt} defLabel={x.defMark} disabled={false} value={now} options={opts} onPick={(k) => { if (k !== now) onPick(k); }} />
      </div>
    </div>
  );
}

/** Baixa latencia: uma linha so, com o nome que a placa usa, seguindo a tecnologia de quadros. */
function LatRow(p: RowProps & { tech: FgTech | "other"; cls: string; hasAl2: boolean }) {
  const { st, x, tech, cls, hasAl2 } = p;
  const v = x.v;
  const vendor = st.gpu_vendor || (cls === "rtx" || cls === "nvidia" ? "nvidia" : cls === "amd" ? "amd" : "");
  const still = (name: string, txt: string) => (
    <div className="opt-row" data-opt={LAT_ROW}>
      <div className="opt-l"><span className="opt-name">{name}</span></div>
      <div className="opt-c"><span className="opt-val muted">{txt}</span></div>
    </div>
  );
  if (tech === "xess") return still(v.lat.xess, v.lat.xessTxt);
  const reflex = OPT_BY_ID.get("settings:reflex");
  if ((vendor === "nvidia" || !vendor) && reflex) {
    const dlss = tech === "dlss" || tech === "dlss-int8";
    return <OptRow o={reflex} {...p} id={LAT_ROW} descTxt={v.lat.reflexDesc} na={dlss ? ["off"] : []} naNote={dlss ? v.lat.dlssNeeds : undefined} />;
  }
  const al2 = OPT_BY_ID.get("settings:antilag2");
  if (vendor === "amd" && hasAl2 && al2) return <OptRow o={al2} {...p} id={LAT_ROW} descTxt={v.lat.al2Desc} />;
  return still(v.lat.none, v.lat.noneTxt);
}

/** O indicador "N mudanças na próxima abertura" e o popover com a lista legivel (rotulo, valor, aba). */
function NextOpen({ x, lang, list, running, busy, onJump, onReset }: {
  x: PageTxt; lang: Lang; list: { o: OptDef; val: string }[]; running: boolean; busy: boolean; onJump: (id: string) => void; onReset: (ids: string[]) => void;
}) {
  const v = x.v;
  const [open, setOpen] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => { if (!box.current?.contains(e.target as Node)) setOpen(false); };
    const esc = (e: globalThis.KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    document.addEventListener("mousedown", away);
    document.addEventListener("keydown", esc);
    return () => { document.removeEventListener("mousedown", away); document.removeEventListener("keydown", esc); };
  }, [open]);
  const n = list.length;
  if (!n) return null;
  const text = running ? (n === 1 ? v.next.oneRun : tpl(v.next.manyRun, { n })) : n === 1 ? v.next.one : tpl(v.next.many, { n });
  return (
    <div className="o2-next" ref={box}>
      <button type="button" className={`btn sub sm o2-nbtn${running ? " run" : ""}`} aria-expanded={open} aria-haspopup="dialog" title={v.next.tip} onClick={() => setOpen((o) => !o)}>
        <Clock size={13} aria-hidden />{text}
      </button>
      {open && (
        <div className="o2-pop" role="dialog" aria-label={v.next.title}>
          <div className="o2-pop-h">{v.next.title}</div>
          <ul className="o2-pop-l">
            {list.map(({ o, val }) => {
              const bool = (o.rule?.values ?? []).includes("0");
              const tabT = TABS[TAB_IDX.get(tabOf(o)) ?? 0];
              return (
                <li key={o.id}>
                  <button type="button" onClick={() => { setOpen(false); onJump(o.id); }}>
                    <span className="o2-pop-n">{tx(o.label, lang)}<small>{tx(tabT.label, lang)}</small></span>
                    <span className="o2-pop-v">{fmtNum(valLabel(val, x, bool), lang)}</span>
                    <ChevronRight size={14} aria-hidden />
                  </button>
                </li>
              );
            })}
          </ul>
          <div className="o2-pop-f">
            <button type="button" className="btn sub sm" disabled={busy} onClick={() => { setOpen(false); onReset(list.map((e) => e.o.id)); }}>
              <RotateCcw size={13} aria-hidden />{v.next.reset}
            </button>
          </div>
        </div>
      )}
    </div>
  );
}

type RowProps = {
  st: OptionsStatus; x: PageTxt; lang: Lang; busy: boolean;
  onSet: (o: OptDef, v: string) => void; onClear: (o: OptDef) => void; onAsk: (a: Ask) => void;
  onBatch: (key: string, changes: OptChange[], ok: string) => void;
};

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

/** Opcoes marcadas NVIDIA no catalogo que tambem servem em outras placas: a marca vai so nos valores da NVIDIA. */
const NV_MIXED = new Set(["settings:upscaler", "settings:frame_generator", "settings:frame_generation"]);

/** Uma linha: rotulo e descricao curta a esquerda, controle a direita. Filha de cascata recua com a linha guia.
 *  Escolha que esta placa nao roda: desabilitada no controle e uma nota curta embaixo (`na`, `naNote`).
 *  Vale na proxima abertura: um relogio ao lado do rotulo. Diferente do padrao: um ponto antes do rotulo. */
function OptRow({ o, st, x, lang, busy, onSet, onClear, onAsk, child = false, na, naNote, id, descTxt }: {
  o: OptDef; child?: boolean; na?: string[]; naNote?: string; id?: string; descTxt?: string;
} & RowProps) {
  const val = st.values[o.id];
  const cur = val?.current ?? null;
  // sem escolha do jogador: o que a abertura poe sozinha (placa, RAM, build); o controle mostra isso
  const auto = chosen(o, cur) === null ? val?.auto_value ?? null : null;
  const tunedV = st.tuned?.[o.id];
  const tuned = tunedV != null && tunedV === cur;
  const free = canWrite(o, st);
  const why = free ? blocked(o, st, x) : null;
  const note = st.notes[o.id];
  const showCur = free || READS.has(o.src);
  const mod = !!val?.modified && free && !tuned;
  // so NVIDIA (ou so AMD) numa placa lida de outra marca: a linha inteira indisponivel, com o motivo
  const vendor = st.gpu_vendor ?? "";
  const vendorNa = (o.nvidia && !NV_MIXED.has(o.id) && vendor && vendor !== "nvidia") ? x.b.nvidiaNa : o.amd && vendor && vendor !== "amd" ? x.b.amd : null;
  const naVals = na ?? (vendor && vendor !== "nvidia" && o.id === "settings:frame_generator" ? ["dlss"] : []);
  const clock = (o.restart || o.store === "env" || o.store === "intro") && o.access !== "info" && o.access !== "dev";
  const desc = descTxt ?? tx(o.desc, lang);
  const notes = [note?.[lang], naNote, vendorNa].filter((t): t is string => !!t);
  const help = helpText(o, lang, x, cur, showCur, auto);
  return (
    <div className={`opt-row${mod ? " mod" : ""}${!free ? " ro" : ""}${child ? " child" : ""}`} data-opt={id ?? o.id}>
      <div className="opt-l">
        {mod && <span className="opt-dot" title={x.b.modified} aria-label={x.b.modified} />}
        <span className="opt-name">
          {tx(o.label, lang)}
          <span className="opt-tail">
            <Tooltip text={help} label={tx(o.label, lang)} />
            {clock && <span className="opt-clock" title={x.v.clock} aria-label={x.v.clock}><Clock size={13} aria-hidden /></span>}
          </span>
        </span>
        {desc && <span className="opt-desc" title={desc}>{desc}</span>}
        <RowActs o={o} st={st} x={x} busy={busy} onAsk={onAsk} why={why} />
      </div>
      <div className={`opt-c${o.rule?.values && o.rule.values.length > 4 && !o.rule.num ? " opt-cc" : ""}`} title={why || undefined}>
        {free
          ? <Control o={offered(o, st)} cur={cur} auto={auto} disabled={!!why || busy || !!vendorNa} x={x} lang={lang} onSet={(nv) => onSet(o, nv)} onClear={() => onClear(o)} na={naVals} />
          : <ReadOnly o={o} cur={cur} x={x} st={st} lang={lang} />}
      </div>
      {notes.length > 0 && <div className="opt-sub"><span className="warn"><Info size={12} aria-hidden />{notes[0]}</span></div>}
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
    { v: "other", l: x.fps.other, dis: highDis, d: false },
  ];
  return (
    <div className={`opt-row${mod ? " mod" : ""}`} data-opt={FPS_OPT}>
      <div className="opt-l">
        {mod && <span className="opt-dot" title={x.b.modified} aria-label={x.b.modified} />}
        <span className="opt-name">
          {tx(oO.label, lang)}
          <span className="opt-tail">
            <Tooltip text={help} label={tx(oO.label, lang)} />
          </span>
        </span>
        <span className="opt-desc">{x.fps.desc}</span>
        <RowActs o={oO} st={st} x={x} busy={busy} onAsk={onAsk} why={optWhy} />
        <RowActs o={oE} st={st} x={x} busy={busy} onAsk={onAsk} why={envWhy} />
      </div>
      <div className="opt-c opt-cc" title={(optWhy || envWhy) ?? undefined}>
        <Dropdown label={tx(oO.label, lang)} value={value}
          items={opts.map((o) => ({ id: o.v, label: o.d ? `${o.l} (${x.defMark})` : o.l, dis: o.dis }))}
          onChange={(v) => { if (v !== value || v === "other") pick(v); }} />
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
  const defTxt = defText(o, lang, x);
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
    const lab = (v: string) => mip ? (v === "auto" ? x.words.strong : x.mipSoft) : VAL_T[o.id]?.[v] ? tx(VAL_T[o.id][v], lang) : fmtNum(valLabel(v, x, boolish), lang);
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
    const res = o.id === "env:LARP_NATIVE_OUTPUT" || o.id === "env:LARP_NATIVE_SIZE" || o.id === "settings:resolution";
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
  const d = defText(o, lang, x);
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
