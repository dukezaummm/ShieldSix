/** Textos que vem do kit ou do backend (motivo de bloqueio, verificacoes, erros) prontos para a tela:
 *  frases conhecidas do kit (duke.ps1, em ingles ou em portugues tecnico) viram uma frase de jogador no
 *  idioma da tela; nomes crus de capacidade viram o nome no idioma; scripts .cmd/.bat do kit viram o
 *  caminho no launcher; caminhos completos do PC viram so o nome do arquivo (nunca a pasta do usuario).
 *  O que nao for reconhecido e estiver no outro idioma vira um texto neutro (o original fica na saida do kit). */
export type KitTextDict = {
  lang: string; lacks: string; configure: string; installAll: string; use: string; fallback: string; other: string;
  say: Record<string, string>;
};

const CAP_KEY = /\b[a-z][a-z0-9]*(?:_[a-z0-9]+)+\b/g;
// so troca chave crua (com _) que esta no mapa: texto comum fica como esta
function capsIn(text: string, caps: Record<string, string>): string {
  return text.replace(CAP_KEY, (w) => caps[w] ?? w);
}

// C:\..., C:/... ou \\servidor\...; pastas com espaco ("Program Files\", "John Smith\") contam quando
// seguidas de barra; o ultimo pedaco termina no primeiro espaco ou aspas
const PATH = /(?:[A-Za-z]:[\\/]|\\\\)(?:[^\s'"`<>|\\/:]+(?: +[^\s'"`<>|\\/:]+)*[\\/]+)*[^\s'"`<>|]*/g;

/** Caminho absoluto do Windows -> so o nome final (arquivo ou pasta), pontuacao do fim preservada. */
export function stripPaths(text: string): string {
  return text.replace(PATH, (m) => {
    const tail = /[.,;:)]+$/.exec(m)?.[0] ?? "";
    const body = m.slice(0, m.length - tail.length).replace(/[\\/]+$/, "");
    const last = body.split(/[\\/]/).pop() || body;
    return last + tail;
  });
}

/** Frases inteiras do backend que tem "; " no meio (nao sao listas): conferidas antes de quebrar o texto em partes. */
export const WHOLE: [RegExp, string][] = [
  // preparacao automatica do kit na pasta do ShieldSix (kit.rs, register): vai em dist_status.kit_error e na recusa kit_unregistered
  [/^O kit nao conseguiu se preparar nesta pasta\b/i, "prepFail"],
  // prazo do kit estourado (kit.rs, TIMED_OUT; codigo kit_timeout)
  [/^O kit demorou demais para responder\b/i, "kitTimeout"],
  // linhas info/ok do check com "; " dentro de uma frase so
  [/^MFG Unlocker: no external DLL\b/i, "mfgBuiltin"],
  [/^MFG Unlocker: not installed\b/i, "mfgNone"],
  [/^NVIDIA Streamline in .* is not whole\b/i, "slPartial"],
  [/^OptiScaler \S+ of the kit active\b/i, "optiOn"],
];

/** Trechos do kit que so fazem sentido no terminal: saem antes da traducao. */
const NOISE: RegExp[] = [
  /\s*Choose another \(duke\.ps1 profile lists the ones it can run\)\.?/i,
  // parenteses do kit com "; " dentro (de onde baixar, "perfil 'x' nao aplicado; nada foi mudado"): nao e lista de motivos
  /\s*\([^()]*;[^()]*\)/g,
  // "...; or NATIVA-REMOVER.bat": script do kit, nao existe no launcher
  /;\s*or [A-Z][A-Z-]*\.bat\b/g,
];

/** Frases do kit (duke.ps1) que a tela traduz: [padrao, chave de kitText.say, grupos traduzidos de novo]. */
export const RULES: [RegExp, string, number[]?][] = [
  // preparar shaders sozinho (autoprep.rs start) e Comparar A/B (abtest.rs): frases do backend em PT
  [/^Os shaders desta versão já estão preparados\b/i, "prepAlready"],
  [/^Os shaders já estão sendo preparados\b/i, "prepRunningNow"],
  [/^Feche o jogo e espere as outras tarefas terminarem para preparar os shaders\b/i, "prepWaitTasks"],
  [/^Não consegui ler o executável do jogo\b/i, "prepNoExe"],
  [/^Escolha duas sessões diferentes para comparar\b/i, "abPickTwo"],
  [/^Essa sessão não foi encontrada\b/i, "abNoSession"],
  [/^Jogue uma partida antes: ela vira a sessão A\b/i, "abPlayFirst"],
  [/^Não deu para encerrar o teste agora\b/i, "abClearFail"],
  // preparacao automatica do kit (kit.rs, register)
  [/^Arquivos do ShieldSix incompletos\b/i, "filesIncomplete"],
  [/^Feche o jogo: o kit se prepara com o jogo fechado\b/i, "prepGameOpen"],
  [/^Outra acao do kit estava rodando: o kit se prepara na proxima acao\b/i, "prepBusy"],
  // motivos de perfil indisponivel na distribuicao do ShieldSix ($PartNeedsDist do kit): pacote de Arquivos de terceiros
  [/^Falta baixar o pacote Intel XeSS para o XeSS-SR\b/i, "xessSrFiles"],
  [/^Falta baixar o pacote Intel XeSS para o XeSS-FG\b/i, "xessFgFiles"],
  [/^Falta baixar o pacote Intel XeSS\b/i, "xessSr"],
  [/^Falta o pacote Intel XeSS para o MFG Unlocker\b/i, "xessRuntimeDist"],
  [/^Intel XeSS ainda nao baixado\b/i, "xessNotYet"],
  [/^Falta o (?:pacote )?DLSS da NVIDIA\b/i, "dlssMissing"],
  [/^Falta o (?:pacote )?FSR da AMD\b/i, "fsrMissing"],
  // motivos de perfil indisponivel fora da distribuicao ($PartNeeds e $GpuNeeds do kit, em portugues tecnico)
  [/^Falta o MFG Unlocker\b/i, "mfgMissing"],
  [/^Faltam os arquivos do NVIDIA Streamline\b/i, "slMissing"],
  [/^Falta o pacote OptiScaler\b/i, "optiMissing"],
  [/\bHAGS\b.*\bdesligado\b|^O agendamento de GPU acelerado por hardware/i, "hags"],
  [/^Falta o XeSS-SR da Intel\b/i, "xessSr"],
  [/^Falta o XeSS-FG nativo da Intel\b/i, "xessFg"],
  [/^Este MFG Unlocker nao tem o XeSS-FG\b/i, "xemfg"],
  [/^Faltam a libxess_fg\.dll e a libxell\.dll\b/i, "xessRuntime"],
  [/^Substitu[ií]do pelo perfil 7/i, "superseded"],
  [/^Precisa de uma placa NVIDIA RTX 40\b/i, "gpuRtx40"],
  [/^Precisa de placa NVIDIA RTX\b/i, "gpuRtx"],
  [/^Precisa de placa NVIDIA\b/i, "gpuNvidia"],
  [/^Precisa de placa AMD\b/i, "gpuAmd"],
  [/^Precisa de placa Intel Arc\b/i, "gpuArc"],
  [/^Precisa de placa com DP4a\b/i, "gpuDp4a"],
  // kit ainda nao preparado na pasta (Backups\state.json)
  [/^(?:the kit is )?not installed\b/i, "notInstalled"],
  [/^the kit is not installed here\b/i, "notInstalled"],
  // verificacao (check / status)
  [/^staged file named by XeSS\\MANIFEST\.json is not in the kit\b/i, "xessNotYet"],
  [/^this larp\.exe can do XeSS-SR, but\b/i, "xessSrFiles"],
  [/^this larp\.exe can do XeSS frame generation itself, but\b/i, "xessFgFiles"],
  [/settings\.ini yet\b/i, "firstRun"],
  [/^(?:FALTA UM PASSO: )?Abra o jogo uma vez pelo Jogar e feche\b/i, "firstRun"],
  [/^no game folder with game_scarlett_master\.exe\b/i, "noGame"],
  [/^Larp folder not found\b|^-LarpDir: no bin\\larp\.exe\b/i, "noFolder"],
  [/^the menu turns MFG Unlocker on, but no MFG Unlocker DLL\b/i, "mfgMenuOn"],
  [/^Streamline frame generation needs these\b/i, "slFg"],
  [/^the first backup is missing or damaged\b/i, "backupGone"],
  [/^copied by the kit and gone\b/i, "copiedGone"],
  [/^copied by the kit and changed since\b/i, "copiedChanged"],
  [/without a valid Intel signature|^no valid Intel signature\b|^staged file is not the one XeSS|^staged DLL that XeSS|is not the file XeSS\\MANIFEST\.json names/i, "intelBad"],
  [/^XeSS\\MANIFEST\.json is not there\b/i, "intelRecord"],
  [/^Intel's licence file is missing or changed\b/i, "intelLicence"],
  [/^only .+ is in .+: MFG Unlocker needs both\b/i, "xessRuntime"],
  [/ is no longer what the kit wrote in /i, "lineChanged"],
  [/^profile in use '.*' is no longer in Profiles/i, "profGone"],
  [/^profile in use '.*' cannot run on this PC\b/i, "profCant"],
  [/^profile in use '.*' needs what this install lacks\b/i, "profLacks"],
  [/^profile in use: .*, but (\d+) of its lines are not in place\b/i, "profLines"],
  [/^profile in use: .*, its files could not be read\b/i, "profUnread"],
  [/^profile in use: .*, its unlocker section cannot be used\b/i, "unlockerOff"],
  [/^profile in use: .*, every line of it in place\b/i, "profOk"],
  // aviso do proprio perfil (em portugues no kit): so o aviso, traduzido de novo
  [/^profile in use: [^,]+?: (.+)$/i, "profWarn", [1]],
  [/^no profile applied\b/i, "noProfApplied"],
  [/^MFG Unlocker choices of the profile in place\b/i, "unlockerOk"],
  [/^MFG Unlocker has not written .* yet\b/i, "unlockerFirst"],
  [/is not valid JSON, so the profile's choices\b/i, "unlockerBad"],
  [/^MFG Unlocker choice of the profile NOT in place\b/i, "unlockerChanged"],
  [/^settings\.ini says frame_generator = xess\b/i, "fgNoXess"],
  [/^settings\.ini says upscaler = xess\b/i, "srNoXess"],
  [/^frame_generator = xess, but the menu has MFG Unlocker or the Streamline backend on\b/i, "fgClash"],
  [/^NVIDIA shader heap is (\d+) MiB\b/i, "heapLow"],
  [/^LARP's README asks for\b/i, "skip"],
  [/^this card has (\d+) MB of its own memory, under the 8 GB\b/i, "lowVram"],
  [/MiB of card memory already in use by other programs\b/i, "vramBusy"],
  [/^only (\d+) GB free on\b/i, "lowDisk"],
  [/^OptiScaler: could not be checked\b/i, "optiUnread"],
  [/^mods: could not be checked\b/i, "modsUnread"],
  [/^the mods '(.+?)' and '(.+?)' are installed together\b/i, "modsClash"],
  // OptiScaler (check do kit)
  [/^OptiScaler installed by hand\b/i, "optiHand"],
  [/^OptiScaler file not of the kit\b/i, "optiStray"],
  [/^bin\\dxgi\.dll is another program's\b/i, "dxgiOther"],
  [/^OptiScaler of the kit is still active\b/i, "optiStill"],
  [/^profile \S+ is in use but the kit's OptiScaler is not active\b/i, "optiGone"],
  [/^the user's own OptiScaler is kept in the kit's backup\b/i, "optiKept"],
  [/^bin\\optiscaler holds files of other hashes\b/i, "optiForeign"],
  // linhas ok/info do check (aparecem em "mostrar todas" da tela Kit)
  [/^the game is in\b/i, "gameIn"],
  [/^settings: /i, "settingsOk"],
  [/^the first backup is whole\b/i, "backupOk"],
  [/: as copied, signed by Intel$|^staged Intel DLLs are the ones\b|^(?:native )?XeSS-(?:SR|FG) .* signed by Intel$/i, "intelOk"],
  [/^XeSS-FG: not set up\b/i, "xessFgOff"],
  [/^Streamline files in .* signed by NVIDIA$|^NVIDIA Streamline in .*: every file there\b/i, "slOk"],
  [/^menu: MFG Unlocker\b/i, "menuInfo"],
  [/^the menu turns MFG Unlocker on with no external DLL\b/i, "mfgBuiltinOn"],
  [/^MFG Unlocker \S+ is there\b|^MFG Unlocker: .*\(third party\b/i, "mfgThere"],
  [/^third-party, signature: /i, "skip"],
  [/^NVIDIA shader heap: (\d+) MiB\b/i, "heapOk"],
  [/^graphics card: no NVIDIA, AMD or Intel card recognised\b/i, "gpuNone"],
  [/^graphics card: (.+?), (\d+) MB of its own\b/i, "gpuInfo"],
  // "NVIDIA driver X; hardware-accelerated GPU scheduling (HAGS): on" chega aqui em duas partes
  [/^NVIDIA driver (\S+)$/i, "driverInfo"],
  [/^hardware-accelerated GPU scheduling \(HAGS\): on$/i, "hagsOn"],
  [/^hardware-accelerated GPU scheduling \(HAGS\): off$/i, "hagsOffInfo"],
  [/^hardware-accelerated GPU scheduling \(HAGS\): /i, "skip"],
  [/^(.+), driver \S+, (\d+) of (\d+) MiB in use now$/i, "vramOk"],
  [/^(\d+) GB free on (\w+:)$/i, "diskOk"],
  [/^the game is running now\b/i, "gameRunning"],
  [/needs instructions this processor lacks\b/i, "cpu"],
  [/^the kit's record says native build\b/i, "recordOff"],
  [/^the kept official larp\.exe is missing or damaged\b|^the kept original exe is missing or damaged\b/i, "keptGone"],
  [/^larp\.exe is not the build BUILD\.txt declares\b/i, "buildMixed"],
  [/^the swap to .* was cut short\b/i, "swapHalf"],
  [/ files of version .* are no longer what the kit wrote\b|^the files the swap replaced are missing\b/i, "swapChanged"],
  // recusas e erros de acoes (throw do duke.ps1)
  [/^larp\.exe is running: close the game first\b/i, "gameOpen"],
  [/^option: Series X is not offered on integrated graphics\b/i, "seriesXIgpu"],
  [/^native build .*(?:not installed|not finished|NOT removed)\b|^native build [^:]+: /i, "nativeFail"],
  [/^no native build in the kit\b|^native build .*: its larp\.exe is not in the kit\b/i, "nativeFail"],
  [/^no profile '/i, "noProfile"],
  [/^setup STOPPED at step [^:]*: (.*)$/i, "setupStopped", [1]],
  [/^Aplicado, mas a verifica[cç][aã]o final acusou: (.*)$/i, "checkAfter", [1]],
];

const EN_WORDS = /\b(?:the|is|are|not|no|run|this|was|has|have|with|without|cannot|could|missing|lacks|first|there|only|its|of|nothing|changed|yet|needs|found)\b/gi;
const PT_WORDS = /\b(?:n[aã]o|falta|faltam|precisa|rode|pasta|placa|arquivos?|est[aá]|sem|para|foi|nada|uma|ainda|aplicado|perfil|jogo|verifica[cç][aã]o|seu|sua|voc[eê])\b|[ãõçâêôá]/gi;
/** O texto esta no outro idioma (e nao foi reconhecido): vira o texto neutro. */
function foreign(s: string, lang: string): boolean {
  const en = (s.match(EN_WORDS) ?? []).length;
  const pt = (s.match(PT_WORDS) ?? []).length;
  return lang === "pt" ? en >= 2 && en > pt : pt >= 2 && pt > en;
}

/** Motivo/verificacao do kit em texto de gente. caps = t.tech.caps; fallback = texto neutro do que nao for reconhecido. */
export function humanizeKit(text: string, caps: Record<string, string>, d: KitTextDict, fallback: string = d.other): string {
  const s = NOISE.reduce((x, re) => x.replace(re, ""), stripPaths(text)).trim();
  if (!s) return s;
  for (const [re, key] of WHOLE) if (re.test(s) && d.say[key]) return d.say[key];
  // varias partes: "a | b" (verificacao final do backend) ou "a; b" (motivo de bloqueio do kit):
  // cada uma e traduzida sozinha; as que ficariam no outro idioma saem
  const parts = s.split(/\s+\|\s+/).flatMap((x) => x.split(/\s*;\s+/)).filter(Boolean);
  const said = [...new Set(parts.map((x) => {
    const k = one(x, caps, d);
    if (k !== null) return k;
    const r = legacy(x, caps, d);
    return foreign(r, d.lang) ? "" : r;
  }).filter(Boolean))];
  return said.length ? said.join(" ") : fallback;
}

/** Uma frase conhecida do kit no idioma da tela, ou null. */
function one(s: string, caps: Record<string, string>, d: KitTextDict): string | null {
  for (const [re, key, rec] of RULES) {
    const m = re.exec(s);
    if (m && key === "skip") return "";
    const out = m && d.say[key];
    if (!m || !out) continue;
    return out.replace(/\{(\d)\}/g, (_, n: string) => {
      const g = m[Number(n)] ?? "";
      return rec?.includes(Number(n)) ? humanizeKit(g, caps, d) : g;
    });
  }
  return null;
}

/** As trocas antigas: "this install lacks", scripts do kit e chaves cruas. */
function legacy(text: string, caps: Record<string, string>, d: KitTextDict): string {
  let s = text;
  // o kit escreve em ingles: "this install lacks: a, b" -> "Falta: A, B"
  // (a lista leva o nome de cada capacidade, com ou sem "_": mvfg, dlss, xess_sr)
  s = s.replace(/\bthis install (?:also )?lacks:\s*([a-z0-9_]+(?:,\s*[a-z0-9_]+)*)/gi,
    (_, list: string) => `${d.lacks} ${list.split(/,\s*/).map((k) => caps[k] ?? k).join(", ")}`);
  s = s.replace(/\b(?:run|rode|execute|rodar|executar)\s+configure\.cmd(?:\s+(?:first|antes))?/gi, `${d.use} ${d.configure}`);
  s = s.replace(/\bconfigure\.cmd\b/gi, d.configure);
  s = s.replace(/\b(?:run|rode|execute|rodar|executar)\s+(?:setup\s+\()?INSTALAR-TUDO\.bat\)?/gi, d.installAll);
  s = s.replace(/\bINSTALAR-TUDO\.bat\b/gi, d.installAll);
  return capsIn(s, caps);
}

// linhas que o PowerShell poe depois da mensagem de um erro (posicao, trecho do script, categoria)
const PS_NOISE = /^(?:At (?:line:\d+|.+:\d+ char:\d+)|\+|CategoryInfo|FullyQualifiedErrorId|~+$|-+$)/;

/** A linha que diz por que uma acao do kit falhou (a saida inteira fica no Log), ou null. */
export function kitFailLine(output: string): string | null {
  const lines = output.split(/\r?\n/).map((l) => l.replace(/\x1b\[[0-9;]*m/g, "").trim()).filter(Boolean);
  if (!lines.length) return null;
  const clean = (l: string) => l.replace(/^.*?\.ps1\s*:\s*/, "").replace(/^(?:fail|error|erro)\s*:\s*/i, "").trim();
  // erro do PowerShell: a mensagem vem logo antes de "At ...:N char:M"
  const at = lines.findIndex((l) => /^At (?:line:\d+|.+:\d+ char:\d+)/.test(l));
  if (at > 0) return clean(lines[at - 1]);
  // linha que o kit marca como falha ou recusa
  const marked = [...lines].reverse().find((l) => /^(?:fail|error|erro)\b\s*:/i.test(l) || /\bSTOPPED\b|\bnot installed\b|Nothing was changed|nada foi (?:mudado|alterado)|FALTA UM PASSO/i.test(l));
  if (marked) return clean(marked);
  const last = [...lines].reverse().find((l) => !PS_NOISE.test(l));
  return last ? clean(last) : null;
}
