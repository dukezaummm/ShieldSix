//! Markdown export of one session: the raw data in a machine-friendly form (YAML front matter,
//! tables with every sample, the unlocker status as JSON), for a person or an AI to analyse.
//! Pure: the caller hands in the session and the context (log header, unlocker JSON, this PC).
//! `src/lib/mdExport.ts` writes the same layout for the browser mock.

use std::fmt::Write as _;
use std::path::PathBuf;

use crate::perf::{self, Sample, Session};

/// Bumped when the layout of the file changes (sections, columns, keys).
pub const MD_FORMAT_VERSION: u32 = 1;

/// Absolute path ending in `.<ext>`, inside an existing folder, without control characters.
pub fn validate_path(raw: &str, ext: &str) -> Result<PathBuf, String> {
    let s = raw.trim();
    if s.is_empty() || s.chars().any(|c| c.is_control()) {
        return Err("Caminho do arquivo inválido.".into());
    }
    let p = PathBuf::from(s);
    if !p.is_absolute() {
        return Err("O caminho do arquivo precisa ser absoluto.".into());
    }
    let ext_ok = p.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext));
    let name_ok = p.file_stem().and_then(|n| n.to_str()).is_some_and(|n| !n.trim().is_empty());
    if !ext_ok || !name_ok {
        return Err(format!("O arquivo precisa terminar em .{ext}."));
    }
    match p.parent() {
        Some(d) if d.is_dir() => Ok(p),
        _ => Err(format!("A pasta escolhida para {} não existe.", file_name(&p))),
    }
}

/// Only the file name of a path (messages never show folders, user names or machine names).
pub fn file_name(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

// ------------------------------------------------------------------ no computer paths

/// Replaces every absolute path in `s` (`C:\...`, `C:/...`, `\\server\...`) by its last component,
/// so the export never carries folders, the Windows user name or the machine name.
pub fn strip_paths(s: &str) -> String {
    let b: Vec<char> = s.chars().collect();
    let stop = |c: char| c.is_whitespace() || matches!(c, ',' | ';' | '(' | ')' | '"' | '\'' | '<' | '>' | '|' | '[' | ']' | '{' | '}');
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        let boundary = i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == '_');
        let drive = boundary && b[i].is_ascii_alphabetic() && b.get(i + 1) == Some(&':') && matches!(b.get(i + 2), Some('\\') | Some('/'));
        let unc = boundary && b[i] == '\\' && b.get(i + 1) == Some(&'\\') && b.get(i + 2).is_some_and(|c| c.is_ascii_alphanumeric() || *c == '?' || *c == '.');
        if !(drive || unc) {
            out.push(b[i]);
            i += 1;
            continue;
        }
        let mut j = i;
        while j < b.len() && !stop(b[j]) {
            j += 1;
        }
        let token: String = b[i..j].iter().collect();
        // Punctuation that ends a sentence stays outside the name ("...settings.ini: 9 of ...").
        let core = token.trim_end_matches([':', '.']);
        let tail = &token[core.len()..];
        let last = core.rsplit(['\\', '/']).find(|p| !p.is_empty() && !p.ends_with(':')).unwrap_or("");
        out.push_str(if last.is_empty() { "<pasta>" } else { last });
        out.push_str(tail);
        i = j;
    }
    out
}

/// The same for every string of a JSON value (keys included).
fn strip_json_paths(v: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match v {
        Value::String(s) => Value::String(strip_paths(&s)),
        Value::Array(a) => Value::Array(a.into_iter().map(strip_json_paths).collect()),
        Value::Object(o) => Value::Object(o.into_iter().map(|(k, v)| (strip_paths(&k), strip_json_paths(v))).collect()),
        x => x,
    }
}

/// This PC, as the launcher sees it when exporting.
#[derive(Clone, Debug, Default)]
pub struct Pc {
    pub gpu: String,
    pub vram_gb: Option<f64>,
    pub cpu: String,
    pub threads: u32,
    pub ram_gb: f64,
}

/// What the file needs besides the session.
#[derive(Clone, Debug, Default)]
pub struct MdContext {
    /// Live session: numbers up to the moment of export.
    pub partial: bool,
    /// Local time of the export, RFC 3339.
    pub generated_at: String,
    /// Local UTC offset ("-03:00"): `started_at` and the clocks are local times.
    pub tz_offset: String,
    pub launcher_version: String,
    pub pc: Option<Pc>,
    /// The lines play.log starts with, before the first stamped line.
    pub header: Vec<String>,
    /// RTXMFG-Universal.status.json as saved with the session.
    pub unlocker_json: Option<String>,
}

impl MdContext {
    pub fn now(partial: bool, pc: Option<Pc>, header: Vec<String>, unlocker_json: Option<String>) -> Self {
        let now = chrono::Local::now();
        MdContext {
            partial,
            generated_at: now.to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
            tz_offset: now.offset().to_string(),
            launcher_version: env!("CARGO_PKG_VERSION").to_string(),
            pc,
            header,
            unlocker_json,
        }
    }
}

// ------------------------------------------------------------------ log header

/// The lines before the first stamped line of a play.log (build, exe, os, cpu, settings...), without ANSI codes.
pub fn log_header(text: &str) -> Vec<String> {
    text.lines()
        .take(400)
        .map(|l| perf::strip_ansi(l).trim_end_matches('\r').to_string())
        .take_while(|l| perf::line_time(l).is_none())
        .filter(|l| !l.trim().is_empty())
        .map(|l| strip_paths(&l))
        .collect()
}

/// "exe            larp.exe ..." -> ("exe", "larp.exe ..."). The key ends at the first double space.
fn header_kv(line: &str) -> (&str, &str) {
    match line.find("  ") {
        Some(i) => (line[..i].trim(), line[i..].trim()),
        None => ("", line.trim()),
    }
}

fn header_value<'a>(header: &'a [String], key: &str) -> Option<&'a str> {
    header.iter().map(|l| header_kv(l)).find(|(k, _)| *k == key).map(|(_, v)| v)
}

/// The options of the "settings" line: (key, value, source).
pub fn settings(header: &[String]) -> Vec<(String, String, &'static str)> {
    let Some(line) = header.iter().find(|l| l.contains("options set:")) else { return Vec::new() };
    let rest = &line[line.find("options set:").map(|i| i + "options set:".len()).unwrap_or(0)..];
    let (own, env) = match rest.find("; fixed by the environment:") {
        Some(i) => (&rest[..i], Some(&rest[i + "; fixed by the environment:".len()..])),
        None => (rest, None),
    };
    let mut out = Vec::new();
    let mut add = |part: &str, src: &'static str| {
        for kv in part.split(", ") {
            if let Some((k, v)) = kv.trim().split_once('=') {
                out.push((k.trim().to_string(), v.trim().to_string(), src));
            }
        }
    };
    add(own, "settings.ini");
    if let Some(e) = env {
        add(e, "ambiente");
    }
    out
}

fn exe_info(header: &[String]) -> (Option<String>, Option<u64>) {
    let Some(v) = header_value(header, "exe") else { return (None, None) };
    let sha = v.find("SHA-256 ").map(|i| v[i + 8..].split([' ', ',']).next().unwrap_or("").to_string()).filter(|s| !s.is_empty());
    let bytes = v.find(" bytes").and_then(|i| v[..i].rsplit(' ').next()).and_then(|n| n.parse().ok());
    (sha, bytes)
}

// ------------------------------------------------------------------ number helpers

/// A stored number exactly as kept (shortest form that reads back the same, '.' decimal, no exponent).
fn n(x: f64) -> String {
    if x.is_finite() {
        format!("{x}")
    } else {
        "null".into()
    }
}

/// A number computed here for the file: rounded to 6 decimals.
fn d(x: f64) -> String {
    n((x * 1e6).round() / 1e6)
}

fn on(x: Option<f64>) -> String {
    x.map(n).unwrap_or_default()
}

fn ou<T: ToString>(x: Option<T>) -> String {
    x.map(|v| v.to_string()).unwrap_or_default()
}

/// Quoted YAML scalar (a JSON string is a valid YAML double-quoted string).
fn ys(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".into())
}

fn yo(s: Option<&str>) -> String {
    s.map(ys).unwrap_or_else(|| "null".into())
}

fn yn(x: Option<f64>) -> String {
    x.map(n).unwrap_or_else(|| "null".into())
}

/// Table cell text: no pipes or line breaks.
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\r', '\n'], " ")
}

fn median(v: &[f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let k = s.len();
    Some(if k % 2 == 1 { s[k / 2] } else { (s[k / 2 - 1] + s[k / 2]) / 2.0 })
}

/// Linear interpolation between the closest ranks (R-7, the same as d3 `quantile` in the screen's histogram).
fn quantile(sorted: &[f64], p: f64) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let h = (sorted.len() - 1) as f64 * p;
    let i = h.floor() as usize;
    let lo = sorted[i];
    Some(if i + 1 >= sorted.len() { lo } else { lo + (sorted[i + 1] - lo) * (h - i as f64) })
}

/// Draw-count ranges of the "FPS por objetos desenhados" chart.
pub const DRAW_BUCKETS: [(&str, u32, Option<u32>); 4] =
    [("0-3k", 0, Some(3000)), ("3-5k", 3000, Some(5000)), ("5-7k", 5000, Some(7000)), ("7k+", 7000, None)];

/// Stutters per minute of play (the last minute takes any time past the end).
fn stutters_per_minute(times: &[f64], duration_s: f64) -> Vec<u32> {
    let mins = ((duration_s / 60.0).ceil() as usize).max(1);
    let mut out = vec![0u32; mins];
    for &t in times {
        let i = ((t / 60.0).floor().max(0.0) as usize).min(mins - 1);
        out[i] += 1;
    }
    out
}

/// "HH:MM:SS" of the first sample plus `t` seconds.
fn clock_at(samples: &[Sample], t: f64) -> String {
    let Some(first) = samples.first() else { return String::new() };
    let Ok(c) = chrono::NaiveTime::parse_from_str(&first.clock, "%H:%M:%S") else { return String::new() };
    let ms = ((t - first.t) * 1000.0).round() as i64;
    (c + chrono::Duration::milliseconds(ms)).format("%H:%M:%S").to_string()
}

// ------------------------------------------------------------------ the file

/// The whole Markdown file for `s`.
pub fn render(s: &Session, ctx: &MdContext) -> String {
    let m = &s.summary;
    let samples = &s.samples;
    let mut o = String::with_capacity(4096 + samples.len() * 160);
    let (exe_sha, exe_bytes) = exe_info(&ctx.header);
    let commit = header_value(&ctx.header, "larp").and_then(|v| v.find("commit ").map(|i| v[i + 7..].trim().to_string()));
    let (p99, p999) = perf::tail_frame_ms(samples);
    let vram_total_mb = ctx.pc.as_ref().and_then(|p| p.vram_gb).map(|g| g * 1024.0);
    let gen = m.out_fps_avg.filter(|_| m.fps_avg > 0.0).map(|o| o / m.fps_avg);
    let per_min = if m.duration_s > 0.0 { Some(m.stutters as f64 / (m.duration_s / 60.0)) } else { None };
    let settings = settings(&ctx.header);

    // ---------- front matter
    let _ = writeln!(o, "---");
    let _ = writeln!(o, "format: \"shieldsix-session-md\"");
    let _ = writeln!(o, "format_version: {MD_FORMAT_VERSION}");
    let _ = writeln!(o, "language: \"pt-BR\"");
    let _ = writeln!(o, "decimal_separator: \".\"");
    let _ = writeln!(o, "empty_cell_means: \"sem dado no log\"");
    let _ = writeln!(o, "partial: {}", ctx.partial);
    let _ = writeln!(o, "session_id: {}", ys(&m.id));
    let _ = writeln!(o, "label: {}", ys(&m.label));
    let _ = writeln!(o, "started_at: {}", ys(&m.started_at));
    let _ = writeln!(o, "timezone_offset: {}", ys(&ctx.tz_offset));
    let _ = writeln!(o, "duration_s: {}", n(m.duration_s));
    let _ = writeln!(o, "samples: {}", samples.len());
    let _ = writeln!(o, "stutters: {}", m.stutters);
    let _ = writeln!(o, "build: {}", yo(m.build.as_deref()));
    let _ = writeln!(o, "build_commit: {}", yo(commit.as_deref()));
    let _ = writeln!(o, "exe_sha256: {}", yo(exe_sha.as_deref()));
    let _ = writeln!(o, "exe_bytes: {}", exe_bytes.map(|b| b.to_string()).unwrap_or_else(|| "null".into()));
    let _ = writeln!(o, "upscaler: {}", yo(m.tech.upscaler.as_deref()));
    let _ = writeln!(o, "frame_generator: {}", yo(m.tech.frame_generator.as_deref()));
    let _ = writeln!(o, "recording_threads: {}", m.tech.recording_threads.map(|v| v.to_string()).unwrap_or_else(|| "null".into()));
    let _ = writeln!(o, "dstorage: {}", yo(m.dstorage.as_deref()));
    if settings.is_empty() {
        let _ = writeln!(o, "settings: null");
    } else {
        let _ = writeln!(o, "settings:");
        for (k, v, _) in &settings {
            let _ = writeln!(o, "  {}: {}", ys(k), ys(v));
        }
    }
    let _ = writeln!(o, "log_os: {}", yo(header_value(&ctx.header, "os")));
    let _ = writeln!(o, "log_cpu: {}", yo(header_value(&ctx.header, "cpu")));
    let _ = writeln!(o, "log_memory: {}", yo(header_value(&ctx.header, "memory")));
    let _ = writeln!(o, "log_console: {}", yo(header_value(&ctx.header, "console")));
    match &ctx.pc {
        Some(p) => {
            let _ = writeln!(o, "pc_gpu: {}", ys(&p.gpu));
            let _ = writeln!(o, "pc_vram_gb: {}", yn(p.vram_gb));
            let _ = writeln!(o, "pc_cpu: {}", ys(&p.cpu));
            let _ = writeln!(o, "pc_cpu_threads: {}", p.threads);
            let _ = writeln!(o, "pc_ram_gb: {}", n(p.ram_gb));
        }
        None => {
            let _ = writeln!(o, "pc_gpu: null");
        }
    }
    let _ = writeln!(o, "parser_version: {}", perf::PARSER_VERSION);
    let _ = writeln!(o, "world_draws_min: {}", perf::WORLD_DRAWS);
    let _ = writeln!(o, "stutter_ms: {}", n(perf::STUTTER_MS));
    let _ = writeln!(o, "generated_at: {}", ys(&ctx.generated_at));
    let _ = writeln!(o, "generator: \"ShieldSix\"");
    let _ = writeln!(o, "launcher_version: {}", ys(&ctx.launcher_version));
    let _ = writeln!(o, "---");
    let _ = writeln!(o);

    // ---------- title
    let _ = writeln!(o, "# Sessão: {}", m.label);
    let _ = writeln!(o);
    if ctx.partial {
        let _ = writeln!(o, "> Sessão em andamento (parcial): números até o momento da exportação.");
        let _ = writeln!(o);
    }
    let _ = writeln!(
        o,
        "Relatório bruto do ShieldSix para análise. Números com ponto decimal, exatamente como guardados no resumo da sessão; \
         os calculados só para este arquivo têm até 6 casas. Célula vazia = o log não trouxe esse dado. \
         Seções: 1 Resumo, 2 Notas do parser, 3 Configuração, 4 FPS por objetos, 5 Distribuição do FPS, \
         6 Engasgos por minuto, 7 Lista de engasgos, 8 Linha do tempo completa, 9 Status do MFG Unlocker, \
         10 Cabeçalho do log, 11 Resumo bruto (JSON), 12 Notas para análise."
    );
    let _ = writeln!(o);

    // ---------- 1. summary
    let _ = writeln!(o, "## 1. Resumo");
    let _ = writeln!(o);
    let _ = writeln!(o, "| métrica | valor | unidade | nota |");
    let _ = writeln!(o, "|---|---|---|---|");
    let mut row = |k: &str, v: String, u: &str, note: &str| {
        let _ = writeln!(o, "| {k} | {} | {u} | {} |", cell(&v), cell(note));
    };
    row("duration_s", n(m.duration_s), "s", "soma das janelas no mundo (quadros / fps de cada janela, ou 5 s)");
    row("samples", samples.len().to_string(), "janelas", "janelas de cerca de 5 s com draws >= 500");
    row("fps_avg", n(m.fps_avg), "fps", "total de quadros / tempo");
    row("fps_median", n(m.fps_median), "fps", "mediana do fps das janelas");
    row("frame_time_avg_ms", if m.fps_avg > 0.0 { d(1000.0 / m.fps_avg) } else { String::new() }, "ms", "1000 / fps_avg (calculado aqui)");
    row("low1_fps", n(m.low1_fps), "fps", "aproximado: 1000 / frame_time_1pct_ms (ver Notas para análise)");
    row("low01_fps", n(m.low01_fps), "fps", "aproximado: 1000 / frame_time_01pct_ms");
    row("frame_time_1pct_ms", on(p99), "ms", "quadro no 1% mais lento (limite inferior), perf::tail_frame_ms");
    row("frame_time_01pct_ms", on(p999), "ms", "quadro no 0,1% mais lento (limite inferior)");
    row("out_fps_avg", on(m.out_fps_avg), "fps", "FPS na tela com geração de quadros, média ponderada pelo tempo");
    row("frame_gen_factor", gen.map(d).unwrap_or_default(), "x", "out_fps_avg / fps_avg (calculado aqui)");
    row("stutters", m.stutters.to_string(), "engasgos", "quadros acima de 100 ms (ver Notas)");
    row("stutters_per_min", per_min.map(d).unwrap_or_default(), "engasgos/min", "stutters / (duration_s / 60)");
    row("longest_ms", n(m.longest_ms), "ms", "maior quadro de todas as janelas");
    row("prep_ms_median", n(m.prep_ms_median), "ms", "mediana do tempo preparando o quadro (CPU)");
    row("draws_median", n(m.draws_median), "draws/quadro", "mediana dos objetos desenhados por quadro");
    row("sleep_ms_median", on(m.sleep_ms_median), "ms", "mediana da espera antes do tick (Reflex ou XeLL)");
    row("vram_max_mb", ou(m.vram_max_mb), "MB", "pico de VRAM da própria placa");
    row("vram_total_mb", vram_total_mb.map(d).unwrap_or_default(), "MB", "VRAM da placa deste PC (pc_vram_gb * 1024)");
    row(
        "vram_peak_pct",
        m.vram_max_mb.zip(vram_total_mb).filter(|(_, t)| *t > 0.0).map(|(v, t)| d(v as f64 / t * 100.0)).unwrap_or_default(),
        "%",
        "vram_max_mb / vram_total_mb",
    );
    row("xess_sr_executed", m.xess_sr.as_ref().map(|x| x.executed.to_string()).unwrap_or_default(), "execuções", "XeSS-SR (upscaler)");
    row("xess_sr_failed", m.xess_sr.as_ref().map(|x| x.failed.to_string()).unwrap_or_default(), "falhas", "XeSS-SR");
    row("xefg_ok", m.xefg.as_ref().map(|x| x.ok.to_string()).unwrap_or_default(), "bool", "XeSS frame generation nativo gerou quadros");
    row("xefg_reason", m.xefg.as_ref().and_then(|x| x.reason.clone()).unwrap_or_default(), "texto", "motivo quando não gerou");
    row("xefg_per_present", m.xefg.as_ref().and_then(|x| x.per_present).map(n).unwrap_or_default(), "quadros/present", "média de quadros na tela por present");
    row("xefg_failed", m.xefg.as_ref().map(|x| x.failed.to_string()).unwrap_or_default(), "falhas", "XeSS-FG");
    row("xell_active", m.xell.as_ref().map(|x| x.active.to_string()).unwrap_or_default(), "bool", "XeLL (baixa latência da Intel) dormiu alguma vez");
    row("xell_sleep_avg_ms", m.xell.as_ref().and_then(|x| x.sleep_avg_ms).map(n).unwrap_or_default(), "ms", "média das esperas do XeLL");
    row("xell_reports_ok", m.xell.as_ref().and_then(|x| x.reports_ok).map(|b| b.to_string()).unwrap_or_default(), "bool", "XeLL recebeu relatórios de quadros");
    row("dstorage", m.dstorage.clone().unwrap_or_default(), "texto", "read = cache de texturas lido; emptied = apagado nesta sessão");
    row("recording_threads", ou(m.tech.recording_threads), "threads", "threads de gravação de comandos");
    row("upscaler", m.tech.upscaler.clone().unwrap_or_default(), "texto", "");
    row("frame_generator", m.tech.frame_generator.clone().unwrap_or_default(), "texto", "");
    let _ = writeln!(o);

    // ---------- 2. parser notes
    let _ = writeln!(o, "## 2. Notas do parser");
    let _ = writeln!(o);
    if m.notes.is_empty() {
        let _ = writeln!(o, "Nenhuma.");
    } else {
        for x in &m.notes {
            let _ = writeln!(o, "- {}", cell(x));
        }
    }
    let _ = writeln!(o);

    // ---------- 3. settings
    let _ = writeln!(o, "## 3. Configuração do jogo (linha settings do log)");
    let _ = writeln!(o);
    if settings.is_empty() {
        let _ = writeln!(o, "O log não trouxe a linha de configuração.");
    } else {
        let _ = writeln!(o, "| opção | valor | origem |");
        let _ = writeln!(o, "|---|---|---|");
        for (k, v, src) in &settings {
            let _ = writeln!(o, "| {} | {} | {src} |", cell(k), cell(v));
        }
    }
    let _ = writeln!(o);

    // ---------- 4. fps by draws
    let _ = writeln!(o, "## 4. FPS por objetos desenhados");
    let _ = writeln!(o);
    let _ = writeln!(o, "| faixa | draws_min | draws_max_exclusivo | janelas | tempo_s | fps_media | fps_mediana | fps_min | fps_max |");
    let _ = writeln!(o, "|---|---|---|---|---|---|---|---|---|");
    for (label, lo, hi) in DRAW_BUCKETS {
        let xs: Vec<&Sample> = samples.iter().filter(|s| s.draws >= lo && hi.is_none_or(|h| s.draws < h)).collect();
        let fps: Vec<f64> = xs.iter().map(|s| s.fps).collect();
        let secs: f64 = xs.iter().map(|s| perf::window_secs(s)).sum();
        let avg = (!fps.is_empty()).then(|| fps.iter().sum::<f64>() / fps.len() as f64);
        let min = fps.iter().copied().reduce(f64::min);
        let max = fps.iter().copied().reduce(f64::max);
        let _ = writeln!(
            o,
            "| {label} | {lo} | {} | {} | {} | {} | {} | {} | {} |",
            ou(hi),
            xs.len(),
            d(secs),
            avg.map(d).unwrap_or_default(),
            median(&fps).map(d).unwrap_or_default(),
            on(min),
            on(max)
        );
    }
    let _ = writeln!(o);

    // ---------- 5. distribution
    let _ = writeln!(o, "## 5. Distribuição do FPS");
    let _ = writeln!(o);
    let mut sorted: Vec<f64> = samples.iter().map(|s| s.fps).collect();
    sorted.sort_by(|a, b| a.total_cmp(b));
    if sorted.is_empty() {
        let _ = writeln!(o, "Sem amostras.");
    } else {
        let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
        let var = sorted.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / sorted.len() as f64;
        let _ = writeln!(o, "Percentis do fps das janelas (interpolação linear entre postos, R-7; uma janela = um valor):");
        let _ = writeln!(o);
        let _ = writeln!(o, "| estatística | fps |");
        let _ = writeln!(o, "|---|---|");
        let _ = writeln!(o, "| min | {} |", n(sorted[0]));
        for (name, p) in [("p1", 0.01), ("p5", 0.05), ("p10", 0.10), ("p25", 0.25), ("p50", 0.50), ("p75", 0.75), ("p90", 0.90), ("p95", 0.95), ("p99", 0.99)] {
            let _ = writeln!(o, "| {name} | {} |", quantile(&sorted, p).map(d).unwrap_or_default());
        }
        let _ = writeln!(o, "| max | {} |", n(sorted[sorted.len() - 1]));
        let _ = writeln!(o, "| media_simples | {} |", d(mean));
        let _ = writeln!(o, "| desvio_padrao | {} |", d(var.sqrt()));
        let _ = writeln!(o);
        let _ = writeln!(o, "Histograma em faixas de 1 fps (de incluso, até exclusivo):");
        let _ = writeln!(o);
        let _ = writeln!(o, "| fps_de | fps_ate | janelas | pct |");
        let _ = writeln!(o, "|---|---|---|---|");
        let lo = sorted[0].floor() as i64;
        let hi = sorted[sorted.len() - 1].ceil() as i64 + 1;
        let total = sorted.len() as f64;
        for b in lo..hi {
            let c = sorted.iter().filter(|v| v.floor() as i64 == b).count();
            let _ = writeln!(o, "| {b} | {} | {c} | {} |", b + 1, d(c as f64 / total * 100.0));
        }
    }
    let _ = writeln!(o);

    // ---------- 6. stutters per minute
    let _ = writeln!(o, "## 6. Engasgos por minuto");
    let _ = writeln!(o);
    let _ = writeln!(o, "| minuto | de_s | ate_s | engasgos |");
    let _ = writeln!(o, "|---|---|---|---|");
    for (i, c) in stutters_per_minute(&s.stutter_times, m.duration_s).iter().enumerate() {
        let _ = writeln!(o, "| {} | {} | {} | {c} |", i + 1, i * 60, (i + 1) * 60);
    }
    let _ = writeln!(o);

    // ---------- 7. stutter list
    let _ = writeln!(o, "## 7. Lista de engasgos");
    let _ = writeln!(o);
    if s.stutter_times.is_empty() {
        let _ = writeln!(o, "Nenhum engasgo.");
    } else {
        let _ = writeln!(o, "| n | t_s | relogio_local_aprox | janela_i | janela_present_longest_ms | janela_fps |");
        let _ = writeln!(o, "|---|---|---|---|---|---|");
        for (k, &t) in s.stutter_times.iter().enumerate() {
            let w = samples.iter().position(|x| x.t >= t - 1e-9);
            let ws = w.map(|i| &samples[i]);
            let _ = writeln!(
                o,
                "| {} | {} | {} | {} | {} | {} |",
                k + 1,
                n(t),
                clock_at(samples, t),
                ou(w),
                on(ws.and_then(|x| x.present_longest_ms)),
                ws.map(|x| n(x.fps)).unwrap_or_default()
            );
        }
    }
    let _ = writeln!(o);

    // ---------- 8. timeline
    let _ = writeln!(o, "## 8. Linha do tempo completa ({} amostras)", samples.len());
    let _ = writeln!(o);
    let _ = writeln!(
        o,
        "| i | t_s | clock_local | fps | ms_frame_ms | prep_ms | draws | busy_pct | present_frames | present_median_ms | present_p99_ms | present_longest_ms | sleep_ms | vram_mb | out_fps | window_s | stutter |"
    );
    let _ = writeln!(o, "|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|");
    for (i, x) in samples.iter().enumerate() {
        let st = x.present_longest_ms.is_some_and(|l| l > perf::STUTTER_MS);
        let _ = writeln!(
            o,
            "| {i} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            n(x.t),
            cell(&x.clock),
            n(x.fps),
            n(x.ms_frame),
            n(x.prep_ms),
            x.draws,
            n(x.busy_pct),
            ou(x.present_frames),
            on(x.present_median_ms),
            on(x.present_p99_ms),
            on(x.present_longest_ms),
            on(x.sleep_ms),
            ou(x.vram_mb),
            on(x.out_fps),
            d(perf::window_secs(x)),
            u8::from(st)
        );
    }
    let _ = writeln!(o);

    // ---------- 9. unlocker
    let _ = writeln!(o, "## 9. Status do MFG Unlocker");
    let _ = writeln!(o);
    match ctx.unlocker_json.as_deref().map(|t| t.trim_start_matches('\u{feff}').trim()).filter(|t| !t.is_empty()) {
        Some(j) => {
            let pretty = serde_json::from_str::<serde_json::Value>(j).ok().and_then(|v| serde_json::to_string_pretty(&strip_json_paths(v)).ok());
            let _ = writeln!(o, "RTXMFG-Universal.status.json do fim da sessão:");
            let _ = writeln!(o);
            let _ = writeln!(o, "```json");
            let _ = writeln!(o, "{}", pretty.unwrap_or_else(|| strip_paths(j)));
            let _ = writeln!(o, "```");
        }
        None => {
            let _ = writeln!(o, "Sem arquivo de status do unlocker nesta sessão.");
        }
    }
    let _ = writeln!(o);

    // ---------- 10. header
    let _ = writeln!(o, "## 10. Cabeçalho do log");
    let _ = writeln!(o);
    if ctx.header.is_empty() {
        let _ = writeln!(o, "Sem cabeçalho.");
    } else {
        let _ = writeln!(o, "Linhas do play.log antes da primeira linha com horário, como o jogo escreveu (sem códigos ANSI; caminhos do PC reduzidos ao nome final):");
        let _ = writeln!(o);
        let _ = writeln!(o, "```text");
        for l in &ctx.header {
            let _ = writeln!(o, "{}", l.replace("```", "'''"));
        }
        let _ = writeln!(o, "```");
    }
    let _ = writeln!(o);

    // ---------- 11. raw summary
    let _ = writeln!(o, "## 11. Resumo bruto (JSON)");
    let _ = writeln!(o);
    let _ = writeln!(o, "O mesmo objeto `SessionSummary` que a tela usa, mais `stutter_times`:");
    let _ = writeln!(o);
    let _ = writeln!(o, "```json");
    let raw = strip_json_paths(serde_json::json!({ "summary": m, "stutter_times": s.stutter_times }));
    let _ = writeln!(o, "{}", serde_json::to_string_pretty(&raw).unwrap_or_default());
    let _ = writeln!(o, "```");
    let _ = writeln!(o);

    // ---------- 12. notes
    o.push_str(NOTES);
    o
}

const NOTES: &str = "## 12. Notas para análise

- Fonte: o `play.log` que o LarpCity escreve. Uma linha de medição sai a cada cerca de 5 s; cada uma vira uma amostra (janela).
  Só contam janelas \"no mundo\": `draws >= 500` (carregamento e menu ficam fora de tudo).
- Horários: `t_s` = segundos desde a primeira janela no mundo (pelo carimbo UTC do log); `clock_local` = hora local da linha.
  `started_at` = hora local da primeira linha do log, no fuso `timezone_offset`.
- Colunas da linha do tempo:
  - `fps`: quadros por segundo da janela, como o jogo escreveu.
  - `ms_frame_ms`: tempo médio por quadro da janela (ms).
  - `prep_ms`: tempo preparando o quadro na CPU (ms).
  - `draws`: objetos desenhados por quadro (draw calls).
  - `busy_pct`: quanto a placa ficou ocupada (%).
  - `present_frames`: quadros apresentados na janela (n).
  - `present_median_ms`, `present_p99_ms`, `present_longest_ms`: tempo entre presents na janela: mediana, percentil 99 e o maior (ms).
  - `sleep_ms`: espera média antes de cada tick do jogo (Reflex da NVIDIA ou XeLL da Intel), em ms.
  - `vram_mb`: VRAM da própria placa em uso (MB), como o Windows conta.
  - `out_fps`: FPS na tela com geração de quadros (fps do jogo x quadros por present do XeSS-FG nativo, ou x fator do MFG Unlocker
    do fim da sessão). Vazio sem geração de quadros.
  - `window_s` (calculado): tempo que a janela cobre = `present_frames / fps`, ou 5 s sem `present_frames`.
  - `stutter`: 1 se `present_longest_ms > 100`.
- `fps_avg` = soma de `present_frames` / soma de `window_s` (quadros / tempo); sem `present_frames` em alguma janela, média simples de `fps`.
- Lows (aproximados), com N = soma de `present_frames` das janelas que têm `present_frames > 0`, `present_p99_ms` e `present_longest_ms`:
  - 0,1% low: `frame_time_01pct_ms` = k-ésimo maior `present_longest_ms` dessas janelas, k = teto(N / 1000); `low01_fps = 1000 / frame_time_01pct_ms`.
  - 1% low: cada janela de n quadros entra com seus teto(n / 100) quadros mais lentos (o `present_longest_ms` uma vez e o
    `present_p99_ms` nas outras teto(n / 100) - 1 vezes); `frame_time_1pct_ms` = k-ésimo maior dessa lista, k = teto(N / 100);
    `low1_fps = 1000 / frame_time_1pct_ms`.
  - Cada valor é um quadro real da janela ou um limite inferior dele: os tempos são limites inferiores dos reais (o low sai um
    pouco otimista) e um quadro longo pesa como um quadro, não como a janela inteira.
- `stutters`: o maior entre (a) as linhas `Frame rate over 100.00ms` do Streamline dentro do tempo no mundo e (b) as janelas com
  `present_longest_ms > 100`. `stutter_times` guarda o `t_s` de cada um. Na lista de engasgos, `janela_i` é a primeira janela com
  `t_s >=` o do engasgo (a janela que o contém); `relogio_local_aprox` = relógio da primeira janela + `t_s` (precisão de 1 s).
- Médias, medianas e o fator de geração do resumo foram arredondados a 2 casas pelo parser, como a tela mostra; as colunas da
  linha do tempo trazem os números exatos do log.
- `pc_*` no cabeçalho YAML descreve o PC que exportou (no momento da exportação); `log_*` e `exe_*` vêm do próprio log da sessão.
- Sem caminhos do computador: todo caminho absoluto do log (pastas, nome de usuário do Windows, nome da máquina) sai reduzido ao
  nome final (ex.: `settings.ini`, `larp.exe`).
- Ritmo alvo da tela: 30 fps (33,3 ms por quadro).
";

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    const A31: &str = include_str!("../tests/fixtures/a3-1-filtered.log");
    const A31_UNLOCKER: &str = include_str!("../tests/fixtures/a3-1-unlocker.status.json");

    fn ctx(partial: bool) -> MdContext {
        MdContext {
            partial,
            generated_at: "2026-12-09T20:00:00-03:00".into(),
            tz_offset: "-03:00".into(),
            launcher_version: "0.4.0".into(),
            pc: Some(Pc { gpu: "Placa X".into(), vram_gb: Some(8.0), cpu: "CPU Y".into(), threads: 12, ram_gb: 31.9 }),
            header: log_header(A31),
            unlocker_json: Some(A31_UNLOCKER.into()),
        }
    }

    fn fixture() -> Session {
        let off = FixedOffset::west_opt(3 * 3600).unwrap();
        let mut s = perf::analyze(A31, off, perf::parse_unlocker_status(A31_UNLOCKER).as_ref());
        s.summary.id = "20261209-061133-sessao-nativa-a3-1-20261209".into();
        s.summary.label = "A3 | 1".into();
        s
    }

    /// The table rows of the section that starts with `head` (up to the next section).
    fn section_rows<'a>(md: &'a str, head: &str) -> Vec<&'a str> {
        let i = md.find(head).unwrap_or_else(|| panic!("missing {head}"));
        let rest = &md[i + head.len()..];
        let end = rest.find("\n## ").unwrap_or(rest.len());
        rest[..end].lines().filter(|l| l.starts_with("| ") && !l.starts_with("| i |")).collect()
    }

    #[test]
    fn fixture_has_front_matter_sections_and_every_sample() {
        let s = fixture();
        assert_eq!(s.samples.len(), 130);
        let md = render(&s, &ctx(false));
        assert!(md.starts_with("---\nformat: \"shieldsix-session-md\"\n"));
        let fm_end = md[4..].find("\n---\n").unwrap();
        let fm = &md[..fm_end + 4];
        for k in [
            "session_id: \"20261209-061133-sessao-nativa-a3-1-20261209\"",
            "label: \"A3 | 1\"",
            "partial: false",
            "samples: 130",
            "stutters: 13",
            "build: \"v1.3.0-duke\"",
            "build_commit: \"f2d29fea48a9\"",
            "decimal_separator: \".\"",
            "launcher_version: \"0.4.0\"",
            "pc_gpu: \"Placa X\"",
            "pc_vram_gb: 8",
            "  \"frame_generation\": \"2x\"",
            "  \"frame_rate\": \"60 (LARP_FRAME_RATE)\"",
            "started_at: \"2026-12-09T06:11:",
        ] {
            assert!(fm.contains(k), "front matter lacks {k}:\n{fm}");
        }
        for h in [
            "## 1. Resumo",
            "## 2. Notas do parser",
            "## 3. Configuração do jogo",
            "## 4. FPS por objetos desenhados",
            "## 5. Distribuição do FPS",
            "## 6. Engasgos por minuto",
            "## 7. Lista de engasgos",
            "## 8. Linha do tempo completa (130 amostras)",
            "## 9. Status do MFG Unlocker",
            "## 10. Cabeçalho do log",
            "## 11. Resumo bruto (JSON)",
            "## 12. Notas para análise",
        ] {
            assert!(md.contains(h), "missing {h}");
        }
        // One row per sample (header and separator excluded), in order, every column filled as stored.
        let rows: Vec<&str> = section_rows(&md, "## 8. Linha do tempo completa").into_iter().filter(|l| !l.starts_with("|---")).collect();
        assert_eq!(rows.len(), s.samples.len());
        for (i, (r, x)) in rows.iter().zip(&s.samples).enumerate() {
            let cols: Vec<&str> = r.trim_matches('|').split(" | ").map(str::trim).collect();
            assert_eq!(cols.len(), 17, "{r}");
            assert_eq!(cols[0], i.to_string());
            assert_eq!(cols[3], format!("{}", x.fps));
            assert_eq!(cols[6], x.draws.to_string());
            assert_eq!(cols[11], x.present_longest_ms.map(|v| format!("{v}")).unwrap_or_default());
        }
        let stutters: Vec<&str> = section_rows(&md, "## 7. Lista de engasgos").into_iter().filter(|l| !l.starts_with("|---") && !l.starts_with("| n |")).collect();
        assert_eq!(stutters.len(), 13);
        assert!(md.contains("\"xemfgOutputFpsMilli\": 46556"));
        assert!(md.contains("| low1_fps | "));
        assert!(md.contains("A3 \\| 1") || md.contains("# Sessão: A3 | 1"));
        assert!(!md.contains('\u{2014}'), "no em dash");
        assert!(!md.contains('\r'));
        // The histogram counts every sample once.
        let hist: u32 = section_rows(&md, "| fps_de |").iter().filter(|l| !l.starts_with("|---")).map(|l| l.split(" | ").nth(2).unwrap().trim().parse::<u32>().unwrap()).sum();
        assert_eq!(hist as usize, s.samples.len());
    }

    #[test]
    fn live_is_partial_and_empty_is_harmless() {
        let md = render(&fixture(), &ctx(true));
        assert!(md.contains("partial: true") && md.contains("(parcial)"));
        let empty = render(&Session::default(), &MdContext::default());
        assert!(empty.contains("## 8. Linha do tempo completa (0 amostras)") && empty.contains("Sem amostras."));
        assert!(empty.contains("settings: null") && empty.contains("Sem arquivo de status"));
    }

    #[test]
    fn header_and_settings() {
        let h = log_header(A31);
        assert_eq!(h.len(), 2, "{h:?}");
        let st = settings(&h);
        assert_eq!(st.len(), 10);
        assert_eq!(st[0], ("language".into(), "pt-BR".into(), "settings.ini"));
        assert_eq!(st[9].2, "ambiente");
        let hdr = vec!["exe            larp.exe 18115072 bytes, SHA-256 91a75a00".to_string()];
        assert_eq!(exe_info(&hdr), (Some("91a75a00".into()), Some(18115072)));
    }

    #[test]
    fn no_computer_paths() {
        assert_eq!(strip_paths(r"settings       C:\Larp\data\7952987A\settings.ini: 9 of 103"), "settings       settings.ini: 9 of 103");
        assert_eq!(
            strip_paths(r"title          7952987A, storage C:\Users\fulano\Desktop\Larp\data\7952987A/storage (2048 MB)"),
            "title          7952987A, storage storage (2048 MB)"
        );
        assert_eq!(strip_paths(r"mods winmm.dll: C:\WINDOWS\SYSTEM32\WINMM.dll (Windows' own)"), "mods winmm.dll: WINMM.dll (Windows' own)");
        assert_eq!(strip_paths(r"share \\PC-DO-FULANO\jogos\larp.exe ok"), "share larp.exe ok");
        assert_eq!(strip_paths("ratio 2:1, http://x, a=b"), "ratio 2:1, http://x, a=b");
        let v = strip_json_paths(serde_json::json!({ "path": r"C:\Users\fulano\x\RTX.dll", "n": 1 }));
        assert_eq!(v["path"], "RTX.dll");
        // The real fixture: header and unlocker carry no drive path.
        let md = render(&fixture(), &ctx(false));
        assert!(!md.contains(r":\"), "a path survived");
    }

    #[test]
    fn numbers() {
        assert_eq!(n(41.37), "41.37");
        assert_eq!(n(60.0), "60");
        assert_eq!(d(1.0 / 3.0), "0.333333");
        assert_eq!(quantile(&[1.0, 2.0, 3.0, 4.0], 0.5), Some(2.5));
        assert_eq!(quantile(&[5.0], 0.9), Some(5.0));
        assert_eq!(stutters_per_minute(&[0.0, 59.9, 60.0, 500.0], 130.0), vec![2, 1, 1]);
    }

    #[test]
    fn md_path_rules() {
        let tmp = std::env::temp_dir();
        let ok = tmp.join("sessao.MD");
        assert_eq!(validate_path(ok.to_str().unwrap(), "md").unwrap(), ok);
        assert!(validate_path("sessao.md", "md").is_err(), "relative");
        assert!(validate_path(tmp.join("sessao.pdf").to_str().unwrap(), "md").is_err(), "extension");
        assert!(validate_path(tmp.join(".md").to_str().unwrap(), "md").is_err(), "no name");
        assert!(validate_path(tmp.join("nao-existe-xyz").join("a.md").to_str().unwrap(), "md").is_err(), "folder");
        assert!(validate_path(&format!("{}\u{7}x.md", tmp.display()), "md").is_err(), "control");
        assert!(validate_path("", "md").is_err());
    }

    /// Writes a sample session report (sessao-exemplo.md) from a real session (run by hand:
    /// `cargo test export_real_session -- --ignored`).
    #[test]
    #[ignore]
    fn export_real_session() {
        let root = crate::sessions::root();
        let id = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .find(|n| n.ends_with("sessao-nativa-c-1-20261209"))
            .expect("session sessao-nativa-c-1-20261209");
        let s = crate::sessions::load_in(&root, &id).unwrap();
        let hw = crate::sys::hardware();
        let pc = Pc { gpu: hw.gpu.clone(), vram_gb: hw.vram_gb, cpu: hw.cpu.clone(), threads: hw.threads, ram_gb: hw.ram_gb };
        let c = MdContext::now(false, Some(pc), crate::sessions::header_in(&root, &id), crate::sessions::unlocker_raw_in(&root, &id));
        let md = render(&s, &c);
        let out = std::env::temp_dir().join("shieldsix-sessao-exemplo");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("sessao-exemplo.md"), md.as_bytes()).unwrap();
        println!("{} samples, {} bytes", s.samples.len(), md.len());
    }
}
