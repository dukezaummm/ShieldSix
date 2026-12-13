// Exportar Markdown (dados brutos da sessao, para IA analisar). O app real gera o arquivo no backend
// (src-tauri/src/export.rs, comando export_md); este modulo escreve o MESMO layout para o mock do navegador.
import type { Sample, Session } from "../api/types";
import { median, tailFrameMs } from "./stats";

export const MD_FORMAT_VERSION = 1;
const WORLD_DRAWS = 500;
const STUTTER_MS = 100;
const PARSER_VERSION = 2;

export type MdPc = { gpu: string; vram_gb: number | null; cpu: string; threads: number; ram_gb: number };
export type MdContext = {
  partial: boolean;
  generatedAt: string;
  tzOffset: string;
  launcherVersion: string;
  pc: MdPc | null;
  header: string[];
  unlockerJson: string | null;
};

/** Numero guardado, como esta (ponto decimal). */
const n = (x: number) => (Number.isFinite(x) ? String(x) : "null");
/** Numero calculado para o arquivo: ate 6 casas. */
const d = (x: number) => n(Math.round(x * 1e6) / 1e6);
const on = (x: number | null | undefined) => (x === null || x === undefined ? "" : n(x));
const ou = (x: number | boolean | string | null | undefined) => (x === null || x === undefined ? "" : String(x));
const ys = (s: string) => JSON.stringify(s);
const yo = (s: string | null | undefined) => (s === null || s === undefined ? "null" : ys(s));
const cell = (s: string) => s.replace(/\|/g, "\\|").replace(/[\r\n]/g, " ");

/** Fuso local no formato "-03:00". */
export function tzOffset(date = new Date()): string {
  const m = -date.getTimezoneOffset();
  const p = (v: number) => String(Math.floor(Math.abs(v))).padStart(2, "0");
  return `${m >= 0 ? "+" : "-"}${p(m / 60)}:${p(m % 60)}`;
}

/** Hora local ISO com fuso, sem milissegundos. */
export function localIso(date = new Date()): string {
  const p = (v: number) => String(v).padStart(2, "0");
  return `${date.getFullYear()}-${p(date.getMonth() + 1)}-${p(date.getDate())}T${p(date.getHours())}:${p(date.getMinutes())}:${p(date.getSeconds())}${tzOffset(date)}`;
}

function windowSecs(s: Sample): number {
  return s.present_frames !== null && s.present_frames > 0 && s.fps > 0 ? s.present_frames / s.fps : 5;
}

function quantile(sorted: number[], p: number): number | null {
  if (!sorted.length) return null;
  const h = (sorted.length - 1) * p;
  const i = Math.floor(h);
  const lo = sorted[i];
  return i + 1 >= sorted.length ? lo : lo + (sorted[i + 1] - lo) * (h - i);
}

function headerKv(line: string): [string, string] {
  const i = line.indexOf("  ");
  return i >= 0 ? [line.slice(0, i).trim(), line.slice(i).trim()] : ["", line.trim()];
}

function headerValue(header: string[], key: string): string | null {
  for (const l of header) {
    const [k, v] = headerKv(l);
    if (k === key) return v;
  }
  return null;
}

function settingsOf(header: string[]): [string, string, string][] {
  const line = header.find((l) => l.includes("options set:"));
  if (!line) return [];
  const rest = line.slice(line.indexOf("options set:") + "options set:".length);
  const cut = rest.indexOf("; fixed by the environment:");
  const own = cut >= 0 ? rest.slice(0, cut) : rest;
  const env = cut >= 0 ? rest.slice(cut + "; fixed by the environment:".length) : null;
  const out: [string, string, string][] = [];
  const add = (part: string, src: string) => {
    for (const kv of part.split(", ")) {
      const i = kv.indexOf("=");
      if (i >= 0) out.push([kv.slice(0, i).trim(), kv.slice(i + 1).trim(), src]);
    }
  };
  add(own, "settings.ini");
  if (env !== null) add(env, "ambiente");
  return out;
}

const BUCKETS: [string, number, number | null][] = [["0-3k", 0, 3000], ["3-5k", 3000, 5000], ["5-7k", 5000, 7000], ["7k+", 7000, null]];

function clockAt(samples: Sample[], t: number): string {
  const f = samples[0];
  const m = f && /^(\d{2}):(\d{2}):(\d{2})$/.exec(f.clock);
  if (!m) return "";
  const secs = ((+m[1] * 3600 + +m[2] * 60 + +m[3]) * 1000 + Math.round((t - f.t) * 1000)) / 1000;
  const day = ((Math.floor(secs) % 86400) + 86400) % 86400;
  const p = (v: number) => String(v).padStart(2, "0");
  return `${p(Math.floor(day / 3600))}:${p(Math.floor((day % 3600) / 60))}:${p(day % 60)}`;
}

/** O arquivo .md inteiro da sessao. Mesmo layout de export.rs (render). */
export function sessionMarkdown(s: Session, ctx: MdContext): string {
  const m = s.summary;
  const samples = s.samples;
  const o: string[] = [];
  const w = (line = "") => o.push(line);
  const exe = headerValue(ctx.header, "exe");
  const exeSha = exe && exe.includes("SHA-256 ") ? exe.slice(exe.indexOf("SHA-256 ") + 8).split(/[ ,]/)[0] || null : null;
  const exeBytes = exe && exe.includes(" bytes") ? Number(exe.slice(0, exe.indexOf(" bytes")).split(" ").pop()) : NaN;
  const larpLine = headerValue(ctx.header, "larp");
  const commit = larpLine && larpLine.includes("commit ") ? larpLine.slice(larpLine.indexOf("commit ") + 7).trim() : null;
  const tail = tailFrameMs(samples);
  const p99 = tail[0] > 0 ? tail[0] : null;
  const p999 = tail[1] > 0 ? tail[1] : null;
  const vramTotal = ctx.pc?.vram_gb != null ? ctx.pc.vram_gb * 1024 : null;
  const gen = m.out_fps_avg !== null && m.fps_avg > 0 ? m.out_fps_avg / m.fps_avg : null;
  const perMin = m.duration_s > 0 ? m.stutters / (m.duration_s / 60) : null;
  const settings = settingsOf(ctx.header);

  // ---------- front matter
  w("---");
  w('format: "shieldsix-session-md"');
  w(`format_version: ${MD_FORMAT_VERSION}`);
  w('language: "pt-BR"');
  w('decimal_separator: "."');
  w('empty_cell_means: "sem dado no log"');
  w(`partial: ${ctx.partial}`);
  w(`session_id: ${ys(m.id)}`);
  w(`label: ${ys(m.label)}`);
  w(`started_at: ${ys(m.started_at)}`);
  w(`timezone_offset: ${ys(ctx.tzOffset)}`);
  w(`duration_s: ${n(m.duration_s)}`);
  w(`played_s: ${m.played_s != null && m.played_s > 0 ? n(m.played_s) : "null"}`);
  w(`samples: ${samples.length}`);
  w(`stutters: ${m.stutters}`);
  w(`build: ${yo(m.build)}`);
  w(`build_commit: ${yo(commit)}`);
  w(`exe_sha256: ${yo(exeSha)}`);
  w(`exe_bytes: ${Number.isFinite(exeBytes) ? exeBytes : "null"}`);
  w(`upscaler: ${yo(m.tech.upscaler)}`);
  w(`frame_generator: ${yo(m.tech.frame_generator)}`);
  w(`recording_threads: ${m.tech.recording_threads ?? "null"}`);
  w(`dstorage: ${yo(m.dstorage)}`);
  if (!settings.length) w("settings: null");
  else {
    w("settings:");
    for (const [k, v] of settings) w(`  ${ys(k)}: ${ys(v)}`);
  }
  w(`log_os: ${yo(headerValue(ctx.header, "os"))}`);
  w(`log_cpu: ${yo(headerValue(ctx.header, "cpu"))}`);
  w(`log_memory: ${yo(headerValue(ctx.header, "memory"))}`);
  w(`log_console: ${yo(headerValue(ctx.header, "console"))}`);
  if (ctx.pc) {
    w(`pc_gpu: ${ys(ctx.pc.gpu)}`);
    w(`pc_vram_gb: ${ctx.pc.vram_gb === null ? "null" : n(ctx.pc.vram_gb)}`);
    w(`pc_cpu: ${ys(ctx.pc.cpu)}`);
    w(`pc_cpu_threads: ${ctx.pc.threads}`);
    w(`pc_ram_gb: ${n(ctx.pc.ram_gb)}`);
  } else w("pc_gpu: null");
  w(`parser_version: ${PARSER_VERSION}`);
  w(`world_draws_min: ${WORLD_DRAWS}`);
  w(`stutter_ms: ${STUTTER_MS}`);
  w(`generated_at: ${ys(ctx.generatedAt)}`);
  w('generator: "ShieldSix"');
  w(`launcher_version: ${ys(ctx.launcherVersion)}`);
  w("---");
  w();

  // ---------- titulo
  w(`# Sessão: ${m.label}`);
  w();
  if (ctx.partial) {
    w("> Sessão em andamento (parcial): números até o momento da exportação.");
    w();
  }
  w("Relatório bruto do ShieldSix para análise. Números com ponto decimal, exatamente como guardados no resumo da sessão; "
    + "os calculados só para este arquivo têm até 6 casas. Célula vazia = o log não trouxe esse dado. "
    + "Seções: 1 Resumo, 2 Notas do parser, 3 Configuração, 4 FPS por objetos, 5 Distribuição do FPS, "
    + "6 Engasgos por minuto, 7 Lista de engasgos, 8 Linha do tempo completa, 9 Status do MFG Unlocker, "
    + "10 Cabeçalho do log, 11 Resumo bruto (JSON), 12 Notas para análise.");
  w();

  // ---------- 1. resumo
  w("## 1. Resumo");
  w();
  w("| métrica | valor | unidade | nota |");
  w("|---|---|---|---|");
  const row = (k: string, v: string, u: string, note: string) => w(`| ${k} | ${cell(v)} | ${u} | ${cell(note)} |`);
  row("duration_s", n(m.duration_s), "s", "soma das janelas no mundo (quadros / fps de cada janela, ou 5 s)");
  row("played_s", m.played_s != null && m.played_s > 0 ? n(m.played_s) : "", "s", "tempo jogado: da abertura ao fechamento do jogo");
  row("samples", String(samples.length), "janelas", "janelas de cerca de 5 s com draws >= 500");
  row("fps_avg", n(m.fps_avg), "fps", "total de quadros / tempo");
  row("fps_median", n(m.fps_median), "fps", "mediana do fps das janelas");
  row("frame_time_avg_ms", m.fps_avg > 0 ? d(1000 / m.fps_avg) : "", "ms", "1000 / fps_avg (calculado aqui)");
  row("low1_fps", n(m.low1_fps), "fps", "aproximado: 1000 / frame_time_1pct_ms (ver Notas para análise)");
  row("low01_fps", n(m.low01_fps), "fps", "aproximado: 1000 / frame_time_01pct_ms");
  row("frame_time_1pct_ms", on(p99), "ms", "quadro no 1% mais lento (limite inferior), perf::tail_frame_ms");
  row("frame_time_01pct_ms", on(p999), "ms", "quadro no 0,1% mais lento (limite inferior)");
  row("out_fps_avg", on(m.out_fps_avg), "fps", "FPS na tela com geração de quadros, média ponderada pelo tempo");
  row("frame_gen_factor", gen === null ? "" : d(gen), "x", "out_fps_avg / fps_avg (calculado aqui)");
  row("stutters", String(m.stutters), "engasgos", "quadros acima de 100 ms (ver Notas)");
  row("stutters_per_min", perMin === null ? "" : d(perMin), "engasgos/min", "stutters / (duration_s / 60)");
  row("longest_ms", n(m.longest_ms), "ms", "maior quadro de todas as janelas");
  row("prep_ms_median", n(m.prep_ms_median), "ms", "mediana do tempo preparando o quadro (CPU)");
  row("draws_median", n(m.draws_median), "draws/quadro", "mediana dos objetos desenhados por quadro");
  row("sleep_ms_median", on(m.sleep_ms_median), "ms", "mediana da espera antes do tick (Reflex ou XeLL)");
  row("vram_max_mb", ou(m.vram_max_mb), "MB", "pico de VRAM da própria placa");
  row("vram_total_mb", vramTotal === null ? "" : d(vramTotal), "MB", "VRAM da placa deste PC (pc_vram_gb * 1024)");
  row("vram_peak_pct", m.vram_max_mb !== null && vramTotal ? d((m.vram_max_mb / vramTotal) * 100) : "", "%", "vram_max_mb / vram_total_mb");
  row("xess_sr_executed", ou(m.xess_sr?.executed), "execuções", "XeSS-SR (upscaler)");
  row("xess_sr_failed", ou(m.xess_sr?.failed), "falhas", "XeSS-SR");
  row("xefg_ok", ou(m.xefg?.ok), "bool", "XeSS frame generation nativo gerou quadros");
  row("xefg_reason", ou(m.xefg?.reason), "texto", "motivo quando não gerou");
  row("xefg_per_present", on(m.xefg?.per_present), "quadros/present", "média de quadros na tela por present");
  row("xefg_failed", ou(m.xefg?.failed), "falhas", "XeSS-FG");
  row("xell_active", ou(m.xell?.active), "bool", "XeLL (baixa latência da Intel) dormiu alguma vez");
  row("xell_sleep_avg_ms", on(m.xell?.sleep_avg_ms), "ms", "média das esperas do XeLL");
  row("xell_reports_ok", ou(m.xell?.reports_ok), "bool", "XeLL recebeu relatórios de quadros");
  row("dstorage", ou(m.dstorage), "texto", "read = cache de texturas lido; emptied = apagado nesta sessão");
  row("recording_threads", ou(m.tech.recording_threads), "threads", "threads de gravação de comandos");
  row("upscaler", ou(m.tech.upscaler), "texto", "");
  row("frame_generator", ou(m.tech.frame_generator), "texto", "");
  w();

  // ---------- 2. notas do parser
  w("## 2. Notas do parser");
  w();
  if (!m.notes.length) w("Nenhuma.");
  else for (const x of m.notes) w(`- ${cell(x)}`);
  w();

  // ---------- 3. configuracao
  w("## 3. Configuração do jogo (linha settings do log)");
  w();
  if (!settings.length) w("O log não trouxe a linha de configuração.");
  else {
    w("| opção | valor | origem |");
    w("|---|---|---|");
    for (const [k, v, src] of settings) w(`| ${cell(k)} | ${cell(v)} | ${src} |`);
  }
  w();

  // ---------- 4. fps por objetos
  w("## 4. FPS por objetos desenhados");
  w();
  w("| faixa | draws_min | draws_max_exclusivo | janelas | tempo_s | fps_media | fps_mediana | fps_min | fps_max |");
  w("|---|---|---|---|---|---|---|---|---|");
  for (const [label, lo, hi] of BUCKETS) {
    const xs = samples.filter((s) => s.draws >= lo && (hi === null || s.draws < hi));
    const fps = xs.map((s) => s.fps);
    const secs = xs.reduce((a, s) => a + windowSecs(s), 0);
    const avg = fps.length ? fps.reduce((a, b) => a + b, 0) / fps.length : null;
    w(`| ${label} | ${lo} | ${ou(hi)} | ${xs.length} | ${d(secs)} | ${avg === null ? "" : d(avg)} | ${fps.length ? d(median(fps)) : ""} | ${fps.length ? n(Math.min(...fps)) : ""} | ${fps.length ? n(Math.max(...fps)) : ""} |`);
  }
  w();

  // ---------- 5. distribuicao
  w("## 5. Distribuição do FPS");
  w();
  const sorted = samples.map((s) => s.fps).sort((a, b) => a - b);
  if (!sorted.length) w("Sem amostras.");
  else {
    const mean = sorted.reduce((a, b) => a + b, 0) / sorted.length;
    const sd = Math.sqrt(sorted.reduce((a, v) => a + (v - mean) ** 2, 0) / sorted.length);
    w("Percentis do fps das janelas (interpolação linear entre postos, R-7; uma janela = um valor):");
    w();
    w("| estatística | fps |");
    w("|---|---|");
    w(`| min | ${n(sorted[0])} |`);
    for (const [name, p] of [["p1", 0.01], ["p5", 0.05], ["p10", 0.1], ["p25", 0.25], ["p50", 0.5], ["p75", 0.75], ["p90", 0.9], ["p95", 0.95], ["p99", 0.99]] as const) {
      const q = quantile(sorted, p);
      w(`| ${name} | ${q === null ? "" : d(q)} |`);
    }
    w(`| max | ${n(sorted[sorted.length - 1])} |`);
    w(`| media_simples | ${d(mean)} |`);
    w(`| desvio_padrao | ${d(sd)} |`);
    w();
    w("Histograma em faixas de 1 fps (de incluso, até exclusivo):");
    w();
    w("| fps_de | fps_ate | janelas | pct |");
    w("|---|---|---|---|");
    const lo = Math.floor(sorted[0]);
    const hi = Math.ceil(sorted[sorted.length - 1]) + 1;
    for (let b = lo; b < hi; b++) {
      const c = sorted.filter((v) => Math.floor(v) === b).length;
      w(`| ${b} | ${b + 1} | ${c} | ${d((c / sorted.length) * 100)} |`);
    }
  }
  w();

  // ---------- 6. engasgos por minuto
  w("## 6. Engasgos por minuto");
  w();
  w("| minuto | de_s | ate_s | engasgos |");
  w("|---|---|---|---|");
  const mins = Math.max(1, Math.ceil(m.duration_s / 60));
  const perMinute = new Array<number>(mins).fill(0);
  for (const t of s.stutter_times) perMinute[Math.min(mins - 1, Math.max(0, Math.floor(t / 60)))] += 1;
  perMinute.forEach((c, i) => w(`| ${i + 1} | ${i * 60} | ${(i + 1) * 60} | ${c} |`));
  w();

  // ---------- 7. lista de engasgos
  w("## 7. Lista de engasgos");
  w();
  if (!s.stutter_times.length) w("Nenhum engasgo.");
  else {
    w("| n | t_s | relogio_local_aprox | janela_i | janela_present_longest_ms | janela_fps |");
    w("|---|---|---|---|---|---|");
    s.stutter_times.forEach((t, k) => {
      const i = samples.findIndex((x) => x.t >= t - 1e-9);
      const ws = i >= 0 ? samples[i] : null;
      w(`| ${k + 1} | ${n(t)} | ${clockAt(samples, t)} | ${i >= 0 ? i : ""} | ${on(ws?.present_longest_ms)} | ${ws ? n(ws.fps) : ""} |`);
    });
  }
  w();

  // ---------- 8. linha do tempo
  w(`## 8. Linha do tempo completa (${samples.length} amostras)`);
  w();
  w("| i | t_s | clock_local | fps | ms_frame_ms | prep_ms | draws | busy_pct | present_frames | present_median_ms | present_p99_ms | present_longest_ms | sleep_ms | vram_mb | out_fps | window_s | stutter |");
  w("|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
  samples.forEach((x, i) => {
    const st = x.present_longest_ms !== null && x.present_longest_ms > STUTTER_MS ? 1 : 0;
    w(`| ${i} | ${n(x.t)} | ${cell(x.clock)} | ${n(x.fps)} | ${n(x.ms_frame)} | ${n(x.prep_ms)} | ${x.draws} | ${n(x.busy_pct)} | ${ou(x.present_frames)} | ${on(x.present_median_ms)} | ${on(x.present_p99_ms)} | ${on(x.present_longest_ms)} | ${on(x.sleep_ms)} | ${ou(x.vram_mb)} | ${on(x.out_fps)} | ${d(windowSecs(x))} | ${st} |`);
  });
  w();

  // ---------- 9. unlocker
  w("## 9. Status do MFG Unlocker");
  w();
  const uj = ctx.unlockerJson?.replace(/^\uFEFF/, "").trim();
  if (uj) {
    let pretty = uj;
    try { pretty = JSON.stringify(JSON.parse(uj), null, 2); } catch { /* fica como veio */ }
    w("RTXMFG-Universal.status.json do fim da sessão:");
    w();
    w("```json");
    w(pretty);
    w("```");
  } else w("Sem arquivo de status do unlocker nesta sessão.");
  w();

  // ---------- 10. cabecalho
  w("## 10. Cabeçalho do log");
  w();
  if (!ctx.header.length) w("Sem cabeçalho.");
  else {
    w("Linhas do play.log antes da primeira linha com horário, como o jogo escreveu (sem códigos ANSI):");
    w();
    w("```text");
    for (const l of ctx.header) w(l.replace(/```/g, "'''"));
    w("```");
  }
  w();

  // ---------- 11. resumo bruto
  w("## 11. Resumo bruto (JSON)");
  w();
  w("O mesmo objeto `SessionSummary` que a tela usa, mais `stutter_times`:");
  w();
  w("```json");
  w(JSON.stringify({ summary: m, stutter_times: s.stutter_times }, null, 2));
  w("```");
  w();

  return `${o.join("\n")}\n${NOTES}`;
}

const NOTES = [
  "## 12. Notas para análise",
  "",
  "- Fonte: o `play.log` que o jogo escreve. Uma linha de medição sai a cada cerca de 5 s; cada uma vira uma amostra (janela).",
  "  Só contam janelas \"no mundo\": `draws >= 500` (carregamento e menu ficam fora de tudo).",
  "- Horários: `t_s` = segundos desde a primeira janela no mundo (pelo carimbo UTC do log); `clock_local` = hora local da linha.",
  "  `started_at` = hora local da primeira linha do log, no fuso `timezone_offset`.",
  "- Colunas da linha do tempo:",
  "  - `fps`: quadros por segundo da janela, como o jogo escreveu.",
  "  - `ms_frame_ms`: tempo médio por quadro da janela (ms).",
  "  - `prep_ms`: tempo preparando o quadro na CPU (ms).",
  "  - `draws`: objetos desenhados por quadro (draw calls).",
  "  - `busy_pct`: quanto a placa ficou ocupada (%).",
  "  - `present_frames`: quadros apresentados na janela (n).",
  "  - `present_median_ms`, `present_p99_ms`, `present_longest_ms`: tempo entre presents na janela: mediana, percentil 99 e o maior (ms).",
  "  - `sleep_ms`: espera média antes de cada tick do jogo (Reflex da NVIDIA ou XeLL da Intel), em ms.",
  "  - `vram_mb`: VRAM da própria placa em uso (MB), como o Windows conta.",
  "  - `out_fps`: FPS na tela com geração de quadros (fps do jogo x quadros por present do XeSS-FG nativo, ou x fator do MFG Unlocker",
  "    do fim da sessão). Vazio sem geração de quadros.",
  "  - `window_s` (calculado): tempo que a janela cobre = `present_frames / fps`, ou 5 s sem `present_frames`.",
  "  - `stutter`: 1 se `present_longest_ms > 100`.",
  "- `fps_avg` = soma de `present_frames` / soma de `window_s` (quadros / tempo); sem `present_frames` em alguma janela, média simples de `fps`.",
  "- Lows (aproximados), com N = soma de `present_frames` das janelas que têm `present_frames > 0`, `present_p99_ms` e `present_longest_ms`:",
  "  - 0,1% low: `frame_time_01pct_ms` = k-ésimo maior `present_longest_ms` dessas janelas, k = teto(N / 1000); `low01_fps = 1000 / frame_time_01pct_ms`.",
  "  - 1% low: cada janela de n quadros entra com seus teto(n / 100) quadros mais lentos (o `present_longest_ms` uma vez e o",
  "    `present_p99_ms` nas outras teto(n / 100) - 1 vezes); `frame_time_1pct_ms` = k-ésimo maior dessa lista, k = teto(N / 100);",
  "    `low1_fps = 1000 / frame_time_1pct_ms`.",
  "  - Cada valor é um quadro real da janela ou um limite inferior dele: os tempos são limites inferiores dos reais (o low sai um",
  "    pouco otimista) e um quadro longo pesa como um quadro, não como a janela inteira.",
  "- `stutters`: o maior entre (a) as linhas `Frame rate over 100.00ms` do Streamline dentro do tempo no mundo e (b) as janelas com",
  "  `present_longest_ms > 100`. `stutter_times` guarda o `t_s` de cada um. Na lista de engasgos, `janela_i` é a primeira janela com",
  "  `t_s >=` o do engasgo (a janela que o contém); `relogio_local_aprox` = relógio da primeira janela + `t_s` (precisão de 1 s).",
  "- Médias, medianas e o fator de geração do resumo foram arredondados a 2 casas pelo parser, como a tela mostra; as colunas da",
  "  linha do tempo trazem os números exatos do log.",
  "- `pc_*` no cabeçalho YAML descreve o PC que exportou (no momento da exportação); `log_*` e `exe_*` vêm do próprio log da sessão.",
  "- Ritmo alvo da tela: 30 fps (33,3 ms por quadro).",
  "",
].join("\n");

/** Navegador (mock): baixa o texto como arquivo. */
export function downloadText(name: string, text: string) {
  const url = URL.createObjectURL(new Blob([text], { type: "text/markdown;charset=utf-8" }));
  const a = document.createElement("a");
  a.href = url;
  a.download = name;
  document.body.appendChild(a);
  a.click();
  a.remove();
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
