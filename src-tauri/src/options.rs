//! "Opções do LARP": every option LARP 1.3.0 really has, from the verified catalog
//! (data\larp-opcoes.json) and its UI overlay (data\larp-opcoes-ui.json, made by
//! data\larp-opcoes-ui.py: texts in PT and EN, the value rule of each option, who owns it).
//!
//! One writer for the four ini files LARP reads (data\7952987A\settings.ini and menu_style.ini,
//! controls.ini, options.ini) and for the player's start variables (kit Backups\state.json
//! `choices.env`, applied at each Jogar through the kit's medir.ps1 -Extra, after the package's
//! own LARP_* clearing: bin\launch.ps1 has no way to pass one). Every value is checked against the
//! catalog's rule (a white list); nothing typed reaches PowerShell unchecked. Before each write the
//! file is copied to %LOCALAPPDATA%\ShieldSix\larp-opcoes\backups and the value it had is kept per
//! key (historico.json), so each change can be undone; "Restaurar padrão" puts LARP's own default
//! back (`default` in settings.ini, the line taken out elsewhere). Nothing is written while
//! larp.exe runs or a kit action holds the kit's lock.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::larp::{Larp, PlayMode};

/// The UI overlay (texts, rules, access): the same file the page imports.
const UI: &str = include_str!("../data/larp-opcoes-ui.json");
/// The verified catalog, kept beside it so a test proves both list the same options.
#[cfg(test)]
const CATALOG: &str = include_str!("../data/larp-opcoes.json");
/// The title's id: its settings live in data\<id>\.
pub(crate) const TITLE_ID: &str = "7952987A";
/// Backups kept per file.
const KEEP_BACKUPS: usize = 30;

#[derive(Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Rule {
    #[serde(default)]
    pub values: Vec<String>,
    #[serde(default)]
    pub num: Option<String>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub keys: bool,
    /// Values the file may hold for a number: the F10 of the native build Z writes gamma by its
    /// label ("2.40") and LARP reads a number as the step (mega larp-game settings.rs gamma), so a
    /// label is kept as written, never turned into a number here. Label -> step.
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    /// Values of the list read only by some builds (`rc4`, `Z`...: [`crate::build_id::option_tokens`]),
    /// as the option's own `builds`: offered and written only while bin\larp.exe is one of them.
    #[serde(default)]
    pub only: BTreeMap<String, Vec<String>>,
}

impl Rule {
    /// Whether the installed build (its tokens) reads value `v` of the list.
    pub fn value_fits(&self, v: &str, tokens: &[String]) -> bool {
        self.only.get(v).is_none_or(|b| b.iter().any(|t| tokens.contains(t)))
    }
    /// The value to write for `v` on the installed build: a label ("2.40") only where LARP reads
    /// it (build Z and the ones made on it, [`LABEL_BUILDS`]); elsewhere its step ("15"), since
    /// v1.3.0, rc.4 and v1.3.1 parse "2.40" as the number 2.4, match no step and drop it
    /// (v131 larp-hle settings.rs parse). Anything else as it is.
    pub fn written_value<'a>(&'a self, v: &'a str, tokens: &[String]) -> &'a str {
        match self.labels.get(v) {
            Some(step) if !LABEL_BUILDS.iter().any(|b| tokens.iter().any(|t| t == b)) => step,
            _ => v,
        }
    }
}

/// The builds whose settings parser has the label choices of [`Rule::labels`] (mega larp-game
/// settings.rs gamma choices, build Z).
pub const LABEL_BUILDS: &[&str] = &["Z", "U"];

#[derive(Deserialize, Clone, Debug)]
pub struct Opt {
    pub id: String,
    pub src: String,
    pub key: String,
    #[serde(default)]
    pub env: Option<String>,
    pub access: String,
    #[serde(default)]
    pub store: Option<String>,
    #[serde(default)]
    pub rule: Option<Rule>,
    #[serde(default)]
    pub section_ini: Option<String>,
    #[serde(default, rename = "envName")]
    pub env_name: Option<String>,
    /// Only in the kit's native build (the XeSS fork), not in LARP 1.3.0: shown and written only
    /// while that build is in bin\larp.exe.
    #[serde(default)]
    pub native: bool,
    /// The builds that read it (`rc4`, or the native stage that brought it, `D`, `E`, `F`, `J`...: read
    /// by that stage and any made on it, [`crate::build_id::option_tokens`]); empty: every build.
    /// Offered, written and passed at start only while bin\larp.exe is one of them.
    #[serde(default)]
    pub builds: Vec<String>,
    /// The builds that do NOT read it although they stand on one of `builds` (`V`: the engine's new base
    /// reads none of the heap, mesh or interface variables of stages U and Z). Checked before `builds`.
    #[serde(default, rename = "notBuilds")]
    pub not_builds: Vec<String>,
    /// A kit choice's owner in the kit (`tweak`, `stream`, `console`, `heap`).
    #[serde(default)]
    pub link: Option<String>,
    /// LARP's own default, in words per language (`on`, `off`, `fast`, `the game decides`...).
    #[serde(default)]
    pub def: Option<BTreeMap<String, String>>,
    /// The control the page draws (`toggle`, `select`...).
    #[serde(default)]
    pub ui: Option<String>,
}

impl Opt {
    /// The variable a start option sets (the catalog key, or the name an F10 line is applied as).
    fn var(&self) -> &str {
        self.env_name.as_deref().unwrap_or(&self.key)
    }
    /// Whether the installed build (its [`crate::build_id::option_tokens`]) reads this option.
    fn fits(&self, tokens: &[String]) -> bool {
        if self.not_builds.iter().any(|b| tokens.contains(b)) {
            return false;
        }
        self.builds.is_empty() || self.builds.iter().any(|b| tokens.contains(b))
    }
    /// The file key of an ini option (controls.ini `bind:` rows are the key after it).
    fn ini_key(&self) -> &str {
        self.key.strip_prefix("bind:").unwrap_or(&self.key)
    }
}

#[derive(Deserialize, Default)]
struct Ui {
    options: Vec<Opt>,
    /// The key names LARP's controls.ini takes (mouse.rs parse_vk), besides one letter or digit and 0xNN.
    #[serde(default, rename = "keyNames")]
    key_names: Vec<String>,
}

fn ui() -> &'static Ui {
    static U: OnceLock<Ui> = OnceLock::new();
    U.get_or_init(|| serde_json::from_str::<Ui>(UI).unwrap_or_default())
}

pub fn all() -> &'static [Opt] {
    &ui().options
}

/// One key of a controls.ini binding, as LARP's parse_vk reads it (case aside): one letter or
/// digit, 0xNN, or one of its names. Written in upper case (`0x` kept for a code).
fn key_token(t: &str) -> Option<String> {
    let u = t.to_ascii_uppercase();
    if u.len() == 1 && u.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(u);
    }
    if let Some(h) = u.strip_prefix("0X") {
        return (!h.is_empty() && h.len() <= 4 && h.chars().all(|c| c.is_ascii_hexdigit()) && u8::from_str_radix(h, 16).is_ok()).then(|| format!("0x{h}"));
    }
    ui().key_names.contains(&u).then_some(u)
}

pub fn find(id: &str) -> Option<&'static Opt> {
    all().iter().find(|o| o.id == id)
}

/// Whether a start variable is an on/off switch (its values only `0` and `1`, or drawn as a toggle).
fn env_switch(o: &Opt) -> bool {
    let vals = o.rule.as_ref().map(|r| r.values.as_slice()).unwrap_or_default();
    o.ui.as_deref() == Some("toggle") || (!vals.is_empty() && vals.iter().all(|v| v == "0" || v == "1"))
}

/// What the game really runs with for start variable `name`: the value given (`on`/`true`/`yes` read
/// as `1` and `off`/`false`/`no` as `0` for a switch), or, when none was given, LARP's own default
/// where the catalog says it as a value (`on` -> `1` when `1` turns it on, `fast`...). None: given
/// nothing and the default is not one value (by the card, the game decides...), or not in the catalog.
pub fn env_effective(name: &str, given: Option<&str>) -> Option<String> {
    let o = find(&format!("env:{name}"));
    let vals: &[String] = o.and_then(|o| o.rule.as_ref()).map(|r| r.values.as_slice()).unwrap_or_default();
    let switchy = o.is_some_and(env_switch) || vals.iter().any(|v| v == "1");
    let norm = |v: &str| -> String {
        let l = v.trim().to_ascii_lowercase();
        match l.as_str() {
            "on" | "true" | "yes" if switchy => "1".into(),
            "off" | "false" | "no" if switchy => "0".into(),
            _ => l,
        }
    };
    if let Some(v) = given {
        return Some(norm(v));
    }
    let def = o?.def.as_ref()?.get("en")?.trim().to_ascii_lowercase();
    match def.as_str() {
        "on" if switchy => Some("1".into()),
        "off" if switchy => Some("0".into()),
        d @ ("0" | "1") if switchy => Some(d.to_string()),
        d if vals.iter().any(|v| v.eq_ignore_ascii_case(d)) => Some(d.to_string()),
        _ => None,
    }
}

// ------------------------------------------------------------------ white list

/// Characters a folder or file path may not have here (quotes and PowerShell's own).
const PATH_BAD: &[char] = &['\'', '"', '`', '$', ';', '&', '|', '<', '>', '%', '^', '*', '?', '\n', '\r', '\t'];

/// The value as written, if the option's rule takes it.
pub fn validate(o: &Opt, raw: &str) -> Result<String, String> {
    let v = raw.trim();
    let bad = || format!("Valor que o jogo não aceita em {}: {v}", o.id);
    if v.is_empty() || v.len() > 260 || v.chars().any(char::is_control) {
        return Err(bad());
    }
    let Some(r) = &o.rule else { return Err(format!("{} não pode ser mudada por esta tela.", o.id)) };
    if r.values.iter().any(|x| x == v) || r.labels.contains_key(v) {
        return Ok(v.to_string());
    }
    if let Some(kind) = r.num.as_deref() {
        let digits = v.trim_start_matches('-');
        let plain = !digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == '.') && digits.matches('.').count() <= 1;
        if plain && !digits.starts_with('.') && !digits.ends_with('.') {
            let n: Option<f64> = if kind == "int" { (!digits.contains('.')).then(|| v.parse::<i64>().ok()).flatten().map(|i| i as f64) } else { v.parse::<f64>().ok() };
            if let Some(n) = n.filter(|n| n.is_finite()) {
                if r.min.is_none_or(|m| n >= m) && r.max.is_none_or(|m| n <= m) {
                    return Ok(v.to_string());
                }
            }
        }
        return Err(bad());
    }
    if r.keys {
        // none / unbound alone take the key away (mouse.rs key_for); else up to 6 keys LARP knows
        // (an unknown one would be dropped by LARP without a word, the binding back to its default)
        if v.eq_ignore_ascii_case("none") || v.eq_ignore_ascii_case("unbound") {
            return Ok(v.to_ascii_lowercase());
        }
        let toks: Vec<&str> = v.split(',').map(str::trim).collect();
        if toks.len() <= 6 {
            if let Some(keys) = toks.iter().map(|t| if t.len() <= 20 { key_token(t) } else { None }).collect::<Option<Vec<String>>>() {
                return Ok(keys.join(", "));
            }
        }
        return Err(bad());
    }
    if let Some(kind) = r.path.as_deref() {
        let b = v.as_bytes();
        let absolute = b.len() > 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\';
        if !absolute || v.len() > 240 || v.contains(PATH_BAD) || v.contains("..") {
            return Err(format!("{}: use um caminho completo (C:\\...), sem aspas nem $ ; & | < > % ^ * ?", o.id));
        }
        // in an ini file LARP cuts the value at `#` (an inline comment): the folder would be another
        if v.contains('#') && o.store.as_deref() != Some("env") {
            return Err(format!("{}: um caminho com # não pode ir neste arquivo (o jogo lê o # como comentário).", o.id));
        }
        let p = Path::new(v);
        let fine = match kind {
            "dll" => p.is_file() && v.to_ascii_lowercase().ends_with(".dll"),
            _ => p.is_dir(),
        };
        return if fine { Ok(v.trim_end_matches('\\').to_string()) } else { Err(format!("{}: {v} não existe (ou não é {}).", o.id, if kind == "dll" { "uma DLL" } else { "uma pasta" })) };
    }
    Err(bad())
}

/// A start variable's value the launcher passes on: checked again at each start, and only
/// letters, digits and `. _ -` (or a checked path), so nothing can close the quoted argument.
fn env_safe(o: &Opt, v: &str) -> Option<String> {
    let v = validate(o, v).ok()?;
    let plain = v.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
    (plain || o.rule.as_ref().is_some_and(|r| r.path.is_some())).then_some(v).filter(|v| !v.contains('\''))
}

// ------------------------------------------------------------------ files

/// The LARP folder and the launcher's own store (backups and the value history).
pub struct Ctx {
    pub larp: Larp,
    pub store: PathBuf,
    /// The kit's native build in bin\larp.exe (None: found out from the exe's hash, as
    /// Atualizações and Tecnologias do; tests set it).
    pub native: Option<bool>,
    /// The build tokens of bin\larp.exe (None: from its hash, [`crate::build_id::option_tokens`]; tests set it).
    pub builds: Option<Vec<String>>,
    /// The game starts as a Series S (None: the kit's console choice, [`crate::kit::chosen_series_x`]; tests set it).
    pub series_s: Option<bool>,
    /// The PC's RAM in GB (None: [`crate::sys::hardware`]; tests set it).
    pub ram_gb: Option<f64>,
    /// An NVIDIA card (None: [`crate::sys::hardware`]; tests set it).
    pub nvidia: Option<bool>,
}

impl Ctx {
    pub fn real(larp: Larp) -> Ctx {
        Ctx { larp, store: crate::prefs::data_dir().join("larp-opcoes"), native: None, builds: None, series_s: None, ram_gb: None, nvidia: None }
    }
    /// What the installed exe is for the options gated by build (`rc4`, `D`, `E`).
    fn build_tokens(&self) -> Vec<String> {
        self.builds.clone().unwrap_or_else(|| crate::build_id::option_tokens(&crate::build_id::identify(&self.larp)))
    }
    /// Whether the game starts as a Series S (the kit's default: Series X only when chosen).
    fn series_s(&self) -> bool {
        self.series_s.unwrap_or_else(|| !crate::kit::chosen_series_x(&self.larp))
    }
    /// Whether the kit's native build is installed (update::is_native: its stage by the kit's
    /// BUILD-NATIVA.json, or the exe's hash known as a native build).
    fn ram_gb(&self) -> f64 {
        self.ram_gb.unwrap_or_else(|| crate::sys::hardware().ram_gb)
    }
    fn is_nvidia(&self) -> bool {
        self.nvidia.unwrap_or_else(|| crate::sys::hardware().is_nvidia())
    }
    /// The card's maker as [`crate::sys::Hardware::gpu_vendor`] says; with `nvidia` set (tests): "nvidia"
    /// or unknown.
    fn gpu_vendor(&self) -> &'static str {
        match self.nvidia {
            Some(true) => "nvidia",
            Some(false) => "",
            None => crate::sys::hardware().gpu_vendor,
        }
    }
    fn is_native(&self) -> bool {
        self.native.unwrap_or_else(|| {
            crate::larp::native_build(&self.larp).is_some() || crate::build_id::identify(&self.larp).kind == crate::build_id::BuildKind::Native
        })
    }
    fn title_dir(&self) -> PathBuf {
        self.larp.root.join("data").join(TITLE_ID)
    }
    fn settings(&self) -> PathBuf {
        self.title_dir().join("settings.ini")
    }
    fn menu(&self) -> PathBuf {
        self.title_dir().join("menu_style.ini")
    }
    /// The controls.ini LARP reads (LARP_CONTROLS_INI aside, which the package does not set):
    /// the LARP folder's, else data\<id>\, else bin\; none yet: the LARP folder's.
    fn controls(&self) -> PathBuf {
        let c = [self.larp.root.join("controls.ini"), self.title_dir().join("controls.ini"), self.larp.bin().join("controls.ini")];
        c.iter().find(|p| p.is_file()).cloned().unwrap_or_else(|| c[0].clone())
    }
    fn options(&self) -> PathBuf {
        self.larp.root.join("options.ini")
    }
    fn state(&self) -> PathBuf {
        self.larp.kit().join("Backups").join("state.json")
    }
    fn file_of(&self, store: &str) -> Option<PathBuf> {
        Some(match store {
            "settings" => self.settings(),
            "menu" => self.menu(),
            "controls" => self.controls(),
            "options" => self.options(),
            _ => return None,
        })
    }
    fn history_path(&self) -> PathBuf {
        self.store.join("historico.json")
    }
    fn backups(&self) -> PathBuf {
        self.store.join("backups")
    }
}

/// The store of an option's file by its catalog source (read only rows too).
fn store_of_src(src: &str) -> Option<&'static str> {
    Some(match src {
        "settings.ini" => "settings",
        "menu_style.ini" => "menu",
        "controls.ini" => "controls",
        "options.ini" => "options",
        _ => return None,
    })
}

/// A settings file's text as LARP reads it: UTF-16 by its byte order mark, else UTF-8 (lossy),
/// without a leading BOM. And whether its lines end in CRLF.
fn decode(bytes: &[u8]) -> (String, bool) {
    let text = if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_be_bytes(*c)).collect::<Vec<_>>())
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };
    let text = text.trim_start_matches('\u{feff}').to_string();
    let crlf = text.contains("\r\n");
    (text, crlf)
}

/// A `key = value` line's key and value (inline `;`/`#` comment left out), as LARP's file.rs.
fn entry(line: &str) -> Option<(&str, &str)> {
    let t = line.trim();
    if t.is_empty() || t.starts_with([';', '#', '[']) {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    Some((k.trim(), v.split([';', '#']).next().unwrap_or("").trim()))
}

/// The key's value: its last line, as LARP reads it.
pub fn ini_get(text: &str, key: &str) -> Option<String> {
    text.lines().filter_map(entry).rfind(|(k, _)| *k == key).map(|(_, v)| v.to_string())
}

/// `key = value` in place of the key's last line (its inline comment kept); a key the file does
/// not have goes at the end of `section` (made at the end when missing), or at the end of the file.
pub fn ini_set(text: &str, key: &str, value: &str, section: Option<&str>) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let line = format!("{key} = {value}");
    if let Some(i) = lines.iter().rposition(|l| entry(l).is_some_and(|(k, _)| k == key)) {
        let comment = lines[i].split_once('=').and_then(|(_, v)| v.find([';', '#']).map(|at| v[at..].trim_end().to_string()));
        lines[i] = match comment {
            Some(c) => format!("{line} {c}"),
            None => line,
        };
    } else if let Some(sec) = section {
        let header = format!("[{sec}]");
        match lines.iter().position(|l| l.trim() == header) {
            Some(start) => {
                let end = lines[start + 1..].iter().position(|l| l.trim().starts_with('[')).map_or(lines.len(), |n| start + 1 + n);
                let after = (start + 1..end).rev().find(|&i| entry(&lines[i]).is_some()).unwrap_or(start);
                lines.insert(after + 1, line);
            }
            None => {
                lines.push(String::new());
                lines.push(header);
                lines.push(line);
            }
        }
    } else {
        lines.push(line);
    }
    lines.join("\n") + "\n"
}

/// Every line of `key` taken out (LARP then uses its own default).
pub fn ini_remove(text: &str, key: &str) -> String {
    let lines: Vec<&str> = text.lines().filter(|l| !entry(l).is_some_and(|(k, _)| k == key)).collect();
    if lines.is_empty() {
        String::new()
    } else {
        lines.join("\n") + "\n"
    }
}

/// menu_style.ini as LARP's `settings::menu_values` reads it: every line with `=`, key and value
/// trimmed, no comments, no sections, empty keys or values skipped, the last line wins.
fn menu_entry(line: &str) -> Option<(&str, &str)> {
    line.split_once('=').map(|(k, v)| (k.trim(), v.trim()))
}

pub fn menu_get(text: &str, key: &str) -> Option<String> {
    text.lines().filter_map(menu_entry).filter(|(k, v)| !k.is_empty() && !v.is_empty()).rfind(|(k, _)| *k == key).map(|(_, v)| v.to_string())
}

/// `key = value` in place of the key's last line (the whole line: the menu file has no comments,
/// LARP writes it back as plain `key = value` lines), else at the end.
pub fn menu_set(text: &str, key: &str, value: &str) -> String {
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let line = format!("{key} = {value}");
    match lines.iter().rposition(|l| menu_entry(l).is_some_and(|(k, _)| k == key)) {
        Some(i) => lines[i] = line,
        None => lines.push(line),
    }
    lines.join("\n") + "\n"
}

pub fn menu_remove(text: &str, key: &str) -> String {
    join_lines(text.lines().filter(|l| !menu_entry(l).is_some_and(|(k, _)| k == key)).collect())
}

/// controls.ini as LARP's `mouse::parse_ini_text` reads it: the comment cut first (`;` or `#`
/// anywhere), `[` lines skipped, keys compared in lower case, empty keys or values skipped, the
/// last line wins.
fn controls_entry(line: &str) -> Option<(String, &str)> {
    let t = line.split([';', '#']).next().unwrap_or("").trim();
    if t.is_empty() || t.starts_with('[') {
        return None;
    }
    let (k, v) = t.split_once('=')?;
    Some((k.trim().trim_start_matches('\u{feff}').to_ascii_lowercase(), v.trim()))
}

pub fn controls_get(text: &str, key: &str) -> Option<String> {
    let key = key.to_ascii_lowercase();
    text.lines().filter_map(controls_entry).filter(|(k, v)| !k.is_empty() && !v.is_empty()).rfind(|(k, _)| *k == key).map(|(_, v)| v.to_string())
}

/// `key = value` in place of the key's last line whatever its case (its inline comment kept), else at the end.
pub fn controls_set(text: &str, key: &str, value: &str) -> String {
    let lk = key.to_ascii_lowercase();
    let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
    let line = format!("{key} = {value}");
    match lines.iter().rposition(|l| controls_entry(l).is_some_and(|(k, _)| k == lk)) {
        Some(i) => {
            let comment = lines[i].find([';', '#']).map(|at| lines[i][at..].trim_end().to_string());
            lines[i] = match comment {
                Some(c) => format!("{line} {c}"),
                None => line,
            };
        }
        None => lines.push(line),
    }
    lines.join("\n") + "\n"
}

pub fn controls_remove(text: &str, key: &str) -> String {
    let lk = key.to_ascii_lowercase();
    join_lines(text.lines().filter(|l| !controls_entry(l).is_some_and(|(k, _)| k == lk)).collect())
}

/// `key = value` as LARP's `upsert_ini_key` writes it (mouse.rs:993): the first line of the key (any
/// case) replaced whole, its other lines dropped; none: at the end (an empty file gets LARP's header).
fn controls_upsert(text: &str, key: &str, value: &str) -> String {
    let lk = key.to_ascii_lowercase();
    let mut out: Vec<String> = Vec::new();
    let mut done = false;
    for l in text.lines() {
        if controls_entry(l).is_some_and(|(k, _)| k == lk) {
            if !done {
                out.push(format!("{key} = {value}"));
                done = true;
            }
            continue;
        }
        out.push(l.to_string());
    }
    if !done {
        if out.is_empty() {
            out.push("# ShieldSix: mouse and keyboard controls (editable live via F10 -> Controls)".into());
        }
        out.push(format!("{key} = {value}"));
    }
    out.join("\n") + "\n"
}

/// Every controls.ini key (and alias) that binds a key or a mouse button: LARP's `binding_key_names`
/// (mouse.rs:1710, the CONTROLS table at :181 plus melee, confirm, cancel, pause and map).
const BIND_NAMES: &[&str] = &[
    "move_up", "moveup", "move_down", "movedown", "move_left", "moveleft", "move_right", "moveright", "sprint", "a", "jump", "x",
    "reload", "b", "enter_vehicle", "y", "interact", "weapon_wheel", "lb", "cover", "rb", "crouch", "ls", "look_behind", "rs", "focus",
    "menu", "start", "view", "back", "select", "dpad_up", "dpadup", "dpad_down", "dpaddown", "dpad_left", "dpadleft", "dpad_right",
    "dpadright", "shoot_key", "rt", "aim_key", "lt", "handbrake", "right_stick_mouse", "rightstickmouse", "walk", "horn", "radio_wheel",
    "headlights", "left_stick_drag", "right_stick_drag", "flight_throttle_up", "flightthrottleup", "flight_throttle_down",
    "flightthrottledown", "flight_yaw_left", "flightyawleft", "flight_yaw_right", "flightyawright", "flight_pitch_down",
    "flightpitchdown", "flight_pitch_up", "flightpitchup", "flight_roll_left", "flightrollleft", "flight_roll_right", "flightrollright",
    "flight_fire", "flightfire", "flight_gear", "flightgear", "melee", "confirm", "cancel", "pause", "map",
];

/// LARP's Classic PC layout (mouse.rs CLASSIC_PRESET, :1616-1672), in its order.
const CLASSIC_PRESET: &[(&str, &str)] = &[
    ("move_up", "W"), ("move_down", "S"), ("move_left", "A"), ("move_right", "D"), ("walk", "G"), ("sprint", "SPACE"), ("jump", "B"),
    ("crouch", "SHIFT"), ("reload", "CTRL"), ("enter_vehicle", "F, E"), ("interact", "none"), ("weapon_wheel", "TAB"),
    ("cover", "Q, MOUSE3"), ("look_behind", "C"), ("focus", "CAPSLOCK"), ("confirm", "ENTER"), ("cancel", "BACKSPACE"),
    ("view", "V, M"), ("menu", "ESC"), ("pause", "P"), ("map", "none"), ("dpad_up", "UP, T"), ("dpad_down", "DOWN"),
    ("dpad_left", "LEFT"), ("dpad_right", "RIGHT"), ("aim_key", "Z"), ("shoot_key", "X"), ("handbrake", "SPACE"),
    ("right_stick_mouse", "ALT"), ("horn", "G"), ("radio_wheel", "Q"), ("headlights", "H"), ("left_stick_drag", "MOUSE4"),
    ("right_stick_drag", "R, MOUSE5"), ("flight_throttle_up", "W, NUMADD"), ("flight_throttle_down", "S, NUMSUBTRACT"),
    ("flight_yaw_left", "A, NUM7"), ("flight_yaw_right", "D, NUM9"), ("flight_pitch_down", "NUM8, I"), ("flight_pitch_up", "NUM5, K"),
    ("flight_roll_left", "NUM4, J"), ("flight_roll_right", "NUM6, L"), ("flight_fire", "SPACE, NUM0"), ("flight_gear", "G"),
];

/// The controls.ini profile row.
const PROFILE_ID: &str = "controls:profile";

/// controls.ini after switching to `profile`, as F10 > Controles does (mouse.rs apply_profile_to,
/// :1856): a preset takes every binding line out (options such as sensitivity stay), Classic then
/// writes its layout; Custom only names the profile and keeps the keys as they are.
pub fn profile_text(text: &str, profile: &str) -> String {
    let mut t = text.to_string();
    if profile != "custom" {
        t = join_lines(t.lines().filter(|l| !controls_entry(l).is_some_and(|(k, _)| BIND_NAMES.contains(&k.as_str()))).collect());
        if profile == "classic" {
            for (k, v) in CLASSIC_PRESET {
                t = controls_upsert(&t, k, v);
            }
        }
    }
    controls_upsert(&t, "profile", profile)
}

/// A text as compared for Undo: the line ends aside.
fn same_text(a: &str, b: &str) -> bool {
    a.replace("\r\n", "\n").trim_end() == b.replace("\r\n", "\n").trim_end()
}

fn join_lines(lines: Vec<&str>) -> String {
    if lines.is_empty() {
        String::new()
    } else {
        lines.join("\n") + "\n"
    }
}

/// A key's value in a store's text, read as LARP reads that file.
fn get_in(store: &str, text: &str, key: &str) -> Option<String> {
    match store {
        "menu" => menu_get(text, key),
        "controls" => controls_get(text, key),
        _ => ini_get(text, key),
    }
}

fn set_in(store: &str, text: &str, key: &str, value: &str, section: Option<&str>) -> String {
    match store {
        "menu" => menu_set(text, key, value),
        "controls" => controls_set(text, key, value),
        _ => ini_set(text, key, value, section),
    }
}

fn remove_in(store: &str, text: &str, key: &str) -> String {
    match store {
        "menu" => menu_remove(text, key),
        "controls" => controls_remove(text, key),
        _ => ini_remove(text, key),
    }
}

fn read_ini(p: &Path) -> Option<(String, bool)> {
    std::fs::read(p).ok().map(|b| decode(&b))
}

fn read_state(ctx: &Ctx) -> Option<Map<String, Value>> {
    let t = std::fs::read_to_string(ctx.state()).ok()?;
    match serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()? {
        Value::Object(m) => Some(m),
        _ => None,
    }
}

/// The player's start variables in the kit's record (`choices.env`).
fn env_choices(state: Option<&Map<String, Value>>) -> BTreeMap<String, String> {
    state
        .and_then(|s| s.get("choices"))
        .and_then(|c| c.get("env"))
        .and_then(Value::as_object)
        .map(|m| m.iter().filter_map(|(k, v)| v.as_str().map(|v| (k.clone(), v.to_string()))).collect())
        .unwrap_or_default()
}

fn intro_choice(state: Option<&Map<String, Value>>) -> Option<String> {
    state.and_then(|s| s.get("choices")).and_then(|c| c.get("intro")).and_then(Value::as_str).map(str::to_string)
}

/// An option's value now, as [`status`] reads it (None: no line / not set).
fn current_value(ctx: &Ctx, o: &Opt, state: Option<&Map<String, Value>>) -> Option<String> {
    match o.store.as_deref() {
        Some("env") => env_choices(state).get(o.var()).cloned(),
        Some("intro") => intro_choice(state),
        _ => store_of_src(&o.src).and_then(|s| ctx.file_of(s).and_then(|p| read_ini(&p)).and_then(|(t, _)| get_in(s, &t, o.ini_key()))),
    }
}

// ------------------------------------------------------------------ the kit's tweak

/// The lines the kit's `desempenho` tweak writes in settings.ini (duke.ps1 `$Tweaks`, the one tweak
/// of kit::TWEAKS). duke.ps1 Test-TweakOn reads it as on when every line holds its value (numbers as
/// numbers, words without case), set by the kit or by hand.
const TWEAK_DESEMPENHO: &[(&str, &str)] = &[("upscaler_mode", "balanced"), ("object_detail_distance", "0.5")];

/// duke.ps1 Test-TweakValue: 0.5 and 0.50 are the same, `Balanced` and `balanced` too.
fn tweak_value(now: Option<&str>, want: &str) -> bool {
    let Some(v) = now.map(str::trim) else { return false };
    match (v.parse::<f64>(), want.parse::<f64>()) {
        (Ok(a), Ok(b)) => (a - b).abs() < 1e-6,
        _ => v.eq_ignore_ascii_case(want),
    }
}

/// The kit's `desempenho` tweak is on, as the kit reads it (from settings.ini, not its records).
pub fn tweak_on(settings_text: &str) -> bool {
    TWEAK_DESEMPENHO.iter().all(|(k, v)| tweak_value(ini_get(settings_text, k).as_deref(), v))
}

/// A kit choice this page writes while the kit does not hold it: one of the tweak's (it has its
/// rule and file in the overlay, data\larp-opcoes-ui.py KIT_FREE), free with the tweak off.
fn kit_free(o: &Opt) -> bool {
    o.access == "kit" && o.link.as_deref() == Some("tweak") && o.rule.is_some() && o.store.is_some()
}

/// Whether the kit holds its tweak in this LARP folder now (the kit there and its lines in settings.ini).
fn tweak_held(ctx: &Ctx, settings_text: Option<&str>) -> bool {
    ctx.larp.kit_found() && settings_text.is_some_and(tweak_on)
}

/// The upscaler modes LARP 1.3.0 takes for an upscaler (larp-game settings.rs:321-336): the render
/// scale is the same for DLSS, FSR and DittoSR (and the native build's XeSS, which reads the same
/// line), and does nothing with the title's own upscaler (`off`, look.rs `unused`). `default` (no
/// choice) is the layer's DLSS or FSR.
pub fn upscaler_modes(upscaler: Option<&str>) -> &'static [&'static str] {
    const ALL: &[&str] = &["native", "ultra quality", "quality", "balanced", "performance", "ultra performance"];
    match upscaler.map(str::trim) {
        Some(u) if u.eq_ignore_ascii_case("off") => &[],
        _ => ALL,
    }
}

/// The modes offered for the game started as `series_s`: a Series S leaves out native (render at the
/// output's size, where the title asserts; VODKA launcher main.ts:857-872, and the F10 of the native
/// build Z steps past it, mega menu.rs `hidden`, V20-01). A native already in the file stays as it is.
pub fn upscaler_modes_for(upscaler: Option<&str>, series_s: bool) -> Vec<&'static str> {
    upscaler_modes(upscaler).iter().copied().filter(|m| !(series_s && *m == "native")).collect()
}

// ------------------------------------------------------------------ history

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rec {
    /// The value before the launcher's last change (None: no line / not set).
    pub previous: Option<String>,
    pub written: Option<String>,
    pub at: String,
    /// A profile switch rewrites every binding: the whole controls.ini before it (Undo puts it
    /// back) and after it (Undo only while the file is still that).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before_text: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after_text: Option<String>,
}

impl Rec {
    fn new(previous: Option<String>, written: Option<String>, at: &str) -> Rec {
        Rec { previous, written, at: at.to_string(), before_text: None, after_text: None }
    }
    /// Undo can run: the value is still the one the launcher wrote (and, for a profile switch, the
    /// whole file too).
    fn still(&self, current: &Option<String>, file_text: Option<&str>) -> bool {
        &self.written == current && self.after_text.as_deref().is_none_or(|a| file_text.is_some_and(|t| same_text(a, t)))
    }
}

type History = BTreeMap<String, BTreeMap<String, Rec>>;

fn root_key(ctx: &Ctx) -> String {
    ctx.larp.root.to_string_lossy().to_lowercase()
}

fn load_history(ctx: &Ctx) -> History {
    std::fs::read_to_string(ctx.history_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn backup(ctx: &Ctx, file: &Path) -> Result<(), String> {
    if !file.is_file() {
        return Ok(());
    }
    let dir = ctx.backups();
    std::fs::create_dir_all(&dir).map_err(|e| format!("não consegui criar {}: {e}", dir.display()))?;
    let name = file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S%.3f").to_string().replace('.', "-");
    let to = dir.join(format!("{name}.{stamp}.bak"));
    std::fs::copy(file, &to).map_err(|e| format!("não consegui guardar a cópia de {}: {e}", file.display()))?;
    // the oldest past KEEP_BACKUPS of this file go
    let mut olds: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|f| f.to_string_lossy().starts_with(&format!("{name}.")))).collect())
        .unwrap_or_default();
    olds.sort();
    while olds.len() > KEEP_BACKUPS {
        let _ = std::fs::remove_file(olds.remove(0));
    }
    Ok(())
}

// ------------------------------------------------------------------ changes

#[derive(Clone, Debug, PartialEq)]
pub enum Op {
    Set(String),
    /// LARP's own default.
    Default,
    /// The value before the launcher's last change.
    Previous,
}

/// Why a write cannot happen now (None: it can).
pub fn refuse_now(running: bool, kit_busy: bool) -> Option<String> {
    if running {
        return Some("Feche o jogo antes de mudar opções do jogo: o jogo está aberto e regravaria os arquivos.".into());
    }
    if kit_busy {
        return Some("Uma ação do kit está rodando: espere terminar para mudar opções do jogo.".into());
    }
    None
}

/// Applies the changes: each checked first (all or nothing), each file backed up and written once.
/// settings.ini exactly as the build writes it when there is none (larp-hle settings/file.rs
/// `default_text`, dumped from the build's own table): every key at `default`, which changes
/// nothing. Written before the first game so every option can be edited at once.
pub const DEFAULT_SETTINGS_INI: &str = include_str!("default_settings.ini");

/// Writes the build's default settings.ini when the folder has none yet (never over one), and, as
/// the build does on a fresh start, asks its in-game advisor to offer itself (menu_style.ini
/// `recommend_prompt = ask`, only when that key is not there). True when it wrote the file.
pub fn ensure_default_settings(larp: &Larp) -> Result<bool, String> {
    let dir = larp.root.join("data").join(TITLE_ID);
    let settings = dir.join("settings.ini");
    if settings.exists() || !larp.bin().is_dir() {
        return Ok(false);
    }
    std::fs::create_dir_all(&dir).map_err(|e| format!("Não deu para criar a pasta de dados do jogo: {e}"))?;
    let tmp = dir.join("settings.ini.new");
    std::fs::write(&tmp, DEFAULT_SETTINGS_INI).map_err(|e| format!("Não deu para criar o settings.ini padrão: {e}"))?;
    std::fs::rename(&tmp, &settings).map_err(|e| format!("Não deu para criar o settings.ini padrão: {e}"))?;
    let menu = dir.join("menu_style.ini");
    let text = read_ini(&menu).map(|(t, _)| t).unwrap_or_default();
    if menu_get(&text, "recommend_prompt").is_none() {
        let _ = std::fs::write(&menu, menu_set(&text, "recommend_prompt", "ask"));
    }
    Ok(true)
}

pub fn apply(ctx: &Ctx, changes: &[(String, Op)]) -> Result<usize, String> {
    ensure_default_settings(&ctx.larp)?;
    let mut hist = load_history(ctx);
    let rk = root_key(ctx);
    let state = read_state(ctx);
    // 1. check and resolve each change to (option, new value: None = default, whole file to put
    //    back: a profile switch's Undo)
    let mut plan: Vec<(&'static Opt, Option<String>, Option<String>)> = Vec::new();
    let native = changes.iter().any(|(id, _)| find(id).is_some_and(|o| o.native)) && ctx.is_native();
    let tokens = if changes.iter().any(|(id, _)| find(id).is_some_and(|o| !o.builds.is_empty() || o.rule.as_ref().is_some_and(|r| !r.only.is_empty() || !r.labels.is_empty()))) { ctx.build_tokens() } else { Vec::new() };
    let settings_text = read_ini(&ctx.settings()).map(|(t, _)| t);
    for (id, op) in changes {
        let o = find(id).ok_or_else(|| format!("Opção desconhecida: {id}"))?;
        if o.access != "write" && !kit_free(o) {
            return Err(format!("{id} não é mudada por esta tela (é do perfil, do kit ou só informativa)."));
        }
        // a kit choice: only while the kit's tweak is off (on, it is the kit's: Tecnologias)
        if kit_free(o) && tweak_held(ctx, settings_text.as_deref()) {
            return Err(format!("{id} é do tweak desempenho do kit, que está ligado: desligue em Tecnologias para escolher aqui."));
        }
        // the upscaler's mode: only the modes LARP takes for the upscaler in settings.ini
        if o.key == "upscaler_mode" {
            if let Op::Set(v) = op {
                let up = settings_text.as_deref().and_then(|t| ini_get(t, "upscaler"));
                if !upscaler_modes(up.as_deref()).contains(&v.trim()) {
                    return Err(format!("{id}: {} não vale com o upscaler {} (o LARP só usa o modo com DLSS, FSR, DittoSR ou XeSS).", v.trim(), up.as_deref().unwrap_or("padrão")));
                }
                if !upscaler_modes_for(up.as_deref(), ctx.series_s()).contains(&v.trim()) {
                    return Err(format!("{id}: native não vale no Series S (o jogo trava renderizando no tamanho da saída); escolha quality ou abaixo, ou troque o console para Series X."));
                }
            }
        }
        // the kit's native build only: taking one out (Default) stays allowed, to clean up
        if o.native && !native && *op != Op::Default {
            return Err(format!("{id} só existe na build nativa do kit (XeSS), que não está instalada: a versão oficial 1.3.0 não lê esta variável."));
        }
        // read only by some builds (rc.4, native D or E): the same, taking it out stays allowed
        if !o.fits(&tokens) && *op != Op::Default {
            if o.not_builds.iter().any(|b| tokens.contains(b)) {
                return Err(format!("{id}: o jogo instalado não lê esta variável (a base nova do motor não usa mais)."));
            }
            return Err(format!("{id} só é lida por {}: o jogo instalado não lê esta variável.", builds_text(&o.builds)));
        }
        // one value of the list read only by some builds (the resolutions and the 20 fps of build Z)
        if let (Op::Set(v), Some(r)) = (op, o.rule.as_ref()) {
            if let Some(b) = r.only.get(v.trim()).filter(|_| !r.value_fits(v.trim(), &tokens)) {
                return Err(format!("{id} = {} só é lido por {}: o jogo instalado não lê este valor.", v.trim(), builds_text(b)));
            }
        }
        let store = o.store.as_deref().unwrap_or("");
        let mut restore = None;
        let new = match op {
            // a label (gamma "2.40") goes in as written only on a build that reads it, else as its step;
            // Previous below keeps putting back what the file had
            Op::Set(v) => Some(validate(o, o.rule.as_ref().map_or(v.as_str(), |r| r.written_value(v.trim(), &tokens)))?),
            // LARP's own profile is Classic PC: restoring it writes that layout, as F10 does
            Op::Default if o.id == PROFILE_ID => Some("classic".to_string()),
            Op::Default => None,
            Op::Previous => {
                let rec = hist.get(&rk).and_then(|h| h.get(id)).ok_or_else(|| format!("{id}: nada para desfazer."))?;
                // only while the value is still the one the launcher wrote (the screen may be older
                // than a change made since in the F10 menu or by hand, which Undo must not lose)
                let file_text = store_of_src(&o.src).and_then(|s| ctx.file_of(s)).and_then(|p| read_ini(&p)).map(|(t, _)| t);
                if !rec.still(&current_value(ctx, o, state.as_ref()), file_text.as_deref()) {
                    return Err(format!("{id}: o valor mudou depois da última mudança do launcher (no jogo ou à mão); nada foi desfeito."));
                }
                restore = rec.before_text.clone();
                match &rec.previous {
                    // a start variable goes back only if it still passes the white list
                    Some(v) if store == "env" || store == "intro" => Some(validate(o, v)?),
                    Some(v) => Some(v.clone()),
                    None => None,
                }
            }
        };
        match store {
            "settings" | "menu" if !ctx.settings().is_file() => {
                return Err("Não deu para preparar as opções do jogo nesta pasta. Escolha a pasta de novo em Sobre.".into())
            }
            "env" | "intro" if state.is_none() => return Err("As opções de abertura ficam nos registros do kit (Backups\\state.json): instale o kit (Kit > Instalar) primeiro.".into()),
            "env" if !ctx.larp.medir_ps1().is_file() => return Err("Falta a parte do kit que aplica as opções de abertura: reinstale o kit.".into()),
            _ => {}
        }
        plan.push((o, new, restore));
    }
    // 2. ini files: one read, one backup, one write each
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
    let mut recs: Vec<(String, Rec)> = Vec::new();
    type Edit<'a> = (&'a Opt, Option<String>, Option<String>);
    let mut by_file: BTreeMap<PathBuf, Vec<Edit<'_>>> = BTreeMap::new();
    let mut state_edits: Vec<(&Opt, Option<String>)> = Vec::new();
    for (o, new, restore) in &plan {
        match o.store.as_deref() {
            Some("env") | Some("intro") => state_edits.push((o, new.clone())),
            Some(s) => by_file.entry(ctx.file_of(s).ok_or("arquivo desconhecido")?).or_default().push((o, new.clone(), restore.clone())),
            None => return Err(format!("{}: sem arquivo", o.id)),
        }
    }
    for (file, edits) in &mut by_file {
        // a profile switch rewrites every binding: it goes last, so a key set in the same batch
        // (a group's "Restaurar padrão") does not undo the layout it wrote
        edits.sort_by_key(|(o, _, _)| o.id == PROFILE_ID);
        let (mut text, crlf) = read_ini(file).unwrap_or_default();
        let before = text.clone();
        for (o, new, restore) in edits.iter() {
            let key = o.ini_key();
            let store = o.store.as_deref().unwrap_or("");
            let prev = get_in(store, &text, key);
            let settings = store == "settings";
            if o.id == PROFILE_ID && (new.is_some() || restore.is_some()) {
                let was = text.clone();
                text = match (restore, new) {
                    // Undo of a switch: the whole file as it was before it
                    (Some(t), _) => t.clone(),
                    (None, Some(p)) => profile_text(&text, p),
                    (None, None) => controls_remove(&text, key),
                };
                let mut rec = Rec::new(prev, get_in(store, &text, key), &now);
                if !same_text(&was, &text) {
                    rec.before_text = Some(was);
                    rec.after_text = Some(text.clone());
                    recs.push((o.id.clone(), rec));
                }
                continue;
            }
            text = match new {
                Some(v) => set_in(store, &text, key, v, if settings { o.section_ini.as_deref() } else { None }),
                // settings.ini's own way to leave the title's value: `default` (LARP writes it so)
                None if settings && prev.is_some() => ini_set(&text, key, "default", None),
                None => remove_in(store, &text, key),
            };
            let written = get_in(store, &text, key);
            if prev != written {
                recs.push((o.id.clone(), Rec::new(prev, written, &now)));
            }
        }
        if text != before {
            backup(ctx, file)?;
            let out = if crlf { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text };
            crate::prefs::write_atomic(file, out.as_bytes())?;
        }
    }
    // 2b. XeSS frame generation chosen here, not by a profile: the native XeSS-FG refuses to run with the
    //     MFG Unlocker or Streamline on, so menu_style.ini gets the two lines a profile would write
    if plan.iter().any(|(o, new, _)| o.key == "frame_generator" && new.as_deref().is_some_and(|v| v.trim().eq_ignore_ascii_case("xess"))) {
        xess_fg_menu(ctx, &now, &mut recs)?;
    }
    // 2c. back to DLSS frame generation: the two menu lines XeSS wrote go back to what they were (the
    //     profile's), so the player is not stuck with DLSS-G off until a profile is applied again
    if plan.iter().any(|(o, new, _)| o.key == "frame_generator" && new.as_deref().is_some_and(|v| v.trim().eq_ignore_ascii_case("dlss"))) {
        fg_menu_back(ctx, hist.get(&rk), &now, &mut recs)?;
        // 2d. DLSS frame generation always goes through Streamline (lighter than the NGX path, which
        //     copies the picture and presents twice on the graphics queue); a profile that wrote ngx
        //     before does not keep it. With the DLSS INT8 package the MFG Unlocker stays off too.
        let int8_now = plan.iter().any(|(o, new, _)| o.var() == "LARP_DLSS_INT8_FG" && new.as_deref() == Some("1"))
            || read_state(ctx)
                .and_then(|st| st.get("choices")?.get("env")?.get("LARP_DLSS_INT8_FG")?.as_str().map(|v| v.trim() == "1"))
                .unwrap_or(false);
        dlss_fg_menu(ctx, int8_now, &now, &mut recs)?;
    }
    // 3. the kit's record: read again, change choices.env / choices.intro only, written whole
    if !state_edits.is_empty() {
        let mut st = read_state(ctx).ok_or("Backups\\state.json sumiu")?;
        let choices = st.entry("choices").or_insert_with(|| Value::Object(Map::new()));
        if !choices.is_object() {
            *choices = Value::Object(Map::new());
        }
        let cm = choices.as_object_mut().ok_or("choices")?;
        for (o, new) in &state_edits {
            let (prev, written) = if o.store.as_deref() == Some("intro") {
                let prev = cm.get("intro").and_then(Value::as_str).map(str::to_string);
                match new {
                    Some(v) if v == "1" => cm.insert("intro".into(), Value::String("1".into())),
                    _ => cm.remove("intro"),
                };
                (prev, new.clone().filter(|v| v == "1"))
            } else {
                let env = cm.entry("env").or_insert_with(|| Value::Object(Map::new()));
                if !env.is_object() {
                    *env = Value::Object(Map::new());
                }
                let em = env.as_object_mut().ok_or("env")?;
                let prev = em.get(o.var()).and_then(Value::as_str).map(str::to_string);
                match new {
                    Some(v) => em.insert(o.var().to_string(), Value::String(v.clone())),
                    None => em.remove(o.var()),
                };
                if em.is_empty() {
                    cm.remove("env");
                }
                (prev, new.clone())
            };
            if prev != written {
                recs.push((o.id.clone(), Rec::new(prev, written, &now)));
            }
        }
        let st_path = ctx.state();
        backup(ctx, &st_path)?;
        let text = serde_json::to_string_pretty(&Value::Object(st)).map_err(|e| e.to_string())?;
        crate::prefs::write_atomic(&st_path, text.as_bytes())?;
    }
    // 4. the history: the value each changed key had before
    let n = recs.len();
    if n > 0 {
        let h = hist.entry(rk).or_default();
        for (id, r) in recs {
            h.insert(id, r);
        }
        std::fs::create_dir_all(&ctx.store).map_err(|e| e.to_string())?;
        crate::prefs::write_atomic(&ctx.history_path(), serde_json::to_string_pretty(&hist).map_err(|e| e.to_string())?.as_bytes())?;
    }
    Ok(n)
}

/// menu_style.ini with `mfg_unlocker = 0` and `fg_backend = ngx` (profiles 7 and 8 write the same):
/// without them an MFG Unlocker or Streamline in bin\ is taken up and the native XeSS-FG does not start.
fn xess_fg_menu(ctx: &Ctx, now: &str, recs: &mut Vec<(String, Rec)>) -> Result<(), String> {
    let file = ctx.menu();
    let (mut text, crlf) = read_ini(&file).unwrap_or_default();
    let before = text.clone();
    for (key, val) in [("mfg_unlocker", "0"), ("fg_backend", "ngx")] {
        let prev = menu_get(&text, key);
        if prev.as_deref().map(str::trim) != Some(val) {
            text = menu_set(&text, key, val);
            recs.push((format!("menu:{key}"), Rec::new(prev, Some(val.to_string()), now)));
        }
    }
    if text != before {
        backup(ctx, &file)?;
        let out = if crlf { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text };
        crate::prefs::write_atomic(&file, out.as_bytes())?;
    }
    Ok(())
}

/// menu_style.ini for DLSS frame generation: `fg_backend = streamline` (the engine falls back to its own
/// present when Streamline cannot start) and, with the DLSS INT8 package, `mfg_unlocker = 0` (the
/// package and the Unlocker do not run together).
fn dlss_fg_menu(ctx: &Ctx, int8: bool, now: &str, recs: &mut Vec<(String, Rec)>) -> Result<(), String> {
    let file = ctx.menu();
    let (mut text, crlf) = read_ini(&file).unwrap_or_default();
    let before = text.clone();
    let lines: &[(&str, &str)] = if int8 { &[("fg_backend", "streamline"), ("mfg_unlocker", "0")] } else { &[("fg_backend", "streamline")] };
    for &(key, val) in lines {
        let prev = menu_get(&text, key);
        if prev.as_deref().map(str::trim) != Some(val) {
            text = menu_set(&text, key, val);
            recs.push((format!("menu:{key}"), Rec::new(prev, Some(val.to_string()), now)));
        }
    }
    if text != before {
        backup(ctx, &file)?;
        let out = if crlf { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text };
        crate::prefs::write_atomic(&file, out.as_bytes())?;
    }
    Ok(())
}

/// The inverse of [`xess_fg_menu`]: each of the two lines still holding what it wrote (and only then)
/// gets the value it had before, from the history (None: the line goes out). A line changed since, by
/// hand, in F10 or by a profile, stays as it is.
fn fg_menu_back(ctx: &Ctx, mine: Option<&BTreeMap<String, Rec>>, now: &str, recs: &mut Vec<(String, Rec)>) -> Result<(), String> {
    let Some(mine) = mine else { return Ok(()) };
    let file = ctx.menu();
    let Some((mut text, crlf)) = read_ini(&file) else { return Ok(()) };
    let before = text.clone();
    for (key, xv) in [("mfg_unlocker", "0"), ("fg_backend", "ngx")] {
        let id = format!("menu:{key}");
        let Some(rec) = mine.get(&id) else { continue };
        let cur = menu_get(&text, key);
        if rec.written.as_deref() != Some(xv) || cur.as_deref().map(str::trim) != Some(xv) || rec.previous.as_deref().map(str::trim) == Some(xv) {
            continue;
        }
        text = match &rec.previous {
            Some(v) => menu_set(&text, key, v),
            None => menu_remove(&text, key),
        };
        recs.push((id, Rec::new(cur, rec.previous.clone(), now)));
    }
    if text != before {
        backup(ctx, &file)?;
        let out = if crlf { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text };
        crate::prefs::write_atomic(&file, out.as_bytes())?;
    }
    Ok(())
}

/// The player's upscaler and frame generation lines (settings.ini) and the two menu switches
/// (menu_style.ini), read before a repair re-runs the kit's profile.
pub struct FgKeep {
    settings: Vec<(&'static str, String)>,
    menu: Vec<(&'static str, String)>,
}

const FG_SETTINGS: [&str; 3] = ["upscaler", "frame_generator", "frame_generation"];
const FG_MENU: [&str; 2] = ["fg_backend", "mfg_unlocker"];

pub fn fg_keep(ctx: &Ctx) -> FgKeep {
    let s = read_ini(&ctx.settings()).map(|(t, _)| t).unwrap_or_default();
    let m = read_ini(&ctx.menu()).map(|(t, _)| t).unwrap_or_default();
    FgKeep {
        settings: FG_SETTINGS.iter().filter_map(|k| ini_get(&s, k).map(|v| (*k, v))).collect(),
        menu: FG_MENU.iter().filter_map(|k| menu_get(&m, k).map(|v| (*k, v))).collect(),
    }
}

/// After a repair re-ran the kit's profile: the lines the player had go back (a repair puts files
/// back, it does not change the player's upscaler or frame generation).
pub fn fg_put_back(ctx: &Ctx, keep: &FgKeep) -> Result<(), String> {
    for (file, lines, is_menu) in [(ctx.settings(), &keep.settings, false), (ctx.menu(), &keep.menu, true)] {
        if lines.is_empty() {
            continue;
        }
        let Some((mut text, crlf)) = read_ini(&file) else { continue };
        let before = text.clone();
        for (k, v) in lines.iter() {
            let now = if is_menu { menu_get(&text, k) } else { ini_get(&text, k) };
            if now.as_deref() != Some(v.as_str()) {
                text = if is_menu { menu_set(&text, k, v) } else { ini_set(&text, k, v, None) };
            }
        }
        if text != before {
            let out = if crlf { text.replace("\r\n", "\n").replace('\n', "\r\n") } else { text };
            crate::prefs::write_atomic(&file, out.as_bytes())?;
        }
    }
    Ok(())
}

/// The frame generation technologies the Options screen offers (one control, many keys).
pub const FG_TECHS: [&str; 5] = ["off", "dlss", "dlss-int8", "fsr", "xess"];

/// One choice of "Geração de quadros" (technology + multiplier) as the batch [`apply`] takes: the
/// generator, the multiplier (capped by what the technology makes: FSR 2x, XeSS 4x, DLSS INT8 2x,
/// DLSS 6x), the two DLSS INT8 start variables and Reflex on when DLSS generates with it off.
/// `cur` reads the value an option has now (None: no choice). Off keeps the generator.
pub fn fg_changes(tech: &str, mult: Option<&str>, cur: &dyn Fn(&str) -> Option<String>) -> Result<Vec<(String, Op)>, String> {
    let t = tech.trim().to_ascii_lowercase();
    let max = match t.as_str() {
        "off" => 0,
        // the DLSS INT8 package generates one frame per game frame (2x), like FSR
        "fsr" | "dlss-int8" => 2,
        "xess" => 4,
        "dlss" => 6,
        _ => return Err(format!("Geração de quadros desconhecida: {t}.")),
    };
    let set = |id: &str, v: &str| (id.to_string(), Op::Set(v.to_string()));
    let now = |id: &str| cur(id).map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty() && v != "default");
    let mut out = Vec::new();
    if max == 0 {
        out.push(set("settings:frame_generation", "off"));
    } else {
        let want = match mult.map(|m| m.trim().trim_end_matches(['x', 'X'])) {
            None | Some("") => 2,
            Some(m) => m.parse::<u32>().map_err(|_| format!("Multiplicador desconhecido: {m}."))?,
        };
        let n = want.clamp(2, max);
        out.push(set("settings:frame_generator", if t == "dlss-int8" { "dlss" } else { &t }));
        out.push(set("settings:frame_generation", &format!("{n}x")));
    }
    if t == "dlss-int8" {
        if now("env:LARP_DLSS_INT8").as_deref() != Some("auto-int8") {
            out.push(set("env:LARP_DLSS_INT8", "auto-int8"));
        }
        if now("env:LARP_DLSS_INT8_FG").as_deref() != Some("1") {
            out.push(set("env:LARP_DLSS_INT8_FG", "1"));
        }
    } else if now("env:LARP_DLSS_INT8_FG").is_some() {
        out.push(("env:LARP_DLSS_INT8_FG".to_string(), Op::Default));
    }
    // DLSS-G does not run with Reflex off: turned on in the same batch
    if (t == "dlss" || t == "dlss-int8") && now("settings:reflex").as_deref() == Some("off") {
        out.push(set("settings:reflex", "on"));
    }
    Ok(out)
}

// ------------------------------------------------------------------ status

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Txt {
    pub pt: String,
    pub en: String,
}

fn txt(pt: String, en: String) -> Txt {
    Txt { pt, en }
}

#[derive(Serialize, Clone, Debug)]
pub struct Val {
    /// The value now (None: not in the file / not set: LARP's default).
    pub current: Option<String>,
    /// Differs from LARP's default (a line other than `default`, or a variable set).
    pub modified: bool,
    /// Undo available (the launcher's last change is still the value now).
    pub undo: bool,
    /// The value Undo puts back (None: no line / not set).
    pub undo_value: Option<String>,
    /// With no choice of the player: the value the launcher passes by itself on the next start
    /// ([`auto_env`]: the system heap with little RAM, the folded mesh shaders on NVIDIA, XeSS-FG's
    /// interface in fallback). None: nothing automatic, LARP's default holds.
    pub auto_value: Option<String>,
}

#[derive(Serialize, Clone, Debug)]
pub struct Status {
    pub larp_dir: String,
    /// data\7952987A\settings.ini exists (LARP ran here at least once).
    pub larp_ran: bool,
    /// The kit's record exists (start variables can be kept).
    pub kit_state: bool,
    /// The kit's medir.ps1 exists (start variables can be applied).
    pub medir: bool,
    pub running: bool,
    pub kit_busy: bool,
    /// The kit's native build is in bin\larp.exe: its own XeSS variables are shown and written.
    pub native: bool,
    /// What bin\larp.exe is for the options gated by build (`rc4` and the native stages it is made of): those whose `builds`
    /// names none of these are not shown.
    pub builds: Vec<String>,
    /// The game starts as a Series S: upscaler_mode native is not offered (V20-01).
    pub series_s: bool,
    /// The card's maker ("nvidia", "amd", "intel", "other"; "" unknown): the screen marks options of
    /// another maker's card (DLSS and Reflex on AMD, Anti-Lag 2 off AMD).
    pub gpu_vendor: String,
    /// The kit's `desempenho` tweak holds its lines in settings.ini: its choices (upscaler_mode) are
    /// the kit's; off, this page writes them.
    pub tweak_on: bool,
    pub files: BTreeMap<String, String>,
    pub values: BTreeMap<String, Val>,
    /// The start variables the next Jogar passes (LARP_X=V).
    pub env_active: Vec<String>,
    /// Precedence notes of this moment, per option.
    pub notes: BTreeMap<String, Txt>,
    /// The file rows the automatic adjustment holds now (autotune.rs), row id to its value: the
    /// screen shows them as automatic, not as a choice.
    pub tuned: BTreeMap<String, String>,
    pub backups_dir: String,
}

/// The builds an option is read by, for a refusal ("LARP v1.3.1-rc.4 ou a build nativa E do kit (ou
/// uma etapa feita sobre ela)"). A stage token reads as that native stage and every one made on it
/// ([`crate::build_id::option_tokens`]), whatever its letter.
fn builds_text(builds: &[String]) -> String {
    let names: Vec<String> = builds
        .iter()
        .map(|b| match b.as_str() {
            "rc4" => "LARP v1.3.1-rc.4 ou v1.3.1".to_string(),
            stage => format!("a build nativa {stage} do kit (ou uma etapa feita sobre ela)"),
        })
        .collect();
    names.join(" ou ")
}

fn larp_names(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let b = s.as_bytes();
    let mut i = 0;
    while let Some(at) = s[i..].find("LARP_").map(|a| a + i) {
        let mut j = at + 5;
        while j < b.len() && (b[j].is_ascii_uppercase() || b[j].is_ascii_digit() || b[j] == b'_') {
            j += 1;
        }
        out.push(s[at..j].to_string());
        i = j;
    }
    out
}

pub fn status(ctx: &Ctx, running: bool, kit_busy: bool) -> Status {
    let state = read_state(ctx);
    let env = env_choices(state.as_ref());
    let hist = load_history(ctx);
    let mine = hist.get(&root_key(ctx));
    let mut files = BTreeMap::new();
    let texts: BTreeMap<&str, String> = ["settings", "menu", "controls", "options"]
        .into_iter()
        .filter_map(|s| {
            let p = ctx.file_of(s)?;
            let t = read_ini(&p)?.0;
            files.insert(s.to_string(), p.to_string_lossy().into_owned());
            Some((s, t))
        })
        .collect();
    let mut values = BTreeMap::new();
    for o in all() {
        let current = match o.store.as_deref() {
            Some("env") => env.get(o.var()).cloned(),
            Some("intro") => intro_choice(state.as_ref()),
            _ => store_of_src(&o.src).and_then(|s| texts.get(s).and_then(|t| get_in(s, t, o.ini_key()))),
        };
        if current.is_none() && o.access != "write" && store_of_src(&o.src).is_none() {
            continue;
        }
        // the profile's own default is Classic PC (a `profile = classic` line is LARP's default)
        let modified = current.as_deref().is_some_and(|v| !v.is_empty() && v != "default" && !(o.id == PROFILE_ID && v.eq_ignore_ascii_case("classic")));
        let file_text = store_of_src(&o.src).and_then(|s| texts.get(s)).map(String::as_str);
        let rec = mine.and_then(|h| h.get(&o.id)).filter(|r| r.still(&current, file_text));
        values.insert(o.id.clone(), Val { current, modified, undo: rec.is_some(), undo_value: rec.and_then(|r| r.previous.clone()), auto_value: None });
    }
    // what the start passes by itself where the player chose nothing (the same rule as start_env)
    for (k, v) in auto_env(ctx, &launch_env(ctx)) {
        if let Some(val) = all().iter().find(|o| o.store.as_deref() == Some("env") && o.var() == k).and_then(|o| values.get_mut(&o.id)) {
            if val.current.is_none() {
                val.auto_value = Some(v);
            }
        }
    }
    // precedence the screen must not hide
    let mut notes = BTreeMap::new();
    for o in all() {
        if matches!(o.src.as_str(), "settings.ini" | "menu_style.ini") && o.store.as_deref() != Some("env") {
            // the output size: LARP_NATIVE_OUTPUT, then LARP_NATIVE_SIZE, then LARP_RESOLUTION (larp-hle settings.rs:239-245)
            let names = if o.id == "settings:resolution" {
                ["LARP_NATIVE_OUTPUT", "LARP_NATIVE_SIZE", "LARP_RESOLUTION"].map(String::from).to_vec()
            } else {
                o.env.as_deref().map(larp_names).unwrap_or_default()
            };
            if let Some(n) = names.into_iter().find(|n| env.contains_key(n)) {
                notes.insert(o.id.clone(), txt(
                    format!("Uma opção de abertura ({}) vale no lugar desta linha e da do F10.", env[&n]),
                    format!("A start option ({}) takes the place of this row and the F10 one.", env[&n]),
                ));
            }
        }
        if o.store.as_deref() == Some("env") {
            // controls.ini wins over its variable (mouse.rs)
            if let Some(c) = all().iter().find(|c| c.src == "controls.ini" && c.env.as_deref().is_some_and(|e| larp_names(e).iter().any(|n| n == o.var()))) {
                if let Some(v) = texts.get("controls").and_then(|t| controls_get(t, c.ini_key())) {
                    notes.insert(o.id.clone(), txt(
                        format!("O arquivo de controles já fixa {v} aqui, e isso vale no lugar desta opção (aba Mouse e teclado, {}).", c.ini_key()),
                        format!("The controls file already sets {v} here, and that takes the place of this option (Mouse and keyboard tab, {}).", c.ini_key()),
                    ));
                }
            }
        }
    }
    if intro_choice(state.as_ref()).as_deref() == Some("1") && !env.is_empty() {
        notes.insert("launch:-Intro".into(), txt(
            "Com opções de abertura ativas o jogo sempre pula a intro.".into(),
            "With start options set the game always skips the intro.".into(),
        ));
    }
    if let (Some(sb), Some(_)) = (texts.get("options").and_then(|t| ini_get(t, "stream_budget")), texts.get("menu").and_then(|t| menu_get(t, "stream_budget"))) {
        if sb != "default" {
            notes.insert("menu:stream_budget".into(), txt(
                format!("A memória de streaming do launcher ({sb}) vale no lugar desta linha do F10."),
                format!("The launcher's streaming memory ({sb}) takes the place of this F10 row."),
            ));
        }
    }
    // the one-time clean-up of an old stream number (migrate_stream_budget): said beside the row while
    // the line stays at the default
    if let Some(m) = read_stream_migration(ctx).filter(|m| m.options_from.is_some() || m.menu_from.is_some()) {
        let now_default = texts.get("options").and_then(|t| ini_get(t, "stream_budget")).is_none_or(|v| v.trim().eq_ignore_ascii_case("default"))
            && texts.get("menu").and_then(|t| menu_get(t, "stream_budget")).is_none_or(|v| v.trim().is_empty() || v.trim().eq_ignore_ascii_case("default"));
        if now_default {
            let n = m.options_from.or(m.menu_from).unwrap_or_default();
            notes.entry("options:stream_budget".into()).or_insert_with(|| stream_migration_note(&n));
        }
    }
    let native = ctx.is_native();
    let builds = ctx.build_tokens();
    let env_active = launch_env_with(ctx, native, &builds).into_iter().map(|(k, v)| format!("{k}={v}")).collect();
    Status {
        larp_dir: ctx.larp.root.to_string_lossy().into_owned(),
        larp_ran: ctx.settings().is_file(),
        kit_state: state.is_some(),
        medir: ctx.larp.medir_ps1().is_file(),
        running,
        kit_busy,
        native,
        builds,
        series_s: ctx.series_s(),
        gpu_vendor: ctx.gpu_vendor().to_string(),
        tweak_on: tweak_held(ctx, texts.get("settings").map(String::as_str)),
        files,
        values,
        env_active,
        notes,
        tuned: crate::autotune::file_values(ctx).into_iter().collect(),
        backups_dir: ctx.backups().to_string_lossy().into_owned(),
    }
}

// ------------------------------------------------------------------ starting the game

/// The start variables to pass: each still in the catalog and its white list (others dropped);
/// the native build's own only while it is installed (LARP 1.3.0 does not read them).
pub fn launch_env(ctx: &Ctx) -> Vec<(String, String)> {
    let state = read_state(ctx);
    let choices = env_choices(state.as_ref());
    let native = choices.keys().any(|k| all().iter().any(|o| o.native && o.var() == k)) && ctx.is_native();
    // the tokens are also what decides LARP_STACKS_AT_KILL (stacks_at_kill_default)
    let tokens = ctx.build_tokens();
    let settings = read_ini(&ctx.settings()).map(|(t, _)| t).unwrap_or_default();
    int8_fg_gate(stacks_at_kill_default(launch_env_of(choices, native, &tokens), &tokens), &settings)
}

/// `LARP_DLSS_INT8_FG=1` only while the game's own frame generation is DLSS and on (settings.ini
/// `frame_generator = dlss`, `frame_generation` 2x and up), as SHADDER v10 passes it
/// (shadder-launcher Program.cs:2908-2913): kept after the player moved to FSR or XeSS, or turned
/// frame generation off, the INT8 package would make frames beside another generator, or alone.
/// The choice itself stays recorded: back on DLSS, it goes again.
fn int8_fg_gate(mut env: Vec<(String, String)>, settings_text: &str) -> Vec<(String, String)> {
    let get = |k: &str| ini_get(settings_text, k).map(|v| v.trim().to_ascii_lowercase());
    let dlss = get("frame_generator").as_deref() == Some("dlss");
    let on = get("frame_generation").is_some_and(|v| matches!(v.as_str(), "2x" | "3x" | "4x" | "5x" | "6x"));
    if !(dlss && on) {
        env.retain(|(k, v)| !(k == "LARP_DLSS_INT8_FG" && v.trim() != "0"));
    }
    env
}

/// `LARP_STACKS_AT_KILL=1` with the start variables, on a build that keeps it out of the warm cache's
/// identity (LARP v1.3.1-rc.4 and v1.3.1, and the native builds on them: pipeline/manifest.rs
/// RUNTIME_ONLY lists it), unless the player set it: the threads' stacks go to play.log when the
/// title stalls for good, so a freeze comes explained (V55-B6, VODKA 0.5.5 stall.rs). LARP 1.3.0
/// hashes it into the identity (its RUNTIME_ONLY has 15 names, not this one): not passed there.
/// Only when the start already goes through medir.ps1 -Extra (some start variable chosen): a plain
/// start stays bin\launch.ps1, which clears every LARP_* and keeps the intro choice.
fn stacks_at_kill_default(mut env: Vec<(String, String)>, tokens: &[String]) -> Vec<(String, String)> {
    const NAME: &str = "LARP_STACKS_AT_KILL";
    if !env.is_empty() && tokens.iter().any(|t| t == "rc4") && !env.iter().any(|(k, _)| k == NAME) {
        env.push((NAME.to_string(), "1".to_string()));
    }
    env
}

fn launch_env_with(ctx: &Ctx, native: bool, builds: &[String]) -> Vec<(String, String)> {
    stacks_at_kill_default(launch_env_of(env_choices(read_state(ctx).as_ref()), native, builds), builds)
}

/// Each recorded start variable still in the catalog and its white list; a native-only one only with
/// the native build, one gated by build only on a build that reads it (`builds`).
fn launch_env_of(choices: BTreeMap<String, String>, native: bool, builds: &[String]) -> Vec<(String, String)> {
    choices
        .into_iter()
        .filter_map(|(k, v)| {
            let o = all()
                .iter()
                .find(|o| o.access == "write" && o.store.as_deref() == Some("env") && o.var() == k && (native || !o.native) && o.fits(builds))?;
            Some((k, env_safe(o, &v)?))
        })
        .collect()
}

fn q(s: &str) -> String {
    crate::larp::ps_single(s)
}

/// The profile's frame generation choice as start variables (A18): the build maps only
/// `mfg_unlocker = 1` and `fg_backend = streamline` of menu_style.ini to its variables, so a profile
/// that asks for 0 / ngx (0, 1, 3, 4, 7, 8, 9, 10) gets them passed explicitly; else an MFG Unlocker
/// or Streamline downloaded into bin\ would be taken up by itself and push XeSS-FG aside.
/// (bin\launch.ps1 of the ShieldSix build does the same for the plain start.)
pub fn profile_fg_env(ctx: &Ctx) -> Vec<(String, String)> {
    let text = read_ini(&ctx.menu()).map(|(t, _)| t).unwrap_or_default();
    profile_fg_env_of(&text)
}

fn profile_fg_env_of(menu_text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if menu_get(menu_text, "mfg_unlocker").is_some_and(|v| v.trim() == "0") {
        out.push(("LARP_MFG_UNLOCKER".to_string(), "0".to_string()));
    }
    if menu_get(menu_text, "fg_backend").is_some_and(|v| v.trim().eq_ignore_ascii_case("ngx")) {
        out.push(("LARP_FG_BACKEND".to_string(), "ngx".to_string()));
    }
    out
}

// The DLSS model preset: the launcher asks none by itself (it used to send K whenever DLSS was the
// upscaler). With no pick the build decides, as Clancy 1.9.0 does (apps/clancy-launcher play.rs:708-718
// sends a preset only for an older DLSS the player picked); a LARP_DLSS_PRESET the player picked (here
// or in user.env, which launch.ps1 reads last) goes as before.

/// Under this much RAM the start asks for the system heap (`LARP_ALLOCATOR=system`), as Clancy does
/// for everyone: measured there with the same frame times and 0.7 to 1.0 GB less committed memory, which
/// a 16 GB PC needs more than the allocator's speed. From this size up mimalloc stays (the build's own
/// default: the translation workers and recording threads do not queue on the system heap's locks).
pub const SYSTEM_HEAP_BELOW_GB: f64 = 24.0;

/// The start variables the launcher adds by itself to the player's `env`, each only where the player
/// did not choose it: [`auto_allocator_of`], [`auto_mesh_fold_of`] and [`auto_xefg_hudless_of`]. The
/// start ([`start_env`]) and the options screen ([`status`], `auto_value`) both read this.
fn auto_env(ctx: &Ctx, env: &[(String, String)]) -> Vec<(String, String)> {
    let mut auto = auto_env_of(env, ctx.ram_gb(), ctx.is_nvidia(), ctx.is_native(), &ctx.build_tokens());
    // the automatic adjustment's steps (autotune.rs), each only where neither the player nor the rules above set it
    let tuned = crate::autotune::env_for(ctx, env, &auto);
    auto.extend(tuned);
    auto
}

// ------------------------------------------------------------------ for the automatic adjustment

/// The player's start variables in the kit's record (the same [`launch_env`] filters on).
pub(crate) fn player_env(ctx: &Ctx) -> BTreeMap<String, String> {
    env_choices(read_state(ctx).as_ref())
}

/// The start variables the rules of [`auto_env_of`] pass by themselves (not the adjustment's own).
pub(crate) fn base_auto_keys(ctx: &Ctx) -> Vec<String> {
    let env = launch_env_of(player_env(ctx), ctx.is_native(), &ctx.build_tokens());
    auto_env_of(&env, ctx.ram_gb(), ctx.is_nvidia(), ctx.is_native(), &ctx.build_tokens()).into_iter().map(|(k, _)| k).collect()
}

/// Whether the installed build reads start variable `var` with `value` (a writable catalog row, its
/// white list, native and stage gates as [`launch_env_of`]).
pub(crate) fn env_value_ok(ctx: &Ctx, var: &str, value: &str) -> bool {
    let tokens = ctx.build_tokens();
    let native = ctx.is_native();
    all().iter().any(|o| {
        o.access == "write" && o.store.as_deref() == Some("env") && o.var() == var && (native || !o.native) && o.fits(&tokens) && env_safe(o, value).is_some()
    })
}

/// The kit's record holds a choice by this name (`choices.<name>`): the player picked it in the kit.
pub(crate) fn kit_chose(ctx: &Ctx, name: &str) -> bool {
    read_state(ctx).as_ref().and_then(|s| s.get("choices")).and_then(|c| c.get(name)).is_some()
}

pub(crate) fn starts_series_s(ctx: &Ctx) -> bool {
    ctx.series_s()
}

/// One key of options.ini (`options`) or menu_style.ini (`menu`): None when the file is not there,
/// Some(None) when it has no line for it.
pub(crate) fn file_key(ctx: &Ctx, store: &str, key: &str) -> Option<Option<String>> {
    let (text, _) = read_ini(&ctx.file_of(store)?)?;
    Some(get_in(store, &text, key))
}

/// Writes (Some) or takes out (None) one key of options.ini or menu_style.ini, the file copied
/// first as every change of this page. The file must be there.
pub(crate) fn put_file_key(ctx: &Ctx, store: &str, key: &str, value: Option<&str>) -> Result<(), String> {
    if !matches!(store, "options" | "menu") {
        return Err(format!("arquivo desconhecido: {store}"));
    }
    let file = ctx.file_of(store).ok_or("arquivo desconhecido")?;
    let (text, crlf) = read_ini(&file).ok_or("o arquivo de opções do jogo não está mais lá")?;
    let new = match value {
        Some(v) => set_in(store, &text, key, v, None),
        None => remove_in(store, &text, key),
    };
    if same_text(&text, &new) {
        return Ok(());
    }
    backup(ctx, &file)?;
    let out = if crlf { new.replace("\r\n", "\n").replace('\n', "\r\n") } else { new };
    crate::prefs::write_atomic(&file, out.as_bytes())
}

fn auto_env_of(env: &[(String, String)], ram_gb: f64, nvidia: bool, native: bool, tokens: &[String]) -> Vec<(String, String)> {
    // a PC with little RAM: the system heap (a plain start goes through medir.ps1 for it)
    // an NVIDIA card: the folded mesh shaders (same picture, less card time)
    // XeSS-FG's interface: fallback (VODKA's and Clancy's way)
    [auto_allocator_of(env, ram_gb, native, tokens), auto_mesh_fold_of(env, nvidia, native, tokens), auto_xefg_hudless_of(env, native, tokens)]
        .into_iter()
        .flatten()
        .collect()
}

/// `LARP_ALLOCATOR=system` on a PC with less than [`SYSTEM_HEAP_BELOW_GB`] of RAM, when the player did
/// not choose an allocator and the installed build reads the variable (native build, stage J and on).
fn auto_allocator_of(env: &[(String, String)], ram_gb: f64, native: bool, tokens: &[String]) -> Option<(String, String)> {
    const NAME: &str = "LARP_ALLOCATOR";
    if env.iter().any(|(k, _)| k == NAME) {
        return None;
    }
    let o = all().iter().find(|o| o.var() == NAME)?;
    if (o.native && !native) || !o.fits(tokens) {
        return None;
    }
    (ram_gb > 0.0 && ram_gb < SYSTEM_HEAP_BELOW_GB).then(|| (NAME.to_string(), "system".to_string()))
}

/// `LARP_MESH_FOLD32=1` on an NVIDIA card (32-lane waves), when the player did not choose it and the
/// installed build reads it: a 64/96/128-lane mesh shader with no cross-lane exchange runs as one
/// 32-lane wave. The picture is the same (only how the card schedules the work changes); LarpCity
/// ships it on by default. The variable is part of the shader cache key, so it goes in on every
/// start (one rebuild with the first start, then the warm cache holds).

fn auto_mesh_fold_of(env: &[(String, String)], nvidia: bool, native: bool, tokens: &[String]) -> Option<(String, String)> {
    const NAME: &str = "LARP_MESH_FOLD32";
    if !nvidia || env.iter().any(|(k, _)| k == NAME) {
        return None;
    }
    let o = all().iter().find(|o| o.var() == NAME)?;
    if (o.native && !native) || !o.fits(tokens) {
        return None;
    }
    Some((NAME.to_string(), "1".to_string()))
}

/// `LARP_XEFG_HUDLESS=fallback` when the player did not choose it and the installed build reads it:
/// every frame gives Intel's frame generation the title's picture before the layer's planes, so the
/// screen's edges and the layer's panel stay out of the interpolation (the engine's own default,
/// `interpolate`, interpolated the whole picture and the edges shook with a dark shadow). It only
/// matters while XeSS-FG is the run's generator; the engine ignores it otherwise.

fn auto_xefg_hudless_of(env: &[(String, String)], native: bool, tokens: &[String]) -> Option<(String, String)> {
    const NAME: &str = "LARP_XEFG_HUDLESS";
    if env.iter().any(|(k, _)| k == NAME || k == "LARP_FG_HUDLESS") {
        return None;
    }
    let o = all().iter().find(|o| o.var() == NAME)?;
    if (o.native && !native) || !o.fits(tokens) || !o.rule.as_ref().is_some_and(|r| r.values.iter().any(|v| v == "fallback")) {
        return None;
    }
    Some((NAME.to_string(), "fallback".to_string()))
}

// ------------------------------------------------------------------ old stream numbers, cleaned once

/// The record of the one-time clean-up, in the launcher's options folder (beside the history).
const STREAM_MIGRATION_FILE: &str = "stream-padrao.json";
/// From this much of the card's own memory an old stream number is cleaned: the engine cuts nothing
/// there by itself, and a number under the console's pool only blurs the textures (lane-V pager.rs).
pub const STREAM_CLEAN_FROM_MB: u64 = 9000;
/// The most an AMD card keeps: 3000 is the engine's remedy for menus that close by themselves there.
pub const STREAM_AMD_REMEDY_MB: u64 = 3000;

/// What the clean-up did, once per PC: the numbers it put back to the default (None: none there).
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct StreamMigration {
    pub at: String,
    /// options.ini's `stream_budget` before, when it was cleaned.
    pub options_from: Option<String>,
    /// menu_style.ini's `stream_budget` (the F10 row the engine reads with no number at the start), when cleaned.
    pub menu_from: Option<String>,
}

/// Whether a written stream number is an old one to clean on this card (pure): a number under the
/// console's own pool, on a card of [`STREAM_CLEAN_FROM_MB`] or more that is not integrated; on an AMD
/// card only above [`STREAM_AMD_REMEDY_MB`] (3000 or less there is the remedy, the player's).
pub fn stale_stream_number(value: &str, vram_mb: u64, vendor: &str, integrated: bool, pool_mb: u64) -> bool {
    let Ok(n) = value.trim().parse::<u64>() else { return false };
    if n == 0 || n >= pool_mb || integrated || vram_mb < STREAM_CLEAN_FROM_MB {
        return false;
    }
    vendor != "amd" || n > STREAM_AMD_REMEDY_MB
}

fn stream_migration_note(n: &str) -> Txt {
    txt(
        format!("Voltou para o padrão (estava em {n} MB). Um número fixo aqui só deixava as texturas borradas nesta placa; o jogo já ajusta sozinho."),
        format!("Back to the default (it was {n} MB). A fixed number here only blurred the textures on this card; the game adjusts by itself."),
    )
}

fn read_stream_migration(ctx: &Ctx) -> Option<StreamMigration> {
    let t = std::fs::read_to_string(ctx.store.join(STREAM_MIGRATION_FILE)).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}

/// The one-time clean-up of old stream numbers: options.ini's `stream_budget` back to `default` and
/// menu_style.ini's line taken out (the engine reads it when the start passes no number), each only
/// when [`stale_stream_number`] says so. Done once per PC (its record in the options folder), and only
/// once options.ini is there and the card's memory is known; after it a number the player writes
/// stays. A value of the automatic adjustment on that line is let go too. The game must be closed.
/// Returns the player's line when something was cleaned.
pub fn migrate_stream_budget(ctx: &Ctx, vram_mb: u64, vendor: &str, integrated: bool) -> Option<Txt> {
    if vram_mb == 0 || ctx.store.join(STREAM_MIGRATION_FILE).is_file() {
        return None;
    }
    // no options.ini yet (a folder not set up): the next start looks again
    let opt_now = file_key(ctx, "options", "stream_budget")?;
    let pool: u64 = if ctx.series_s() { 3977 } else { 6236 };
    let stale = |v: &Option<String>| v.as_deref().filter(|v| stale_stream_number(v, vram_mb, vendor, integrated, pool)).map(|v| v.trim().to_string());
    let mut m = StreamMigration { at: crate::autotune::now_local(), ..Default::default() };
    if let Some(v) = stale(&opt_now) {
        put_file_key(ctx, "options", "stream_budget", Some("default")).ok()?;
        crate::autotune::forget_stream(ctx);
        m.options_from = Some(v);
    }
    if let Some(v) = file_key(ctx, "menu", "stream_budget").and_then(|now| stale(&now)) {
        if put_file_key(ctx, "menu", "stream_budget", None).is_ok() {
            m.menu_from = Some(v);
        }
    }
    let _ = std::fs::create_dir_all(&ctx.store);
    let text = serde_json::to_string_pretty(&m).ok()?;
    crate::prefs::write_atomic(&ctx.store.join(STREAM_MIGRATION_FILE), text.as_bytes()).ok()?;
    let n = m.options_from.or(m.menu_from)?;
    Some(stream_migration_note(&n))
}

// ------------------------------------------------------------------ old start choices, cleaned once

/// The record of the one-time clean-up of old start choices, in the launcher's options folder.
const CHOICES_MIGRATION_FILE: &str = "escolhas-padrao.json";
/// The engine's own size (MB) of the three memory rows the clean-up looks at, stage V and VODKA 0.8.1
/// alike: the pager keeps 512 MB of returned pages (lane-V pager.rs `WARM_CAP_NORMAL`), the ray
/// tracing positions pool is 512 MB (rt.rs `POOL_MB`) and the unused mips cache goes up to 512 MB by
/// itself (1/24 of the card's target). A number under it only caps the engine below its own.
pub const ENGINE_KEEP_MB: u64 = 512;

/// What the clean-up did, once per PC: each start choice it took out, with the value it had.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct ChoicesMigration {
    pub at: String,
    pub removed: BTreeMap<String, String>,
}

/// The start choices of an older base that only hold the engine back on stage V (pure): the three
/// memory rows under [`ENGINE_KEEP_MB`] (`LARP_ARENA_KEEP=256` and `LARP_KEPT_MIPS_MB=256` came from
/// VODKA 0.5.5, `LARP_RT_POSITIONS_MB=384` from stage U), the DLSS model `E` (the older model, picked
/// to save card time on stage U; VODKA asks the newer one). `LARP_FMA_SPLIT=1` stays: the engine
/// leaves the split off by itself now, so asking it by name is the way to turn it back on.
pub fn stale_choices(env: &BTreeMap<String, String>) -> Vec<(String, String)> {
    let under = |v: &str| v.trim().parse::<u64>().is_ok_and(|n| n < ENGINE_KEEP_MB);
    env.iter()
        .filter(|(k, v)| match k.as_str() {
            "LARP_ARENA_KEEP" | "LARP_RT_POSITIONS_MB" | "LARP_KEPT_MIPS_MB" => under(v),
            "LARP_DLSS_PRESET" => v.trim().eq_ignore_ascii_case("e"),
            _ => false,
        })
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect()
}

fn choices_migration_note(n: usize) -> Txt {
    txt(
        format!("{n} escolha(s) antiga(s) de abertura voltaram para o padrão do jogo: eram limites de versões antigas que seguravam o desempenho ou a imagem."),
        format!("{n} old start choice(s) went back to the game's default: they were limits of older versions that held back performance or the picture."),
    )
}

/// The one-time clean-up of old start choices ([`stale_choices`]) in the kit's record
/// (`choices.env` of Backups\state.json, copied first as every change of this page), on a stage V
/// build only. Done once per PC (its record in the options folder) and only once the kit's record is
/// there; after it a value the player picks stays. The game must be closed. Returns the player's line
/// when something was taken out.
pub fn migrate_old_choices(ctx: &Ctx) -> Option<Txt> {
    if ctx.store.join(CHOICES_MIGRATION_FILE).is_file() || !ctx.build_tokens().iter().any(|t| t == "V") {
        return None;
    }
    // no kit record yet: the next start looks again
    let mut st = read_state(ctx)?;
    let stale = stale_choices(&env_choices(Some(&st)));
    let mut m = ChoicesMigration { at: crate::autotune::now_local(), ..Default::default() };
    if !stale.is_empty() {
        let em = st.get_mut("choices").and_then(|c| c.get_mut("env")).and_then(Value::as_object_mut)?;
        for (k, v) in &stale {
            em.remove(k);
            m.removed.insert(k.clone(), v.clone());
        }
        if em.is_empty() {
            st.get_mut("choices").and_then(Value::as_object_mut).map(|c| c.remove("env"));
        }
        let st_path = ctx.state();
        backup(ctx, &st_path).ok()?;
        let text = serde_json::to_string_pretty(&Value::Object(st)).ok()?;
        crate::prefs::write_atomic(&st_path, text.as_bytes()).ok()?;
    }
    let _ = std::fs::create_dir_all(&ctx.store);
    let text = serde_json::to_string_pretty(&m).ok()?;
    crate::prefs::write_atomic(&ctx.store.join(CHOICES_MIGRATION_FILE), text.as_bytes()).ok()?;
    (!m.removed.is_empty()).then(|| choices_migration_note(m.removed.len()))
}

/// The start variables of a normal start: the player's ([`launch_env`]) and the automatic ones.
fn start_env(ctx: &Ctx) -> Vec<(String, String)> {
    let mut env = launch_env(ctx);
    // the automatic ones, each unless the player chose it
    let auto = auto_env(ctx, &env);
    env.extend(auto);
    thin_priority_default(env, &ctx.build_tokens())
}

/// `LARP_THIN_PRIORITY=adaptive` with the start variables, on a stage V build (it reads the value:
/// lane-V larp-gpu list/thin.rs `PriorityMode::parse`; RUNTIME_ONLY, so the warm cache stays), unless
/// the player set it: the threads that prepare the frame's drawing work go above normal only while the
/// game has to wait for them. A user.env line still wins (applied after this, [`with_user_env`]).
/// Only when the start already goes through medir.ps1 -Extra (some start variable): a plain start
/// stays bin\launch.ps1, which sets the same default before reading user.env.
/// Also `LARP_ADAPTIVE_MIP_LIMITS=1` the same way (lane-V apps/larp hooks.rs; RUNTIME_ONLY): when
/// frames fall behind, the game may ask for more texture mips per frame, so a fast drive does not
/// leave the city blurry until the car slows down.
fn thin_priority_default(mut env: Vec<(String, String)>, tokens: &[String]) -> Vec<(String, String)> {
    const DEFAULTS: [(&str, &str); 2] = [("LARP_THIN_PRIORITY", "adaptive"), ("LARP_ADAPTIVE_MIP_LIMITS", "1")];
    if !env.is_empty() && tokens.iter().any(|t| t == "V") {
        for (name, value) in DEFAULTS {
            if !env.iter().any(|(k, _)| k == name) {
                env.push((name.to_string(), value.to_string()));
            }
        }
    }
    env
}

/// powershell.exe arguments for medir.ps1 with `env` as its -Extra and the same console.
fn medir_args(ctx: &Ctx, mut env: Vec<(String, String)>, series_x: bool) -> Vec<String> {
    // medir.ps1 clears every LARP_* like bin\launch.ps1: the profile's 0/ngx go in so many words too
    for (k, v) in profile_fg_env(ctx) {
        if !env.iter().any(|(e, _)| *e == k) {
            env.push((k, v));
        }
    }
    let extra: Vec<String> = env.iter().map(|(k, v)| format!("'{k}={}'", q(v))).collect();
    vec![
        "-NoProfile".into(),
        "-ExecutionPolicy".into(),
        "Bypass".into(),
        "-Command".into(),
        format!(
            "& '{}' -NoCardTimes -LarpDir '{}' -Extra {}{}; exit $LASTEXITCODE",
            q(&ctx.larp.medir_ps1().to_string_lossy()),
            q(&ctx.larp.root.to_string_lossy()),
            extra.join(","),
            if series_x { " -SeriesX" } else { "" }
        ),
    ]
}

/// powershell.exe arguments for a start: the start variables (if any) through the kit's medir.ps1
/// -Extra (bin\launch.ps1 clears every LARP_* and takes none), with the same console; else
/// `larp::play_args` as before, plus -Intro when the player asked for the intro.
pub fn launch_args(ctx: &Ctx, mode: PlayMode, series_x: bool) -> Vec<String> {
    let base = crate::larp::play_args(&ctx.larp, mode, series_x);
    if mode != PlayMode::Normal {
        return base;
    }
    let env = start_env(ctx);
    if !env.is_empty() && ctx.larp.medir_ps1().is_file() {
        return medir_args(ctx, with_user_env(ctx, env), series_x);
    }
    let mut a = base;
    let intro = intro_choice(read_state(ctx).as_ref()).as_deref() == Some("1");
    if intro && a.get(3).map(String::as_str) == Some("-File") && a.get(4).is_some_and(|p| Path::new(p) == ctx.larp.launch_ps1()) {
        a.push("-Intro".into());
    }
    a
}

/// The player's own `user.env` beside options.ini (NAME=value lines, `#`/`;` comments, quotes
/// stripped, an empty value removes the name), read the way bin\launch.ps1 reads it. Jogar through
/// medir.ps1 (start variables chosen) used to skip it, so a key there never reached the game.
pub(crate) fn user_env_lines(text: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim().trim_start_matches('\u{feff}');
        if t.is_empty() || t.starts_with('#') || t.starts_with(';') {
            continue;
        }
        let Some((name, value)) = t.split_once('=') else { continue };
        let name = name.trim();
        let ok = name.chars().next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_') && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if !ok {
            continue;
        }
        let mut v = value.trim();
        if v.len() >= 2 && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))) {
            v = &v[1..v.len() - 1];
        }
        out.push((name.to_string(), if v.is_empty() { None } else { Some(v.to_string()) }));
    }
    out
}

/// `env` with the player's user.env applied last (it wins, as in bin\launch.ps1).
fn user_env_over(mut env: Vec<(String, String)>, lines: Vec<(String, Option<String>)>) -> Vec<(String, String)> {
    for (k, v) in lines {
        env.retain(|(e, _)| *e != k);
        if let Some(v) = v {
            env.push((k, v));
        }
    }
    env
}

fn with_user_env(ctx: &Ctx, env: Vec<(String, String)>) -> Vec<(String, String)> {
    match std::fs::read_to_string(ctx.larp.root.join("user.env")) {
        Ok(text) => user_env_over(env, user_env_lines(&text)),
        Err(_) => env,
    }
}

/// larp.exe's switch that loads no mod for that run (lane-U apps/larp mods.rs:443 `load_mods`).
pub const NO_MODS_VAR: &str = "LARP_NO_MODS";

/// powershell.exe arguments for "Abrir uma vez sem mods": the same start as Jogar, with
/// [`NO_MODS_VAR`] on for this one run (nothing recorded). Through medir.ps1 -Extra when Jogar goes
/// that way (start variables chosen); else bin\launch.ps1 with -NoMods when it declares it (it sets the
/// variable after reading user.env, so user.env still applies and cannot turn mods back on); else
/// medir.ps1 with user.env and the switch. Err when no way reaches the game.
pub fn launch_args_no_mods(ctx: &Ctx, series_x: bool) -> Result<Vec<String>, String> {
    let launch = std::fs::read_to_string(ctx.larp.launch_ps1()).ok();
    no_mods_args_with(ctx, series_x, launch.as_deref())
}

fn no_mods_args_with(ctx: &Ctx, series_x: bool, launch: Option<&str>) -> Result<Vec<String>, String> {
    let medir = ctx.larp.medir_ps1().is_file();
    let mut env = start_env(ctx);
    env.retain(|(k, _)| k != NO_MODS_VAR);
    if !env.is_empty() && medir {
        // user.env first, then the switch, so user.env cannot turn mods back on (as launch.ps1 -NoMods)
        let mut env = with_user_env(ctx, env);
        env.retain(|(k, _)| k != NO_MODS_VAR);
        env.push((NO_MODS_VAR.to_string(), "1".to_string()));
        return Ok(medir_args(ctx, env, series_x));
    }
    let mut a = launch_args(ctx, PlayMode::Normal, series_x);
    let plain = a.get(3).map(String::as_str) == Some("-File") && a.get(4).is_some_and(|p| Path::new(p) == ctx.larp.launch_ps1());
    if plain && launch.is_some_and(|t| crate::larp::declares_switch(t, "nomods")) {
        a.push("-NoMods".into());
        return Ok(a);
    }
    if medir {
        let mut env = with_user_env(ctx, Vec::new());
        env.retain(|(k, _)| k != NO_MODS_VAR);
        env.push((NO_MODS_VAR.to_string(), "1".to_string()));
        return Ok(medir_args(ctx, env, series_x));
    }
    Err("Não deu para abrir sem mods nesta instalação: atualize o ShieldSix e tente de novo.".into())
}

/// powershell.exe arguments for "Teste de desempenho": the same start as Jogar (the start variables
/// and user.env) through medir.ps1 -Extra, with [`crate::bench::VAR`] on for this one run (the build
/// marks each part with F2 and logs the frame times between the marks). Err without medir.ps1: bin\
/// launch.ps1 clears every LARP_*, so the switch could not reach the game.
pub fn launch_args_bench(ctx: &Ctx, series_x: bool) -> Result<Vec<String>, String> {
    if !ctx.larp.medir_ps1().is_file() {
        return Err("O teste de desempenho precisa do kit instalado: instale o kit e tente de novo.".into());
    }
    let start = start_env(ctx);
    // a plain start has no start variables, so the stage V defaults that launch.ps1 sets (and medir.ps1
    // clears with every LARP_*) go in here, before user.env, so the test runs as Jogar does
    let start = if start.is_empty() { thin_priority_default(vec![(crate::bench::VAR.to_string(), "1".to_string())], &ctx.build_tokens()) } else { start };
    let mut env = with_user_env(ctx, start);
    env.retain(|(k, _)| k != crate::bench::VAR);
    env.push((crate::bench::VAR.to_string(), "1".to_string()));
    Ok(medir_args(ctx, env, series_x))
}

/// The build's switch for a run that only makes the pipelines earlier games listed, writes them to
/// the cache and leaves before any input (larp-gpu pipeline/make.rs `preload_done`). Kept out of the
/// warm cache's identity (pipeline/manifest.rs RUNTIME_ONLY), so the blobs it writes are the ones the
/// next normal start looks for.
pub const PRELOAD_VAR: &str = "LARP_PRELOAD";

/// powershell.exe arguments for Ferramentas' "Preparar shaders": the same start as Jogar (the same
/// variables and console, so the pipelines made are the next game's) through medir.ps1 -Extra, with
/// [`PRELOAD_VAR`] on. None without medir.ps1 (no kit): bin\launch.ps1 clears every LARP_* and takes
/// none, so the switch could not reach the game.
pub fn prepare_args(ctx: &Ctx, series_x: bool) -> Option<Vec<String>> {
    if !ctx.larp.medir_ps1().is_file() {
        return None;
    }
    let mut env = start_env(ctx);
    env.retain(|(k, _)| k != PRELOAD_VAR);
    env.push((PRELOAD_VAR.to_string(), "1".to_string()));
    Some(medir_args(ctx, env, series_x))
}

// ------------------------------------------------------------------ commands

fn current() -> Result<Larp, String> {
    crate::larp::resolve(crate::prefs::load().larp_dir.as_deref()).ok_or_else(|| "Escolha a pasta do jogo em Sobre.".to_string())
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T, String> + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| format!("tarefa interrompida: {e}"))?
}

#[tauri::command]
pub async fn options_status() -> Result<Status, String> {
    blocking(|| {
        let ctx = Ctx::real(current()?);
        let running = crate::game::running();
        // before the first game: the build's own default settings.ini, so every option is editable
        if !running {
            let _ = ensure_default_settings(&ctx.larp);
        }
        Ok(status(&ctx, running, crate::kit::busy()))
    })
    .await
}

fn change(changes: Vec<(String, Op)>) -> Result<Status, String> {
    let ctx = Ctx::real(current()?);
    change_in(&ctx, &changes, crate::game::running, crate::kit::hold_patient)?;
    // the upscaler or its mode changed: "Ray tracing" in Automático follows now (rt.rs; Jogar does it again)
    if changes.iter().any(|(id, _)| id == "settings:upscaler_mode" || id == "settings:upscaler") {
        let _ = crate::rt::reconcile_now(&ctx);
    }
    // settings.ini changed under the kit: its status (tweak values, quality, console) is read again
    crate::kit::invalidate_status();
    // PlayStation prompts chosen: the kit's SDL3.dll goes beside larp.exe now (padsdl decides; never
    // over another SDL3.dll, never with the game open).
    if changes.iter().any(|(id, op)| id == "menu:prompts" && matches!(op, Op::Set(v) if v.eq_ignore_ascii_case("playstation"))) {
        let _ = crate::padsdl::ensure(&ctx.larp, &|_| {});
    }
    crate::vault::sync_soon();
    Ok(status(&ctx, crate::game::running(), false))
}

/// [`apply`] under the kit's lock (no duke.ps1 action, nor the selftest, edits the same files
/// meanwhile), with the game checked again once the lock is held: a start that took the lock
/// first has the game running by the time it lets go.
pub fn change_in<H>(ctx: &Ctx, changes: &[(String, Op)], running: impl Fn() -> bool, hold: impl FnOnce() -> Option<H>) -> Result<usize, String> {
    if let Some(why) = refuse_now(running(), false) {
        return Err(why);
    }
    let _held = hold().ok_or_else(|| refuse_now(false, true).unwrap_or_default())?;
    if let Some(why) = refuse_now(running(), false) {
        return Err(why);
    }
    apply(ctx, changes)
}

#[tauri::command]
pub async fn options_set(id: String, value: String) -> Result<Status, String> {
    blocking(move || change(vec![(id, Op::Set(value))])).await
}

/// `mode`: "default" (LARP's own) or "previous" (undo the launcher's last change), for one option or a group.
#[tauri::command]
pub async fn options_reset(ids: Vec<String>, mode: String) -> Result<Status, String> {
    let op = match mode.as_str() {
        "default" => Op::Default,
        "previous" => Op::Previous,
        _ => return Err("modo desconhecido".into()),
    };
    blocking(move || change(ids.into_iter().map(|i| (i, op.clone())).collect())).await
}

/// One change of a batch: `op` "set" (with `value`), "default" or "previous".
#[derive(Debug, Clone, Deserialize)]
pub struct OptChange {
    pub id: String,
    pub op: String,
    #[serde(default)]
    pub value: Option<String>,
}

/// The batch as [`apply`] takes it: each id once, each op known (all or nothing).
pub fn batch_ops(changes: Vec<OptChange>) -> Result<Vec<(String, Op)>, String> {
    if changes.is_empty() || changes.len() > 128 {
        return Err("lote de opções vazio ou grande demais".into());
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut out = Vec::with_capacity(changes.len());
    for c in changes {
        if !seen.insert(c.id.clone()) {
            return Err(format!("{}: a mesma opção duas vezes no lote", c.id));
        }
        let op = match (c.op.as_str(), c.value) {
            ("set", Some(v)) => Op::Set(v),
            ("default", None) => Op::Default,
            ("previous", None) => Op::Previous,
            _ => return Err(format!("{}: mudança desconhecida", c.id)),
        };
        out.push((c.id, op));
    }
    Ok(out)
}

/// Several options at once (a preset, or the FPS limit that moves between options.ini and its
/// start variable): checked together, each file backed up and written once, same lock as above.
#[tauri::command]
pub async fn options_apply(changes: Vec<OptChange>) -> Result<Status, String> {
    blocking(move || change(batch_ops(changes)?)).await
}

/// "Geração de quadros" of the Options screen: the technology (off, dlss, dlss-int8, fsr, xess) and the
/// multiplier ("2x"...), written together by [`fg_changes`] in one batch (one Undo), same lock as above.
#[tauri::command]
pub async fn options_set_frame_generation(tech: String, mult: Option<String>) -> Result<Status, String> {
    blocking(move || {
        let ctx = Ctx::real(current()?);
        let state = read_state(&ctx);
        let cur = |id: &str| find(id).and_then(|o| current_value(&ctx, o, state.as_ref()));
        let changes = fg_changes(&tech, mult.as_deref(), &cur)?;
        change(changes)
    })
    .await
}

// ------------------------------------------------------------------ assistant: tela Tela

/// Os upscalers que a tela Tela do assistente grava: DLSS, FSR, o do jogo (`off`) ou o padrao da
/// camada (`default`: DLSS onde a placa tem, senao FSR).
pub const SCREEN_UPSCALERS: [&str; 4] = ["dlss", "fsr", "off", "default"];

/// O upscaler escolhido no assistente em settings.ini ([picture] upscaler). A chave e do perfil (as
/// Opcoes so leem): o assistente grava so ela, com copia antes, como o F10. true = o arquivo mudou.
pub fn set_screen_upscaler(ctx: &Ctx, up: &str) -> Result<bool, String> {
    let v = up.trim().to_ascii_lowercase();
    if !SCREEN_UPSCALERS.contains(&v.as_str()) {
        return Err(format!("Upscaler desconhecido: {v}."));
    }
    let file = ctx.settings();
    let (text, crlf) = read_ini(&file).ok_or("Não deu para preparar as opções do jogo nesta pasta. Escolha a pasta de novo em Sobre.")?;
    let new = ini_set(&text, "upscaler", &v, Some("picture"));
    if same_text(&text, &new) {
        return Ok(false);
    }
    backup(ctx, &file)?;
    let out = if crlf { new.replace("\r\n", "\n").replace('\n', "\r\n") } else { new };
    crate::prefs::write_atomic(&file, out.as_bytes())?;
    Ok(true)
}

/// A tela Tela do assistente ao Concluir: saida e taxa pelo mesmo caminho das Opcoes ([`apply`]) e o
/// upscaler por [`set_screen_upscaler`], tudo sob a mesma trava do kit e com o jogo fechado.
pub fn screen_apply_in<H>(ctx: &Ctx, changes: &[(String, Op)], upscaler: Option<&str>, running: impl Fn() -> bool, hold: impl FnOnce() -> Option<H>) -> Result<usize, String> {
    if let Some(why) = refuse_now(running(), false) {
        return Err(why);
    }
    let _held = hold().ok_or_else(|| refuse_now(false, true).unwrap_or_default())?;
    if let Some(why) = refuse_now(running(), false) {
        return Err(why);
    }
    ensure_default_settings(&ctx.larp)?;
    let mut n = if changes.is_empty() { 0 } else { apply(ctx, changes)? };
    if let Some(u) = upscaler {
        n += usize::from(set_screen_upscaler(ctx, u)?);
    }
    Ok(n)
}

/// A tela Tela do assistente: `resolution` (settings.ini), `frame_rate` (options.ini, o limite que o
/// pacote passa ao jogo) e `upscaler` (dlss, fsr, off ou default). None = nao mexe.
#[tauri::command]
pub async fn onboard_screen_apply(resolution: Option<String>, frame_rate: Option<String>, upscaler: Option<String>) -> Result<Status, String> {
    blocking(move || {
        let mut changes = Vec::new();
        if let Some(r) = resolution {
            changes.push(("settings:resolution".to_string(), Op::Set(r)));
        }
        if let Some(f) = frame_rate {
            changes.push(("options:frame_rate".to_string(), Op::Set(f)));
        }
        let ctx = Ctx::real(current()?);
        screen_apply_in(&ctx, &changes, upscaler.as_deref(), crate::game::running, crate::kit::hold_patient)?;
        crate::kit::invalidate_status();
        crate::vault::sync_soon();
        Ok(status(&ctx, crate::game::running(), false))
    })
    .await
}

// ------------------------------------------------------------------ tests

#[cfg(test)]
mod tests {
    #[test]
    fn user_env_read_like_launch_ps1_and_wins() {
        let text = "\u{feff}# comment\n; also\nLARP_PROMPTS=playstation\nLARP_A = \"x y\"\nbad line\n9X=1\nLARP_GONE=\nLARP_DLSS_INT8='auto-int8'\n";
        let lines = user_env_lines(text);
        assert_eq!(lines.len(), 4);
        let env = vec![("LARP_PROMPTS".to_string(), "xbox".to_string()), ("LARP_GONE".to_string(), "1".to_string()), ("LARP_KEEP".to_string(), "1".to_string())];
        let out = user_env_over(env, lines);
        let get = |k: &str| out.iter().find(|(e, _)| e == k).map(|(_, v)| v.clone());
        assert_eq!(get("LARP_PROMPTS").as_deref(), Some("playstation"));
        assert_eq!(get("LARP_A").as_deref(), Some("x y"));
        assert_eq!(get("LARP_DLSS_INT8").as_deref(), Some("auto-int8"));
        assert_eq!(get("LARP_GONE"), None);
        assert_eq!(get("LARP_KEEP").as_deref(), Some("1"));
    }

    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("shieldsix-opts-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A fake LARP folder in a temp dir (never the real one), with settings.ini as LARP writes it.
    fn fake(name: &str, kit: bool) -> Ctx {
        let d = tmp(name);
        let root = d.join("Larp");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("data").join(TITLE_ID)).unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "param([switch]$Intro, [switch]$SeriesS)").unwrap();
        std::fs::write(root.join("data").join(TITLE_ID).join("settings.ini"), "; c\r\n[picture]\r\n\r\n; lang\r\nlanguage = pt-BR\r\nreflex = boost ; mine\r\n\r\n[untested]\r\nvrs_enabled = default\r\n").unwrap();
        std::fs::write(root.join("data").join(TITLE_ID).join("menu_style.ini"), "display_mode = borderless\nstyle = new\n").unwrap();
        std::fs::write(root.join("options.ini"), "; x\nframe_rate = 60\nstream_budget = default\n").unwrap();
        std::fs::write(root.join("controls.ini"), "# c\nvehicle_auto_center = 0\n").unwrap();
        if kit {
            std::fs::create_dir_all(root.join("DUKE-LARP-XESS").join("Backups")).unwrap();
            std::fs::create_dir_all(root.join("DUKE-LARP-XESS").join("Installer")).unwrap();
            std::fs::write(root.join("DUKE-LARP-XESS").join("Installer").join("medir.ps1"), "#").unwrap();
            std::fs::write(root.join("DUKE-LARP-XESS").join("Installer").join("duke.ps1"), "#").unwrap();
            std::fs::write(root.join("DUKE-LARP-XESS").join("Backups").join("state.json"), "\u{feff}{\"profile\":\"7-intel-nativo\",\"choices\":{\"console\":{\"value\":\"series-s\"}},\"edits\":[1,2]}").unwrap();
        }
        Ctx { larp: Larp::new(root), store: d.join("store"), native: Some(false), builds: Some(Vec::new()), series_s: Some(false), ram_gb: Some(32.0), nvidia: Some(false) }
    }

    #[test]
    fn screen_step_writes_output_rate_and_upscaler() {
        let ctx = fake("screen", true);
        let ch = vec![("settings:resolution".to_string(), Op::Set("2560x1440".into())), ("options:frame_rate".to_string(), Op::Set("40".into()))];
        let n = screen_apply_in(&ctx, &ch, Some("dlss"), || false, || Some(())).unwrap();
        assert_eq!(n, 3);
        let st = std::fs::read_to_string(ctx.settings()).unwrap();
        assert!(st.contains("resolution = 2560x1440") && st.contains("upscaler = dlss"), "{st}");
        // o resto do arquivo e o CRLF ficam
        assert!(st.contains("reflex = boost ; mine") && st.contains("\r\n"));
        assert!(std::fs::read_to_string(ctx.options()).unwrap().contains("frame_rate = 40"));
        // Padrao: a linha vira `default`; o mesmo valor de novo nao regrava
        assert!(set_screen_upscaler(&ctx, "default").unwrap());
        assert!(std::fs::read_to_string(ctx.settings()).unwrap().contains("upscaler = default"));
        assert!(!set_screen_upscaler(&ctx, "default").unwrap());
        // fora da lista, jogo aberto: nada muda
        assert!(set_screen_upscaler(&ctx, "xess; rm").is_err());
        assert!(screen_apply_in(&ctx, &[], Some("fsr"), || true, || Some(())).is_err());
        assert!(std::fs::read_to_string(ctx.settings()).unwrap().contains("upscaler = default"));
    }

    #[test]
    fn batch_and_free_fps() {
        let c = |id: &str, op: &str, v: Option<&str>| OptChange { id: id.into(), op: op.into(), value: v.map(Into::into) };
        let ops = batch_ops(vec![c("options:frame_rate", "set", Some("60")), c("env:LARP_FRAME_RATE", "default", None)]).unwrap();
        assert_eq!(ops.len(), 2);
        assert!(batch_ops(vec![]).is_err());
        assert!(batch_ops(vec![c("options:frame_rate", "set", Some("30")), c("options:frame_rate", "default", None)]).is_err());
        assert!(batch_ops(vec![c("options:frame_rate", "set", None)]).is_err());
        assert!(batch_ops(vec![c("options:frame_rate", "wipe", None)]).is_err());
        // LARP takes 1..1000 as a start variable; options.ini takes 30/40/60/120/240 (launch.ps1 throws on others)
        let fps = find("env:LARP_FRAME_RATE").unwrap();
        assert_eq!(fps.access, "write");
        assert_eq!(validate(fps, "144").unwrap(), "144");
        assert!(validate(fps, "0").is_err() && validate(fps, "1001").is_err() && validate(fps, "60.5").is_err());
        let opt = find("options:frame_rate").unwrap();
        assert_eq!(validate(opt, "120").unwrap(), "120");
        assert_eq!(validate(opt, "240").unwrap(), "240");
        assert!(validate(opt, "144").is_err() && validate(opt, "20").is_err());
    }

    #[test]
    fn overlay_matches_the_catalog() {
        let cat: Value = serde_json::from_str(CATALOG).unwrap();
        // the catalog keeps every key LARP's source names; the screen only those LARP 1.3.0 reads
        let shown = |o: &&Value| o.get("hidden").and_then(Value::as_bool) != Some(true);
        let ids: Vec<&str> = cat["options"].as_array().unwrap().iter().filter(shown).map(|o| o["id"].as_str().unwrap()).collect();
        assert_eq!(all().len(), ids.len());
        for (o, id) in all().iter().zip(&ids) {
            assert_eq!(&o.id, id);
            if o.access == "write" || kit_free(o) {
                assert!(o.rule.is_some() && o.store.is_some(), "{}", o.id);
            }
        }
        // only the tweak's two lines are free while the kit does not hold it
        assert_eq!(all().iter().filter(|o| kit_free(o)).map(|o| o.id.as_str()).collect::<Vec<_>>(), ["settings:upscaler_mode", "settings:object_detail_distance"]);
        assert!(crate::kit::TWEAKS.contains(&"desempenho"));
        // the texture level bias: a regular row of Upscaling (group 1), LARP's values and file section
        let tlb = find("settings:texture_level_bias").unwrap();
        let ui: Value = serde_json::from_str(UI).unwrap();
        let row = ui["options"].as_array().unwrap().iter().find(|o| o["id"] == "settings:texture_level_bias").unwrap();
        assert_eq!((row["section"].as_str(), row["g"].as_u64(), row["lowers"].as_bool(), row["latency"].as_bool()), (Some("main"), Some(1), Some(false), Some(false)));
        assert_eq!((tlb.access.as_str(), tlb.store.as_deref(), tlb.section_ini.as_deref()), ("write", Some("settings"), Some("untested")));
        assert_eq!(tlb.rule.as_ref().unwrap().values, ["-2", "-1", "-0.5", "0", "0.5", "1"]);
        // profile keys read only, kit choices linked, dev never written
        // upscaler and frame generation: chosen here too, item by item over a profile; the two menu
        // switches stay the profile's (XeSS-FG writes them itself, xess_fg_menu)
        for id in ["settings:upscaler", "settings:frame_generation", "settings:frame_generator"] {
            let o = find(id).unwrap();
            assert_eq!((o.access.as_str(), o.store.as_deref()), ("write", Some("settings")), "{id}");
        }
        assert!(find("settings:frame_generator").unwrap().rule.as_ref().unwrap().values.iter().any(|v| v == "xess"));
        for id in ["menu:mfg_unlocker", "menu:fg_backend"] {
            assert_eq!(find(id).unwrap().access, "profile");
        }
        for id in ["settings:upscaler_mode", "settings:object_detail_distance", "options:stream_budget", "launch:-SeriesS", "cli:nv-profile"] {
            assert_eq!(find(id).unwrap().access, "kit");
        }
        assert!(all().iter().filter(|o| o.access == "dev").count() >= 50);
        assert_eq!(find("settings:frame_rate").unwrap().access, "info");
        assert!(!UI.contains('\u{2014}'));
    }

    #[test]
    fn white_list() {
        let f = |id: &str, v: &str| validate(find(id).unwrap(), v);
        assert_eq!(f("settings:language", "pt-BR").unwrap(), "pt-BR");
        assert!(f("settings:language", "xx").is_err());
        assert!(f("settings:language", "pt-BR; rm").is_err());
        assert_eq!(f("env:LARP_SUBRENDER_WORKERS", "5").unwrap(), "5");
        assert_eq!(f("env:LARP_SUBRENDER_WORKERS", "8").unwrap(), "8");
        assert!(f("env:LARP_SUBRENDER_WORKERS", "9").is_err());
        assert!(f("env:LARP_SUBRENDER_WORKERS", "6.5").is_err());
        assert!(f("env:LARP_SUBRENDER_WORKERS", "1e1").is_err());
        assert!(f("env:LARP_HDR_PAPER_WHITE", "79").is_err());
        assert_eq!(f("env:LARP_XMA_PRIORITY", "-2").unwrap(), "-2");
        assert_eq!(f("env:LARP_PRELOAD_THREADS", "max").unwrap(), "max");
        assert_eq!(f("env:LARP_PRELOAD_THREADS", "12").unwrap(), "12");
        assert_eq!(f("controls:sensitivity", "1.25").unwrap(), "1.25");
        assert!(f("controls:sensitivity", "abc").is_err());
        assert_eq!(f("controls:bind:move_up", " w , MOUSE4 ").unwrap(), "W, MOUSE4");
        assert!(f("controls:bind:move_up", "W, none").is_err());
        assert!(f("controls:bind:move_up", "W$x").is_err());
        assert!(f("env:LARP_XESS_PATH", "C:\\x'; calc").is_err());
        assert!(f("env:LARP_XESS_PATH", "relative\\dir").is_err());
        let d = tmp("path");
        assert!(f("env:LARP_XESS_PATH", &d.to_string_lossy()).is_ok());
        assert!(f("env:LARP_MFG_UNLOCKER_DLL", &d.to_string_lossy()).is_err());
        // read only rows refuse any value
        assert!(f("menu:fg_backend", "ngx").is_err());
        assert!(f("env:LARP_CARD_TIMES", "1").is_err());
        assert!(f("settings:upscaler", "dlss").is_ok(), "upscaler: chosen here too");
    }

    #[test]
    fn ini_set_keeps_comments_and_sections() {
        let t = "; c\n[picture]\nlanguage = pt-BR\nreflex = boost ; mine\n\n[untested]\nvrs_enabled = default\n";
        let s = ini_set(t, "reflex", "on", None);
        assert!(s.contains("reflex = on ; mine"));
        let s = ini_set(t, "gamma", "15", Some("picture"));
        assert!(s.contains("language = pt-BR\nreflex = boost ; mine\ngamma = 15\n"));
        let s = ini_set(t, "fog", "off", Some("untested"));
        assert!(s.ends_with("vrs_enabled = default\nfog = off\n"));
        let s = ini_set(t, "keep_graphics_pipelines", "1", Some("layer"));
        assert!(s.ends_with("\n[layer]\nkeep_graphics_pipelines = 1\n"));
        assert_eq!(ini_get(&ini_remove(t, "language"), "language"), None);
        assert_eq!(ini_get("a = 1\na = 2 # x\n", "a").as_deref(), Some("2"));
        // UTF-16 with BOM decodes as LARP reads it
        let mut b = vec![0xFF, 0xFE];
        for u in "x = 1\r\n".encode_utf16() {
            b.extend(u.to_le_bytes());
        }
        assert_eq!(decode(&b), ("x = 1\r\n".to_string(), true));
    }

    #[test]
    fn writes_back_up_record_and_undo() {
        let ctx = fake("write", false);
        let settings = ctx.settings();
        // settings.ini: value replaced in place, CRLF kept, backup made, previous recorded
        assert_eq!(apply(&ctx, &[("settings:language".into(), Op::Set("en".into()))]).unwrap(), 1);
        let t = std::fs::read_to_string(&settings).unwrap();
        assert!(t.contains("language = en\r\n") && t.contains("reflex = boost ; mine"));
        assert_eq!(std::fs::read_dir(ctx.backups()).unwrap().count(), 1);
        let st = status(&ctx, false, false);
        let v = &st.values["settings:language"];
        assert_eq!((v.current.as_deref(), v.modified), (Some("en"), true));
        assert!(v.undo);
        assert_eq!(v.undo_value.as_deref(), Some("pt-BR"));
        // undo goes back, restore-default writes `default`
        apply(&ctx, &[("settings:language".into(), Op::Previous)]).unwrap();
        assert!(std::fs::read_to_string(&settings).unwrap().contains("language = pt-BR"));
        apply(&ctx, &[("settings:language".into(), Op::Default)]).unwrap();
        assert!(std::fs::read_to_string(&settings).unwrap().contains("language = default"));
        assert!(!status(&ctx, false, false).values["settings:language"].modified);
        // menu_style.ini: default takes the line out
        apply(&ctx, &[("menu:display_mode".into(), Op::Default), ("menu:panel_scale".into(), Op::Set("120".into()))]).unwrap();
        let m = std::fs::read_to_string(ctx.menu()).unwrap();
        assert!(!m.contains("display_mode") && m.contains("panel_scale = 120") && m.contains("style = new"));
        // all or nothing: one bad value writes nothing
        let before = std::fs::read_to_string(ctx.options()).unwrap();
        assert!(apply(&ctx, &[("options:frame_rate".into(), Op::Set("40".into())), ("controls:sensitivity".into(), Op::Set("x".into()))]).is_err());
        assert_eq!(std::fs::read_to_string(ctx.options()).unwrap(), before);
        apply(&ctx, &[("options:frame_rate".into(), Op::Set("40".into()))]).unwrap();
        assert_eq!(ini_get(&std::fs::read_to_string(ctx.options()).unwrap(), "frame_rate").as_deref(), Some("40"));
        // controls.ini bind key
        apply(&ctx, &[("controls:bind:jump".into(), Op::Set("SPACE".into()))]).unwrap();
        assert!(std::fs::read_to_string(ctx.controls()).unwrap().contains("jump = SPACE"));
        // read only rows refused
        assert!(apply(&ctx, &[("menu:fg_backend".into(), Op::Set("ngx".into()))]).is_err());
        assert!(apply(&ctx, &[("options:stream_budget".into(), Op::Set("2000".into()))]).is_err());
        // upscaler and frame generation item by item; XeSS as the generator writes the menu's two switches
        std::fs::write(ctx.menu(), "display_mode = borderless\nfg_backend = streamline\nmfg_unlocker = 1\n").unwrap();
        apply(&ctx, &[("settings:upscaler".into(), Op::Set("dlss".into())), ("settings:frame_generator".into(), Op::Set("xess".into()))]).unwrap();
        let s = std::fs::read_to_string(ctx.settings()).unwrap();
        assert!(ini_get(&s, "upscaler").as_deref() == Some("dlss") && ini_get(&s, "frame_generator").as_deref() == Some("xess"), "{s}");
        let m = std::fs::read_to_string(ctx.menu()).unwrap();
        assert_eq!((menu_get(&m, "mfg_unlocker").as_deref(), menu_get(&m, "fg_backend").as_deref(), menu_get(&m, "display_mode").as_deref()), (Some("0"), Some("ngx"), Some("borderless")), "{m}");
        // another generator leaves the menu as it is
        std::fs::write(ctx.menu(), "fg_backend = streamline\n").unwrap();
        apply(&ctx, &[("settings:frame_generator".into(), Op::Set("dlss".into()))]).unwrap();
        assert_eq!(std::fs::read_to_string(ctx.menu()).unwrap(), "fg_backend = streamline\n");
        // start variables need the kit
        assert!(apply(&ctx, &[("env:LARP_HDR".into(), Op::Set("1".into()))]).unwrap_err().contains("kit"));
        // never ran: no settings.ini yet, the build's default one is written and the change goes in
        std::fs::remove_file(&settings).unwrap();
        assert!(!status(&ctx, false, false).larp_ran);
        apply(&ctx, &[("settings:reflex".into(), Op::Set("on".into()))]).unwrap();
        let written = std::fs::read_to_string(&settings).unwrap();
        assert_eq!(ini_get(&written, "reflex").as_deref(), Some("on"));
        assert_eq!(ini_get(&written, "upscaler").as_deref(), Some("default"));
        assert!(status(&ctx, false, false).larp_ran);
    }

    #[test]
    fn upscaler_mode_is_the_kits_only_while_its_tweak_is_on() {
        assert!(tweak_on("[picture]\nupscaler_mode = Balanced\n[untested]\nobject_detail_distance = 0.50 ; x\n"));
        assert!(!tweak_on("upscaler_mode = quality\nobject_detail_distance = 0.5\n"));
        assert!(!tweak_on("upscaler_mode = balanced\n"));
        assert_eq!(upscaler_modes(Some("off")), [] as [&str; 0]);
        assert_eq!(upscaler_modes(Some("xess")).len(), 6);
        assert_eq!(upscaler_modes(None).len(), 6);
        let ctx = fake("tweak", true);
        let settings = ctx.settings();
        let with = |mode: &str, up: &str| {
            std::fs::write(&settings, format!("[picture]\r\nupscaler = {up}\r\nupscaler_mode = {mode}\r\n\r\n[untested]\r\nobject_detail_distance = 0.5\r\n")).unwrap();
        };
        let mode = |id: &str, v: &str| apply(&ctx, &[(id.into(), Op::Set(v.into()))]);
        // tweak on: the kit's, nothing written
        with("balanced", "dlss");
        assert!(status(&ctx, false, false).tweak_on);
        assert!(mode("settings:upscaler_mode", "quality").unwrap_err().contains("tweak"));
        assert!(apply(&ctx, &[("settings:upscaler_mode".into(), Op::Default)]).is_err());
        assert!(std::fs::read_to_string(&settings).unwrap().contains("upscaler_mode = balanced"));
        // tweak off: written like any option (in place, backed up, undoable), LARP's values only
        with("quality", "dlss");
        let st = status(&ctx, false, false);
        assert!(!st.tweak_on);
        assert_eq!(st.values["settings:upscaler_mode"].current.as_deref(), Some("quality"));
        assert!(mode("settings:upscaler_mode", "turbo").is_err());
        assert_eq!(mode("settings:upscaler_mode", "ultra quality").unwrap(), 1);
        let t = std::fs::read_to_string(&settings).unwrap();
        assert!(t.contains("upscaler_mode = ultra quality\r\n") && t.contains("upscaler = dlss"));
        let v = &status(&ctx, false, false).values["settings:upscaler_mode"];
        assert!(v.undo && v.undo_value.as_deref() == Some("quality"));
        apply(&ctx, &[("settings:upscaler_mode".into(), Op::Previous)]).unwrap();
        assert!(std::fs::read_to_string(&settings).unwrap().contains("upscaler_mode = quality"));
        // the title's own upscaler takes no mode
        with("quality", "off");
        assert!(mode("settings:upscaler_mode", "balanced").unwrap_err().contains("off"));
        // the tweak's other line is free the same way: a value from the list, nothing else
        assert!(mode("settings:object_detail_distance", "1").is_ok());
        assert!(mode("settings:object_detail_distance", "3").is_err());
        with("balanced", "fsr");
        std::fs::remove_file(ctx.larp.duke_ps1()).unwrap();
        assert!(!status(&ctx, false, false).tweak_on);
        assert_eq!(mode("settings:upscaler_mode", "performance").unwrap(), 1);
        // texture level bias: a regular write, in LARP's [untested] section
        assert_eq!(mode("settings:texture_level_bias", "-0.5").unwrap(), 1);
        assert!(mode("settings:texture_level_bias", "-3").is_err());
        let t = std::fs::read_to_string(&settings).unwrap();
        assert!(t.ends_with("object_detail_distance = 0.5\r\ntexture_level_bias = -0.5\r\n"), "{t}");
    }

    #[test]
    fn start_variables_in_the_kit_record_and_the_start_line() {
        let ctx = fake("env", true);
        let none = launch_args(&ctx, PlayMode::Normal, false);
        assert_eq!(none.last().map(String::as_str), Some("-SeriesS"));
        apply(&ctx, &[("env:LARP_HDR".into(), Op::Set("1".into())), ("menu:prompts".into(), Op::Set("playstation".into()))]).unwrap();
        let st: Value = serde_json::from_str(&std::fs::read_to_string(ctx.state()).unwrap()).unwrap();
        // the kit's other records untouched
        assert_eq!(st["profile"], "7-intel-nativo");
        assert_eq!(st["edits"], serde_json::json!([1, 2]));
        assert_eq!(st["choices"]["console"]["value"], "series-s");
        assert_eq!(st["choices"]["env"]["LARP_HDR"], "1");
        assert_eq!(st["choices"]["env"]["LARP_PROMPTS"], "playstation");
        let a = launch_args(&ctx, PlayMode::Normal, true);
        assert_eq!(a[3], "-Command");
        assert!(a[4].contains("medir.ps1' -NoCardTimes -LarpDir '"), "{}", a[4]);
        // no DLSS preset picked: none goes with them (the build decides)
        assert!(a[4].ends_with("-Extra 'LARP_HDR=1','LARP_PROMPTS=playstation' -SeriesX; exit $LASTEXITCODE"), "{}", a[4]);
        // a value edited by hand outside the white list is dropped at start
        let mut s: Value = serde_json::from_str(&std::fs::read_to_string(ctx.state()).unwrap()).unwrap();
        s["choices"]["env"]["LARP_HDR"] = Value::String("1'; calc; '".into());
        s["choices"]["env"]["LARP_EVIL"] = Value::String("1".into());
        std::fs::write(ctx.state(), s.to_string()).unwrap();
        let a = launch_args(&ctx, PlayMode::Normal, false);
        assert!(!a[4].contains("calc") && !a[4].contains("LARP_EVIL") && a[4].contains("'LARP_PROMPTS=playstation'"));
        // F10 line note: the variable wins
        assert!(status(&ctx, false, false).env_active == vec!["LARP_PROMPTS=playstation".to_string()]);
        // reset removes; with no variable the start is launch.ps1 again, -Intro when asked
        apply(&ctx, &[("env:LARP_HDR".into(), Op::Default), ("menu:prompts".into(), Op::Default), ("launch:-Intro".into(), Op::Set("1".into()))]).unwrap();
        let st: Value = serde_json::from_str(&std::fs::read_to_string(ctx.state()).unwrap()).unwrap();
        assert!(st["choices"].get("env").is_none() || st["choices"]["env"].as_object().unwrap().keys().all(|k| k == "LARP_EVIL"));
        let mut s = st.clone();
        s["choices"].as_object_mut().unwrap().remove("env");
        std::fs::write(ctx.state(), s.to_string()).unwrap();
        let a = launch_args(&ctx, PlayMode::Normal, false);
        assert_eq!(&a[a.len() - 2..], ["-SeriesS", "-Intro"]);
        // tests mode unchanged
        let t = launch_args(&ctx, PlayMode::Test { test: crate::larp::TestId::Ryzen2 }, false);
        assert!(t.iter().any(|x| x == "LARP_SUBRENDER_WORKERS=6"));
    }

    /// "Preparar shaders": the same start as Jogar through medir.ps1 with the preparation switch on
    /// (once, even if a value was recorded), the console kept; none without the kit's medir.ps1.
    #[test]
    fn preparation_start_is_jogars_with_the_switch() {
        let ctx = fake("prep", true);
        // no start variable chosen: Jogar would be bin\launch.ps1, the preparation still goes through medir.ps1
        let a = prepare_args(&ctx, false).unwrap();
        assert_eq!(a[3], "-Command");
        assert!(a[4].contains("medir.ps1' -NoCardTimes -LarpDir '") && a[4].contains("'LARP_PRELOAD=1'"), "{}", a[4]);
        assert!(!a[4].contains("-SeriesX"), "{}", a[4]);
        // the player's variables go with it, as on Jogar, and the console too
        apply(&ctx, &[("env:LARP_HDR".into(), Op::Set("1".into()))]).unwrap();
        let jogar = launch_args(&ctx, PlayMode::Normal, true)[4].clone();
        let prep = prepare_args(&ctx, true).unwrap()[4].clone();
        assert!(prep.contains("'LARP_HDR=1'") && prep.ends_with("-SeriesX; exit $LASTEXITCODE"), "{prep}");
        assert_eq!(prep.replace(",'LARP_PRELOAD=1'", ""), jogar);
        assert_eq!(prep.matches("LARP_PRELOAD").count(), 1);
        // without the kit there is no way to pass the switch
        assert!(prepare_args(&fake("prep-nokit", false), false).is_none());
    }

    /// AMD Anti-Lag 2 (the build's F10 row `antilag2`, stage U): written to settings.ini [picture], off/on,
    /// marked AMD only for the screen; the screen learns the card's maker from the status.
    #[test]
    fn anti_lag_2_row_and_the_cards_maker() {
        let o = find("settings:antilag2").unwrap();
        assert_eq!((o.access.as_str(), o.store.as_deref(), o.section_ini.as_deref(), o.builds.clone()), ("write", Some("settings"), Some("picture"), vec!["U".to_string()]));
        assert_eq!(o.rule.as_ref().unwrap().values, ["off", "on"]);
        let ui: Value = serde_json::from_str(UI).unwrap();
        let row = |id: &str| ui["options"].as_array().unwrap().iter().find(|o| o["id"] == id).unwrap().clone();
        let al = row("settings:antilag2");
        assert_eq!((al["amd"].as_bool(), al["nvidia"].as_bool(), al["latency"].as_bool(), al["g"].as_u64()), (Some(true), Some(false), Some(true), row("settings:reflex")["g"].as_u64()));
        assert_eq!(row("settings:reflex")["nvidia"].as_bool(), Some(true));
        assert!(row("settings:reflex").get("amd").is_none());
        // the maker: tests set nvidia; unknown otherwise
        let mut ctx = fake("vendor", false);
        assert_eq!(status(&ctx, false, false).gpu_vendor, "");
        ctx.nvidia = Some(true);
        assert_eq!(status(&ctx, false, false).gpu_vendor, "nvidia");
        // written only on a build that reads it
        ctx.builds = Some(vec!["U".into()]);
        ctx.native = Some(true);
        apply(&ctx, &[("settings:antilag2".into(), Op::Set("on".into()))]).unwrap();
        assert!(std::fs::read_to_string(ctx.settings()).unwrap().contains("antilag2 = on"));
    }

    /// "Abrir uma vez sem mods": LARP_NO_MODS=1 for that run only, by the same way Jogar goes, never
    /// recorded; a normal Jogar afterwards is unchanged.
    #[test]
    fn no_mods_once_goes_the_way_jogar_goes() {
        let ctx = fake("nomods", true);
        let before = launch_args(&ctx, PlayMode::Normal, false);
        // plain start, launch.ps1 without -NoMods: medir.ps1 with the switch alone
        let a = no_mods_args_with(&ctx, false, Some("param([switch]$Intro, [switch]$SeriesS)")).unwrap();
        assert!(a[4].contains("medir.ps1' -NoCardTimes") && a[4].ends_with("-Extra 'LARP_NO_MODS=1'; exit $LASTEXITCODE"), "{}", a[4]);
        // launch.ps1 that declares it: the same plain start plus -NoMods (user.env still read)
        let ps = "param([switch]$Intro, [switch]$SeriesS, [switch]$NoMods)";
        let a = no_mods_args_with(&ctx, false, Some(ps)).unwrap();
        assert_eq!(a[..a.len() - 1], before[..]);
        assert_eq!(a.last().map(String::as_str), Some("-NoMods"));
        // start variables chosen: through medir.ps1 with them, the switch once
        apply(&ctx, &[("env:LARP_HDR".into(), Op::Set("1".into()))]).unwrap();
        let a = no_mods_args_with(&ctx, true, Some(ps)).unwrap();
        assert!(a[4].contains("'LARP_HDR=1'") && a[4].contains("'LARP_NO_MODS=1'") && a[4].ends_with("-SeriesX; exit $LASTEXITCODE"), "{}", a[4]);
        assert_eq!(a[4].matches("LARP_NO_MODS").count(), 1);
        // nothing recorded: Jogar has no switch
        assert!(!launch_args(&ctx, PlayMode::Normal, true)[4].contains("NO_MODS"));
        // no kit and an old launch.ps1: refused with a reason
        let bare = fake("nomods-bare", false);
        assert!(no_mods_args_with(&bare, false, Some("param([switch]$Intro, [switch]$SeriesS)")).is_err());
        let a = no_mods_args_with(&bare, false, Some(ps)).unwrap();
        assert_eq!(a.last().map(String::as_str), Some("-NoMods"));
        // the payload's launch.ps1 declares it and sets the switch after user.env and user.ps1
        let launch = include_str!("../../scripts/larp-payload/launch.ps1");
        assert!(crate::larp::declares_switch(launch, "nomods"));
        let (u, n) = (launch.find("$userPs1 = Join-Path").unwrap(), launch.find("$env:LARP_NO_MODS = '1'").unwrap());
        assert!(n > u, "set after user.env and user.ps1");
    }

    /// "Teste de desempenho": medir.ps1 with the start variables and the switch once; nothing
    /// recorded (Jogar has no switch); refused without the kit.
    #[test]
    fn bench_once_goes_through_medir_with_the_switch() {
        let ctx = fake("bench", true);
        let a = launch_args_bench(&ctx, false).unwrap();
        assert!(a[4].contains("medir.ps1' -NoCardTimes") && a[4].contains("'LARP_BENCH=1'"), "{}", a[4]);
        apply(&ctx, &[("env:LARP_HDR".into(), Op::Set("1".into()))]).unwrap();
        std::fs::write(ctx.larp.root.join("user.env"), "LARP_BENCH=0\n").unwrap();
        let a = launch_args_bench(&ctx, true).unwrap();
        assert!(a[4].contains("'LARP_HDR=1'") && a[4].ends_with("-SeriesX; exit $LASTEXITCODE"), "{}", a[4]);
        assert_eq!(a[4].matches("LARP_BENCH").count(), 1, "{}", a[4]);
        assert!(a[4].contains("'LARP_BENCH=1'"), "user.env cannot turn it off: {}", a[4]);
        // Jogar has no switch (the user.env line above is all it carries)
        assert!(!launch_args(&ctx, PlayMode::Normal, false)[4].contains("LARP_BENCH=1"));
        assert!(launch_args_bench(&fake("bench-bare", false), false).is_err());
    }

    /// No DLSS preset unless the player picked one (the build decides); the player's pick goes as
    /// chosen (M and K alike), with any upscaler; the payload's launch.ps1 asks none either, and still
    /// reads user.env last.
    #[test]
    fn dlss_preset_only_when_the_player_picked_one() {
        let ctx = fake("dlss-k", true);
        apply(&ctx, &[("env:LARP_HDR".into(), Op::Set("1".into()))]).unwrap();
        let line = || launch_args(&ctx, PlayMode::Normal, false)[4].clone();
        assert!(!line().contains("LARP_DLSS_PRESET"), "no pick, no preset: {}", line());
        for pick in ["M", "K"] {
            apply(&ctx, &[("env:LARP_DLSS_PRESET".into(), Op::Set(pick.into()))]).unwrap();
            assert!(line().contains(&format!("'LARP_DLSS_PRESET={pick}'")) && line().matches("LARP_DLSS_PRESET").count() == 1, "{}", line());
        }
        apply(&ctx, &[("env:LARP_DLSS_PRESET".into(), Op::Default)]).unwrap();
        assert!(!line().contains("LARP_DLSS_PRESET"), "{}", line());
        assert!(find("env:LARP_DLSS_PRESET").is_some_and(|o| o.rule.as_ref().is_some_and(|r| r.values.iter().any(|v| v == "M"))), "M still offered");
        let launch = include_str!("../../scripts/larp-payload/launch.ps1");
        assert!(!launch.contains("env:LARP_DLSS_PRESET"), "launch.ps1 asks no preset");
        let user = launch.find("$userEnv = Join-Path $here 'user.env'").unwrap();
        assert!(launch[user..].contains("Set-Item -LiteralPath \"env:$userName\""), "user.env still read and applied");
    }

    #[test]
    fn notes_show_precedence() {
        let ctx = fake("notes", true);
        apply(&ctx, &[("env:LARP_NATIVE_OUTPUT".into(), Op::Set("2560x1440".into()))]).unwrap();
        let st = status(&ctx, false, false);
        // the note says what wins in player words: the value, never the variable
        let n = &st.notes["settings:resolution"];
        assert!(n.pt.contains("2560x1440") && !n.pt.contains("LARP_") && !n.en.contains("LARP_"), "{n:?}");
        std::fs::write(ctx.options(), "stream_budget = 3000\n").unwrap();
        std::fs::write(ctx.menu(), "stream_budget = 5000\n").unwrap();
        assert!(status(&ctx, false, false).notes.contains_key("menu:stream_budget"));
    }

    #[test]
    fn refused_while_the_game_runs() {
        assert!(refuse_now(true, false).unwrap().contains("Feche o jogo"));
        assert!(refuse_now(false, true).is_some());
        assert!(refuse_now(false, false).is_none());
    }

    /// A start that took the kit's lock between the first check and ours: nothing is written.
    #[test]
    fn game_started_while_waiting_for_the_lock_writes_nothing() {
        let ctx = fake("race", false);
        let before = std::fs::read(ctx.settings()).unwrap();
        let calls = std::cell::Cell::new(0);
        let running = || {
            calls.set(calls.get() + 1);
            calls.get() > 1
        };
        let r = change_in(&ctx, &[("settings:language".into(), Op::Set("en".into()))], running, || Some(()));
        assert!(r.unwrap_err().contains("Feche o jogo"));
        assert_eq!(std::fs::read(ctx.settings()).unwrap(), before);
        // lock refused: nothing either
        assert!(change_in(&ctx, &[("settings:language".into(), Op::Set("en".into()))], || false, || None::<()>).is_err());
        assert_eq!(std::fs::read(ctx.settings()).unwrap(), before);
        assert_eq!(change_in(&ctx, &[("settings:language".into(), Op::Set("en".into()))], || false, || Some(())).unwrap(), 1);
    }

    /// Undo puts back the old value only while the launcher's value is still there: a change made
    /// since (F10 in the game, or by hand) is not lost to a screen opened before it.
    #[test]
    fn undo_refused_after_a_change_made_since() {
        let ctx = fake("stale", true);
        apply(&ctx, &[("settings:language".into(), Op::Set("en".into()))]).unwrap();
        let t = std::fs::read_to_string(ctx.settings()).unwrap().replace("language = en", "language = fr");
        std::fs::write(ctx.settings(), &t).unwrap();
        assert!(apply(&ctx, &[("settings:language".into(), Op::Previous)]).unwrap_err().contains("mudou"));
        assert_eq!(ini_get(&std::fs::read_to_string(ctx.settings()).unwrap(), "language").as_deref(), Some("fr"));
        // a start variable alike
        apply(&ctx, &[("env:LARP_HDR".into(), Op::Set("1".into()))]).unwrap();
        let mut s: Value = serde_json::from_str(&std::fs::read_to_string(ctx.state()).unwrap()).unwrap();
        s["choices"]["env"]["LARP_HDR"] = Value::String("0".into());
        std::fs::write(ctx.state(), s.to_string()).unwrap();
        assert!(apply(&ctx, &[("env:LARP_HDR".into(), Op::Previous)]).is_err());
        assert_eq!(env_choices(read_state(&ctx).as_ref()).get("LARP_HDR").map(String::as_str), Some("0"));
    }

    /// menu_style.ini and controls.ini are read and written as LARP's own parsers read them.
    #[test]
    fn menu_and_controls_follow_larps_parsers() {
        // menu: no comment cut (LARP's value is the whole rest), the line replaced whole
        let m = "display_mode = borderless ; mine\nstyle = new\n";
        assert_eq!(menu_get(m, "display_mode").as_deref(), Some("borderless ; mine"));
        assert_eq!(menu_set(m, "display_mode", "windowed"), "display_mode = windowed\nstyle = new\n");
        assert_eq!(menu_get("a = 1\na =\n", "a").as_deref(), Some("1"));
        assert_eq!(menu_get("; a = 1\n", "a"), None);
        assert_eq!(menu_remove("a = 1\nb = 2\na = 3\n", "a"), "b = 2\n");
        // controls: keys in any case, the existing line changed (no duplicate), comment cut first
        let c = "# c\nJump = SPACE ; mine\nInvert_Y=1\n";
        assert_eq!(controls_get(c, "jump").as_deref(), Some("SPACE"));
        let s = controls_set(c, "jump", "W");
        assert_eq!(s, "# c\njump = W ; mine\nInvert_Y=1\n");
        assert_eq!(s.to_ascii_lowercase().matches("jump").count(), 1);
        assert_eq!(controls_get("jump = X#y\n", "jump").as_deref(), Some("X"));
        assert_eq!(controls_remove(c, "invert_y"), "# c\nJump = SPACE ; mine\n");
        // through apply and status
        let ctx = fake("parsers", false);
        std::fs::write(ctx.controls(), "Vehicle_Auto_Center = 0\n").unwrap();
        std::fs::write(ctx.menu(), "panel_scale = 90 ; note\n").unwrap();
        apply(&ctx, &[("controls:vehicle_auto_center".into(), Op::Set("1".into()))]).unwrap();
        assert_eq!(std::fs::read_to_string(ctx.controls()).unwrap(), "vehicle_auto_center = 1\n");
        let st = status(&ctx, false, false);
        assert_eq!(st.values["menu:panel_scale"].current.as_deref(), Some("90 ; note"));
        assert_eq!(st.values["controls:vehicle_auto_center"].current.as_deref(), Some("1"));
        apply(&ctx, &[("menu:panel_scale".into(), Op::Set("120".into()))]).unwrap();
        assert_eq!(std::fs::read_to_string(ctx.menu()).unwrap(), "panel_scale = 120\n");
    }

    /// LARP cuts an ini value at `#`: a folder with one cannot be written to settings.ini.
    #[test]
    fn ini_path_with_a_hash_is_refused() {
        let d = tmp("hash").join("C#cache");
        std::fs::create_dir_all(&d).unwrap();
        let p = d.to_string_lossy().into_owned();
        assert!(validate(find("settings:pipeline_cache_dir").unwrap(), &p).is_err());
        // a start variable takes it (no comment there)
        assert!(validate(find("env:LARP_XESS_PATH").unwrap(), &p).is_ok());
    }

    /// A LARP folder with a typographic apostrophe (PowerShell reads ’ as a quote) keeps the
    /// start line one quoted string.
    #[test]
    fn start_line_survives_a_typographic_apostrophe() {
        let d = tmp("apos");
        let root = d.join("D\u{2019}Avila").join("Larp");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("DUKE-LARP-XESS").join("Backups")).unwrap();
        std::fs::create_dir_all(root.join("DUKE-LARP-XESS").join("Installer")).unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "param([switch]$Intro, [switch]$SeriesS)").unwrap();
        std::fs::write(root.join("DUKE-LARP-XESS").join("Installer").join("medir.ps1"), "#").unwrap();
        std::fs::write(root.join("DUKE-LARP-XESS").join("Backups").join("state.json"), r#"{"choices":{"env":{"LARP_HDR":"1"}}}"#).unwrap();
        let ctx = Ctx { larp: Larp::new(root), store: d.join("store"), native: Some(false), builds: Some(Vec::new()), series_s: Some(false), ram_gb: Some(32.0), nvidia: Some(false) };
        let a = launch_args(&ctx, PlayMode::Normal, false);
        assert!(a[4].contains("D\u{2019}\u{2019}Avila"), "{}", a[4]);
        assert!(!a[4].replace("\u{2019}\u{2019}", "").contains('\u{2019}'), "{}", a[4]);
        assert_eq!(crate::larp::ps_single("a'b\u{2018}c\u{201A}d\u{201B}"), "a''b\u{2018}\u{2018}c\u{201A}\u{201A}d\u{201B}\u{201B}");
    }

    /// Only keys LARP's parse_vk knows (mouse.rs:550-631), none/unbound alone.
    #[test]
    fn key_names_are_larps() {
        let f = |v: &str| validate(find("controls:bind:jump").unwrap(), v);
        assert_eq!(f("space").unwrap(), "SPACE");
        assert_eq!(f("f, e").unwrap(), "F, E");
        assert_eq!(f("Mouse5, numadd, NUM+, 0x41").unwrap(), "MOUSE5, NUMADD, NUM+, 0x41");
        assert_eq!(f("None").unwrap(), "none");
        assert_eq!(f("UNBOUND").unwrap(), "unbound");
        for bad in ["FOO", "MOUSE9", "F13", "0x1FF", "0x", "0xZZ", "W, none", "W, unbound", ";", "W,", "AB", "W, A, S, D, Q, E, R"] {
            assert!(f(bad).is_err(), "{bad}");
        }
        // walk takes the same names
        assert_eq!(validate(find("controls:walk").unwrap(), "g").unwrap(), "G");
        assert!(validate(find("controls:walk").unwrap(), "slow").is_err());
        // every key of LARP's own Classic layout passes
        for (k, v) in CLASSIC_PRESET {
            let id = if *k == "walk" { "controls:walk".to_string() } else { format!("controls:bind:{k}") };
            assert!(validate(find(&id).unwrap_or_else(|| panic!("{id}")), v).is_ok(), "{k} = {v}");
        }
    }

    /// LARP_MOUSE_CAMERA_SENS: LARP takes 0.00005..=0.05 (mousehook.rs:48,87-91).
    #[test]
    fn mouse_camera_sensitivity_range() {
        let f = |v: &str| validate(find("env:LARP_MOUSE_CAMERA_SENS").unwrap(), v);
        assert!(f("0.0015").is_ok() && f("0.05").is_ok() && f("0.00005").is_ok());
        assert!(f("0.06").is_err() && f("1").is_err() && f("0.00001").is_err());
    }

    /// Keys LARP 1.3.0 does not read (no reader, or only in a diagnostics/test build) are not on the
    /// screen nor writable; the record stays in the catalog with the reason.
    #[test]
    fn hidden_keys_are_neither_shown_nor_written() {
        let cat: Value = serde_json::from_str(CATALOG).unwrap();
        let hidden: Vec<&Value> = cat["options"].as_array().unwrap().iter().filter(|o| o.get("hidden").and_then(Value::as_bool) == Some(true)).collect();
        assert_eq!(hidden.len(), 42);
        for o in &hidden {
            let id = o["id"].as_str().unwrap();
            assert!(o["hidden_reason"].as_str().is_some_and(|r| !r.is_empty()), "{id}");
            assert!(find(id).is_none(), "{id}");
        }
        for id in ["settings:desired_fps", "settings:graphics_quality_preset", "settings:texture_quality", "settings:sharpen_intensity", "env:LARP_RECORD", "env:LARP_TRACY_WAIT"] {
            assert!(find(id).is_none(), "{id}");
        }
        let ctx = fake("hidden", false);
        let before = std::fs::read(ctx.settings()).unwrap();
        assert!(apply(&ctx, &[("settings:texture_quality".into(), Op::Set("ultra".into()))]).unwrap_err().contains("desconhecida"));
        assert_eq!(std::fs::read(ctx.settings()).unwrap(), before);
        // the ultra preset: every low/medium/high/ultra experimental row, texture_quality out
        assert_eq!(all().iter().filter(|o| o.access == "write" && o.rule.as_ref().is_some_and(|r| r.values == ["low", "medium", "high", "ultra"]) && o.section_ini.as_deref() == Some("untested")).count(), 37);
    }

    /// The XeSS variables of the kit's native build: written only with that build installed, and
    /// passed at start only then.
    #[test]
    fn native_only_variables_need_the_native_build() {
        let natives: Vec<&str> = all().iter().filter(|o| o.native).map(|o| o.id.as_str()).collect();
        // 6 of stage C (XeSS) + 7 of stages D/E + 2 of stage F + 7 of stage J + 4 of stage I + 37 of stage Z
        // + 4 of stage U + 6 of the final stage U (world and density, preload_threads, wheel_radial_panels,
        // LARP_RT) + 16 of the 0.4.2 lots on stage U (G1-G6) + 5 of lot B5 + 11 of lots B5T/B5R/J2 (8 start
        // variables, 3 F10 picture rows) + 14 switches of the 0.4.7 improvements (13 new start variables
        // and the fast shader math) + 3 of the joined barriers and depth copies, gated by build as well
        // + LARP_DEFER_LISTS (0.4.8) + the F10 row antilag2 (AMD Anti-Lag 2, stage U)
        // 0.5.0 adds FSR_VERSION and DLSS_INT8 on stage U; 0.5.1 the INT8 package's frame generation and the
        // five opt-in switches of the shading rate and memory lots, and the sharpening filter (RCAS, CAS).
        assert_eq!(natives.len(), 133, "{natives:?}");
        for id in ["env:LARP_FSR_VERSION", "env:LARP_DLSS_INT8", "env:LARP_DLSS_INT8_FG", "env:LARP_VRS", "env:LARP_ALIAS_SHARE_OVER", "env:LARP_IDLE_TRIM", "env:LARP_TEX_TOP_MIP_DROP", "env:LARP_DEPTH_TWIN_LAZY", "env:LARP_SHARPENER"] {
            assert!(natives.contains(&id), "{id}");
        }
        let mut ctx = fake("native", true);
        let d = tmp("native-dir");
        let p = d.to_string_lossy().into_owned();
        let e = apply(&ctx, &[("env:LARP_XESS_PATH".into(), Op::Set(p.clone()))]).unwrap_err();
        assert!(e.contains("build nativa"), "{e}");
        assert!(apply(&ctx, &[("env:LARP_XEFG_BUFFERS".into(), Op::Set("3".into()))]).is_err());
        assert!(!status(&ctx, false, false).native);
        ctx.native = Some(true);
        apply(&ctx, &[("env:LARP_XESS_PATH".into(), Op::Set(p.clone())), ("env:LARP_HDR".into(), Op::Set("1".into()))]).unwrap();
        assert!(status(&ctx, false, false).native);
        assert!(launch_env(&ctx).iter().any(|(k, _)| k == "LARP_XESS_PATH"));
        // the official exe back: the variable stays recorded but is not passed, and can be taken out
        ctx.native = Some(false);
        let env = launch_env(&ctx);
        assert!(!env.iter().any(|(k, _)| k == "LARP_XESS_PATH") && env.iter().any(|(k, _)| k == "LARP_HDR"), "{env:?}");
        assert!(!status(&ctx, false, false).env_active.iter().any(|v| v.starts_with("LARP_XESS_PATH=")));
        apply(&ctx, &[("env:LARP_XESS_PATH".into(), Op::Default)]).unwrap();
        assert!(!env_choices(read_state(&ctx).as_ref()).contains_key("LARP_XESS_PATH"));
        // no XeSS words left in the generic texts of LARP 1.3.0 options
        let ui: Value = serde_json::from_str(UI).unwrap();
        for o in ui["options"].as_array().unwrap() {
            let id = o["id"].as_str().unwrap();
            if !["settings:upscaler_sharpening", "settings:reflex", "env:LARP_MFG_UNLOCKER_DLL"].contains(&id) {
                continue;
            }
            for f in ["desc", "risk", "conf", "gpu"] {
                let t = o.get(f).map(|v| v.to_string()).unwrap_or_default().to_lowercase();
                assert!(!t.contains("xess") && !t.contains("xell"), "{id}.{f}: {t}");
            }
            assert!(o.get("nativeNote").is_some(), "{id}");
        }
    }

    /// Options read only by some builds (rc.4, or a native stage and those made on it): written and
    /// passed only on such a build, shown only there (Status.builds), taken out on any.
    #[test]
    fn options_gated_by_build_need_that_build() {
        let gated: Vec<(&str, Vec<&str>)> = all().iter().filter(|o| !o.builds.is_empty()).map(|o| (o.id.as_str(), o.builds.iter().map(String::as_str).collect())).collect();
        assert_eq!(gated.len(), 138, "{gated:?}"); // + 5 of lot B5, + 11 of lots B5T/B5R/J2, + 17 of the 0.4.7 improvements, + LARP_DEFER_LISTS (0.4.8), + antilag2 (stage U), + LARP_DLSS_INT8_FG and the 5 switches of the shading rate and memory lots and LARP_SHARPENER (0.5.1)
        // the final stage U: world and density rows, ray tracing off, preload_threads and the wheel
        for id in ["settings:draw_scale", "settings:crowd_density", "settings:traffic_density", "settings:preload_threads", "controls:wheel_radial_panels", "env:LARP_RT", "env:LARP_FSR_VERSION", "env:LARP_DLSS_INT8", "env:LARP_DLSS_INT8_FG", "env:LARP_VRS", "env:LARP_ALIAS_SHARE_OVER", "env:LARP_IDLE_TRIM", "env:LARP_TEX_TOP_MIP_DROP", "env:LARP_DEPTH_TWIN_LAZY", "env:LARP_SHARPENER"] {
            assert_eq!(find(id).map(|o| o.builds.clone()), Some(vec!["U".to_string()]), "{id}");
        }
        // rc.4 rows the catalog of 1.3.0 did not have: field of view, vignette, film grain, memory switches
        for id in ["settings:fov_third_on_foot", "settings:fov_first_vehicle", "settings:vignette", "settings:film_grain", "env:LARP_PACK_COPIES", "env:LARP_RESIDENCY_ALIAS_POOL"] {
            assert_eq!(find(id).map(|o| o.builds.clone()), Some(vec!["rc4".to_string()]), "{id}");
        }
        // stage U turned these on by default: "on" is the first value (0 turns them off) and the default
        for id in ["env:LARP_AUDIO_ASYNC", "env:LARP_NO_ECOQOS", "env:LARP_RESIDENCY_ALIAS_POOL"] {
            assert_eq!(find(id).unwrap().rule.as_ref().unwrap().values, ["1", "0"], "{id}");
        }
        for id in ["env:LARP_AUDIO_ASYNC", "env:LARP_NO_ECOQOS"] {
            assert_eq!(find(id).unwrap().builds, ["U"], "{id}");
        }
        // lot U's own switches: stage U and the stages made on it only
        for id in ["env:LARP_ALIAS_INIT", "env:LARP_PIPELINE_BANNER", "env:LARP_IN_WORLD_PIPELINE_WORKERS", "env:LARP_MIP_BIAS"] {
            assert_eq!(find(id).map(|o| o.builds.clone()), Some(vec!["U".to_string()]), "{id}");
        }
        // 0.5.0: deferred lists, on without the line (as VODKA), 0, 1 or auto, in the normal section (not the 0.4.7 improvements)
        let defer = find("env:LARP_DEFER_LISTS").unwrap();
        assert_eq!((defer.builds.clone(), defer.access.as_str(), defer.rule.as_ref().unwrap().values.clone()), (vec!["U".to_string()], "write", vec!["0".to_string(), "1".to_string(), "auto".to_string()]));
        let ui: Value = serde_json::from_str(UI).unwrap();
        let row = ui["options"].as_array().unwrap().iter().find(|o| o["id"] == "env:LARP_DEFER_LISTS").unwrap().clone();
        assert_eq!((row["section"].as_str(), row["store"].as_str()), (Some("main"), Some("env")));
        assert_eq!(ui["groups"][row["g"].as_u64().unwrap() as usize]["pt"].as_str(), Some("Desempenho e memória"));
        for (id, b) in &gated {
            // rc4, or one stage letter (any: a new stage needs no list in the code)
            assert!(b.iter().all(|t| *t == "rc4" || (t.len() == 1 && t.bytes().all(|c| c.is_ascii_uppercase()))), "{id}");
            // a native stage switch is native-only as well; an rc.4 one runs on the official rc.4
            assert_eq!(find(id).unwrap().native, !b.contains(&"rc4"), "{id}");
        }
        assert_eq!(find("env:LARP_XEFG_HUDLESS").unwrap().builds, ["D", "E"]);
        for id in ["env:LARP_F16_NATIVE", "env:LARP_CLASSIFIER_UINT"] {
            assert_eq!(find(id).unwrap().builds, ["F"], "{id}");
        }
        let j = ["LARP_FRAME_SPIN", "LARP_RELAY_PRIORITY", "LARP_PRIORITY_BOOST", "LARP_TITLE_PRIORITY_MAX", "LARP_DSTORAGE_PRIORITY", "LARP_ALLOCATOR"];
        for k in j {
            let id = format!("env:{k}");
            assert_eq!(find(&id).unwrap().builds, ["J"], "{id}");
            let ui: Value = serde_json::from_str(UI).unwrap();
            let row = ui["options"].as_array().unwrap().iter().find(|o| o["id"] == id.as_str()).unwrap().clone();
            assert_eq!(row["section"].as_str(), Some("experimental"), "{id}");
        }
        let i = ["LARP_PIPELINE_MEMORY_BRAKE", "LARP_PIPELINE_BLOB_QUEUE", "LARP_DENORMALS", "LARP_CLAMP_BUFFER_BARRIER"];
        for k in i {
            let id = format!("env:{k}");
            assert_eq!(find(&id).unwrap().builds, ["I"], "{id}");
            let ui: Value = serde_json::from_str(UI).unwrap();
            let row = ui["options"].as_array().unwrap().iter().find(|o| o["id"] == id.as_str()).unwrap().clone();
            assert_eq!(row["section"].as_str(), Some("experimental"), "{id}");
        }
        // the stage I brake is on by default (0 turns it off); the others are off (1 turns them on)
        assert_eq!(find("env:LARP_PIPELINE_MEMORY_BRAKE").unwrap().rule.as_ref().unwrap().values, ["1", "0"]);
        assert_eq!(find("env:LARP_DENORMALS").unwrap().rule.as_ref().unwrap().values, ["0", "1"]);
        // the values each one takes, as the stage J code reads them
        assert_eq!(find("env:LARP_RELAY_PRIORITY").unwrap().rule.as_ref().unwrap().values, ["0", "auto", "above", "mmcss"]);
        assert_eq!(find("env:LARP_ALLOCATOR").unwrap().rule.as_ref().unwrap().values, ["mimalloc", "system"]);
        assert_eq!(find("env:LARP_CLASSIFIER_UINT").unwrap().rule.as_ref().unwrap().values, ["1", "0"]);
        assert_eq!(find("env:LARP_RT_FAST_TRACE").unwrap().rule.as_ref().unwrap().values, ["0", "1"], "TLAS only: all/blas never offered");
        assert_eq!(find("env:LARP_VIEW_HEAP").unwrap().rule.as_ref().unwrap().values, ["auto", "uncapped", "portable"]);
        for id in ["env:LARP_WEATHER_FIX", "env:LARP_SESSION_WATCH", "env:LARP_OPT_FENCE_WAIT"] {
            assert_eq!(find(id).unwrap().builds, ["rc4"], "{id}");
        }
        for id in ["env:LARP_RT_FAST_TRACE", "env:LARP_DSTORAGE_WAKE_ONE", "env:LARP_COMPILER_GUARD", "env:LARP_WEATHER_FIX"] {
            let ui: Value = serde_json::from_str(UI).unwrap();
            let row = ui["options"].as_array().unwrap().iter().find(|o| o["id"] == id).unwrap().clone();
            assert_eq!(row["section"].as_str(), Some("experimental"), "{id}");
        }
        // official v1.3.0: none of them
        let mut ctx = fake("builds", true);
        let e = apply(&ctx, &[("env:LARP_WEATHER_FIX".into(), Op::Set("1".into()))]).unwrap_err();
        assert!(e.contains("v1.3.1-rc.4"), "{e}");
        assert!(status(&ctx, false, false).builds.is_empty());
        // official rc.4: the rc.4 switch, not the native E one (nor with the native flag alone)
        ctx.builds = Some(vec!["rc4".into()]);
        apply(&ctx, &[("env:LARP_WEATHER_FIX".into(), Op::Set("1".into()))]).unwrap();
        assert!(launch_env(&ctx).contains(&("LARP_WEATHER_FIX".to_string(), "1".to_string())));
        ctx.native = Some(true);
        let e = apply(&ctx, &[("env:LARP_KEEP_DISPLAY".into(), Op::Set("0".into()))]).unwrap_err();
        assert!(e.contains("nativa E"), "{e}");
        // native E on rc.4: both; D only: the HUD-less switch but not E's
        ctx.builds = Some(vec!["rc4".into(), "D".into(), "E".into()]);
        apply(&ctx, &[("env:LARP_KEEP_DISPLAY".into(), Op::Set("0".into())), ("env:LARP_XEFG_HUDLESS".into(), Op::Set("interpolate".into()))]).unwrap();
        let env = launch_env(&ctx);
        for k in ["LARP_WEATHER_FIX", "LARP_KEEP_DISPLAY", "LARP_XEFG_HUDLESS"] {
            assert!(env.iter().any(|(n, _)| n == k), "{k} {env:?}");
        }
        assert_eq!(status(&ctx, false, false).builds, ["rc4", "D", "E"]);
        ctx.builds = Some(vec!["D".into()]);
        let env = launch_env(&ctx);
        assert!(env.iter().any(|(n, _)| n == "LARP_XEFG_HUDLESS") && !env.iter().any(|(n, _)| n == "LARP_KEEP_DISPLAY" || n == "LARP_WEATHER_FIX"), "{env:?}");
        assert!(!status(&ctx, false, false).env_active.iter().any(|v| v.starts_with("LARP_KEEP_DISPLAY=")));
        // native F (made on E, D, C): F's and E's switches, not J's; J (made on F): all of them
        ctx.builds = Some(["rc4", "C", "D", "E", "F"].map(String::from).to_vec());
        apply(&ctx, &[("env:LARP_F16_NATIVE".into(), Op::Set("1".into()))]).unwrap();
        let e = apply(&ctx, &[("env:LARP_ALLOCATOR".into(), Op::Set("system".into()))]).unwrap_err();
        assert!(e.contains("nativa J do kit (ou uma etapa feita sobre ela)"), "{e}");
        ctx.builds = Some(["rc4", "C", "D", "E", "F", "J"].map(String::from).to_vec());
        apply(&ctx, &[("env:LARP_ALLOCATOR".into(), Op::Set("system".into())), ("env:LARP_TITLE_PRIORITY_MAX".into(), Op::Set("-2".into()))]).unwrap();
        apply(&ctx, &[("env:LARP_TITLE_PRIORITY_MAX".into(), Op::Set("auto".into()))]).unwrap();
        assert!(apply(&ctx, &[("env:LARP_TITLE_PRIORITY_MAX".into(), Op::Set("16".into()))]).is_err(), "above 15");
        assert!(apply(&ctx, &[("env:LARP_ALLOCATOR".into(), Op::Set("heap".into()))]).is_err());
        let env = launch_env(&ctx);
        for (k, v) in [("LARP_F16_NATIVE", "1"), ("LARP_ALLOCATOR", "system"), ("LARP_TITLE_PRIORITY_MAX", "auto"), ("LARP_KEEP_DISPLAY", "0")] {
            assert!(env.contains(&(k.to_string(), v.to_string())), "{k} {env:?}");
        }
        // back to F: J's switch stays recorded but is not passed
        ctx.builds = Some(["rc4", "C", "D", "E", "F"].map(String::from).to_vec());
        let env = launch_env(&ctx);
        assert!(env.iter().any(|(n, _)| n == "LARP_F16_NATIVE") && !env.iter().any(|(n, _)| n == "LARP_ALLOCATOR" || n == "LARP_TITLE_PRIORITY_MAX"), "{env:?}");
        apply(&ctx, &[("env:LARP_F16_NATIVE".into(), Op::Default), ("env:LARP_ALLOCATOR".into(), Op::Default), ("env:LARP_TITLE_PRIORITY_MAX".into(), Op::Default)]).unwrap();
        // native I (made on J, an earlier letter): its own switches and J's; J alone refuses I's
        ctx.builds = Some(["rc4", "C", "D", "E", "F", "J"].map(String::from).to_vec());
        let e = apply(&ctx, &[("env:LARP_DENORMALS".into(), Op::Set("1".into()))]).unwrap_err();
        assert!(e.contains("nativa I do kit (ou uma etapa feita sobre ela)"), "{e}");
        ctx.builds = Some(["rc4", "C", "D", "E", "F", "I", "J"].map(String::from).to_vec());
        apply(&ctx, &[("env:LARP_DENORMALS".into(), Op::Set("1".into())), ("env:LARP_PIPELINE_MEMORY_BRAKE".into(), Op::Set("0".into())), ("env:LARP_ALLOCATOR".into(), Op::Set("system".into()))]).unwrap();
        assert!(apply(&ctx, &[("env:LARP_DENORMALS".into(), Op::Set("flush".into()))]).is_err(), "only the catalog's values");
        let env = launch_env(&ctx);
        for (k, v) in [("LARP_DENORMALS", "1"), ("LARP_PIPELINE_MEMORY_BRAKE", "0"), ("LARP_ALLOCATOR", "system")] {
            assert!(env.contains(&(k.to_string(), v.to_string())), "{k} {env:?}");
        }
        apply(&ctx, &[("env:LARP_DENORMALS".into(), Op::Default), ("env:LARP_PIPELINE_MEMORY_BRAKE".into(), Op::Default), ("env:LARP_ALLOCATOR".into(), Op::Default)]).unwrap();
        // native Z (on LARP v1.3.1, made on I): its own switches and every older stage's; I alone refuses Z's
        let e = apply(&ctx, &[("env:LARP_OPUS".into(), Op::Set("lib".into()))]).unwrap_err();
        assert!(e.contains("nativa Z do kit (ou uma etapa feita sobre ela)"), "{e}");
        let z: Vec<&str> = all().iter().filter(|o| o.builds == ["Z"]).map(|o| o.id.as_str()).collect();
        // 37 of stage Z less LARP_AUDIO_ASYNC, on by default since stage U (gated to U)
        assert_eq!(z.len(), 36, "{z:?}");
        for id in &z {
            let o = find(id).unwrap();
            // the two diagnostics ones (RT probe, submit times) are developer rows, not written here
            assert!(o.native && (o.store.as_deref() == Some("env") || o.access == "dev"), "{id}");
        }
        ctx.builds = Some(["rc4", "C", "D", "E", "F", "I", "J", "Z"].map(String::from).to_vec());
        apply(&ctx, &[
            ("env:LARP_OPUS".into(), Op::Set("lib".into())),
            ("env:LARP_TEXHEAP_MB".into(), Op::Set("128".into())),
            ("env:LARP_AUDIO_BUFFER_MS".into(), Op::Set("80".into())),
            ("env:LARP_DRIVER_CACHE_TRIM".into(), Op::Set("report".into())),
            ("env:LARP_ALLOCATOR".into(), Op::Set("system".into())),
        ]).unwrap();
        apply(&ctx, &[("env:LARP_DRIVER_CACHE_TRIM".into(), Op::Set("300".into()))]).unwrap();
        // the values as the stage Z code reads them (mega da9942c)
        for (id, v) in [("env:LARP_TEXHEAP_MB", "48"), ("env:LARP_TEXHEAP_MB", "512"), ("env:LARP_HEAP_MB", "100"), ("env:LARP_AUDIO_BUFFER_MS", "501"),
            ("env:LARP_DSTORAGE_FILE_READS", "0"), ("env:LARP_DSTORAGE_FILE_READS", "65"), ("env:LARP_DRIVER_CACHE_TRIM", "2x"), ("env:LARP_OPUS", "libopus2"),
            ("env:LARP_SHADER_OPTIN", "V24-06,V24-07"), ("env:LARP_GAME_LANGUAGE", "pt_BR;x")]
        {
            assert!(apply(&ctx, &[(id.into(), Op::Set(v.into()))]).is_err(), "{id}={v}");
        }
        assert_eq!(find("env:LARP_HEAP_MB").unwrap().rule.as_ref().unwrap().values.len(), 16, "32..512 by 32");
        assert_eq!(find("env:LARP_RELEASED_SLOTS").unwrap().rule.as_ref().unwrap().values, ["1", "0"], "on by default");
        let env = launch_env(&ctx);
        for (k, v) in [("LARP_OPUS", "lib"), ("LARP_TEXHEAP_MB", "128"), ("LARP_AUDIO_BUFFER_MS", "80"), ("LARP_DRIVER_CACHE_TRIM", "300"), ("LARP_ALLOCATOR", "system"), ("LARP_STACKS_AT_KILL", "1")] {
            assert!(env.contains(&(k.to_string(), v.to_string())), "{k} {env:?}");
        }
        // back to I: Z's switches stay recorded but are not passed
        ctx.builds = Some(["rc4", "C", "D", "E", "F", "I", "J"].map(String::from).to_vec());
        let env = launch_env(&ctx);
        assert!(!env.iter().any(|(n, _)| n == "LARP_OPUS" || n == "LARP_TEXHEAP_MB") && env.iter().any(|(n, _)| n == "LARP_ALLOCATOR"), "{env:?}");
        ctx.builds = Some(["rc4", "C", "D", "E", "F", "I", "J", "Z"].map(String::from).to_vec());
        apply(&ctx, &[
            ("env:LARP_OPUS".into(), Op::Default),
            ("env:LARP_TEXHEAP_MB".into(), Op::Default),
            ("env:LARP_AUDIO_BUFFER_MS".into(), Op::Default),
            ("env:LARP_DRIVER_CACHE_TRIM".into(), Op::Default),
            ("env:LARP_ALLOCATOR".into(), Op::Default),
        ]).unwrap();
        // taken out on any build
        ctx.builds = Some(Vec::new());
        ctx.native = Some(false);
        apply(&ctx, &[("env:LARP_KEEP_DISPLAY".into(), Op::Default), ("env:LARP_WEATHER_FIX".into(), Op::Default)]).unwrap();
        let left = env_choices(read_state(&ctx).as_ref());
        assert!(!left.contains_key("LARP_KEEP_DISPLAY") && !left.contains_key("LARP_WEATHER_FIX"), "{left:?}");
    }

    /// LARP_STACKS_AT_KILL=1 goes with the start variables on rc.4 / v1.3.1 and the builds on them
    /// (their warm cache leaves it out of its identity), never on 1.3.0, never over the player's own
    /// value, never on a plain start (bin\launch.ps1 clears LARP_*).
    #[test]
    fn stacks_at_kill_goes_with_the_start_variables_on_rc4_and_later() {
        let set = |v: &[(&str, &str)]| v.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect::<Vec<_>>();
        let rc4 = vec!["rc4".to_string()];
        assert_eq!(stacks_at_kill_default(set(&[("LARP_HDR", "1")]), &rc4), set(&[("LARP_HDR", "1"), ("LARP_STACKS_AT_KILL", "1")]));
        assert_eq!(stacks_at_kill_default(set(&[("LARP_HDR", "1")]), &[]), set(&[("LARP_HDR", "1")]), "1.3.0");
        assert_eq!(stacks_at_kill_default(set(&[("LARP_HDR", "1")]), &["D".to_string()]), set(&[("LARP_HDR", "1")]), "native on 1.3.0");
        assert!(stacks_at_kill_default(Vec::new(), &rc4).is_empty(), "plain start");
        assert_eq!(stacks_at_kill_default(set(&[("LARP_STACKS_AT_KILL", "0")]), &rc4), set(&[("LARP_STACKS_AT_KILL", "0")]));
        // the real start: rc.4 with one choice
        let mut ctx = fake("stacks", true);
        ctx.builds = Some(rc4.clone());
        assert!(launch_env(&ctx).is_empty());
        apply(&ctx, &[("env:LARP_HDR".into(), Op::Set("1".into()))]).unwrap();
        assert!(launch_env(&ctx).contains(&("LARP_STACKS_AT_KILL".to_string(), "1".to_string())));
        assert!(status(&ctx, false, false).env_active.contains(&"LARP_STACKS_AT_KILL=1".to_string()));
    }

    /// LARP_THIN_PRIORITY=adaptive by default on stage V: with the start variables when there are any,
    /// never over the player's own value, and user.env still wins; a plain start gets it from
    /// bin\launch.ps1, set before user.env is read.
    #[test]
    fn thin_priority_adaptive_by_default_and_the_players_value_wins() {
        let set = |v: &[(&str, &str)]| v.iter().map(|(k, x)| (k.to_string(), x.to_string())).collect::<Vec<_>>();
        let v = vec!["U".to_string(), "V".to_string()];
        assert_eq!(
            thin_priority_default(set(&[("LARP_HDR", "1")]), &v),
            set(&[("LARP_HDR", "1"), ("LARP_THIN_PRIORITY", "adaptive"), ("LARP_ADAPTIVE_MIP_LIMITS", "1")])
        );
        assert!(thin_priority_default(Vec::new(), &v).is_empty(), "plain start: launch.ps1 sets it");
        assert_eq!(thin_priority_default(set(&[("LARP_HDR", "1")]), &["U".to_string()]), set(&[("LARP_HDR", "1")]), "stage U");
        assert_eq!(
            thin_priority_default(set(&[("LARP_THIN_PRIORITY", "demand"), ("LARP_ADAPTIVE_MIP_LIMITS", "0")]), &v),
            set(&[("LARP_THIN_PRIORITY", "demand"), ("LARP_ADAPTIVE_MIP_LIMITS", "0")])
        );
        // user.env over the default (with_user_env runs after start_env)
        let env = thin_priority_default(set(&[("LARP_HDR", "1")]), &v);
        let out = user_env_over(env.clone(), user_env_lines("LARP_THIN_PRIORITY=legacy\n"));
        assert!(out.contains(&("LARP_THIN_PRIORITY".to_string(), "legacy".to_string())) && out.iter().filter(|(k, _)| k == "LARP_THIN_PRIORITY").count() == 1);
        let out = user_env_over(env, user_env_lines("LARP_THIN_PRIORITY=\n"));
        assert!(!out.iter().any(|(k, _)| k == "LARP_THIN_PRIORITY"), "an empty user.env line takes it out");
        // the plain start: launch.ps1 sets the same default before user.env and user.ps1
        let ps = include_str!("../../scripts/larp-payload/launch.ps1");
        let at = ps.find("$env:LARP_THIN_PRIORITY = 'adaptive'").expect("launch.ps1 default");
        assert!(at < ps.find("$userEnv = Join-Path").unwrap() && at > ps.find("Get-ChildItem env:LARP_*").unwrap());
        let at = ps.find("$env:LARP_ADAPTIVE_MIP_LIMITS = '1'").expect("launch.ps1 mip default");
        assert!(at < ps.find("$userEnv = Join-Path").unwrap() && at > ps.find("Get-ChildItem env:LARP_*").unwrap());
    }

    /// The gamma F10 of build Z saves as a label ("2.40"): read and kept as written, Undo puts it
    /// back; the launcher writes the step (0..30), which every build reads.
    #[test]
    fn gamma_takes_the_label_f10_saves_and_the_step() {
        let o = find("settings:gamma").unwrap();
        let r = o.rule.as_ref().unwrap();
        assert_eq!(r.labels.len(), 31);
        assert_eq!(r.labels.get("2.40").map(String::as_str), Some("15"));
        assert_eq!(r.labels.get("1.60").map(String::as_str), Some("0"));
        assert_eq!(r.labels.get("3.20").map(String::as_str), Some("30"));
        // the labels are the mega settings.rs names: step x 1.6 / 30 + 1.6, two decimals
        for (l, n) in &r.labels {
            let step: f64 = n.parse().unwrap();
            assert_eq!(*l, format!("{:.2}", 1.6 + step * 1.6 / 30.0));
        }
        assert_eq!(validate(o, "2.40").unwrap(), "2.40");
        assert_eq!(validate(o, "15").unwrap(), "15");
        for bad in ["2.4", "31", "1.59", "15.0", "gamma"] {
            assert!(validate(o, bad).is_err(), "{bad}");
        }
        let ctx = fake("gamma", false);
        let p = ctx.settings();
        std::fs::write(&p, "[picture]\r\ngamma = 2.40\r\n").unwrap();
        assert_eq!(status(&ctx, false, false).values["settings:gamma"].current.as_deref(), Some("2.40"));
        apply(&ctx, &[("settings:gamma".into(), Op::Set("18".into()))]).unwrap();
        assert!(std::fs::read_to_string(&p).unwrap().contains("gamma = 18"));
        apply(&ctx, &[("settings:gamma".into(), Op::Previous)]).unwrap();
        assert!(std::fs::read_to_string(&p).unwrap().contains("gamma = 2.40"), "the label back as it was");
        // a new label is written as its step on a build without the label choices (1.3.0, rc.4,
        // v1.3.1 parse "2.40" as 2.4 and drop it), as written on build Z and the ones made on it
        for (builds, want) in [(vec![], "gamma = 15"), (vec!["rc4".to_string()], "gamma = 15"), (vec!["rc4".to_string(), "I".to_string(), "Z".to_string()], "gamma = 2.40")] {
            let mut ctx = fake("gamma-label", false);
            ctx.builds = Some(builds.clone());
            let p = ctx.settings();
            std::fs::write(&p, "[picture]\r\ngamma = 18\r\n").unwrap();
            apply(&ctx, &[("settings:gamma".into(), Op::Set("2.40".into()))]).unwrap();
            assert!(std::fs::read_to_string(&p).unwrap().contains(want), "{builds:?}");
        }
        assert_eq!(r.written_value("2.40", &[]), "15");
        assert_eq!(r.written_value("2.40", &["Z".to_string()]), "2.40");
        assert_eq!(r.written_value("18", &[]), "18");
    }

    /// The resolutions and the 20 fps only some builds read: offered and written only there (Rule.only).
    #[test]
    fn values_read_only_by_some_builds() {
        let res = find("settings:resolution").unwrap();
        let r = res.rule.as_ref().unwrap();
        for v in ["1600x900", "5120x2160", "3840x1600", "2560x1080", "3840x1080"] {
            assert_eq!(r.only.get(v).map(Vec::as_slice), Some(&["Z".to_string()][..]), "{v}");
        }
        assert_eq!(r.only.get("3840x1200").map(Vec::as_slice), Some(&["rc4".to_string()][..]));
        assert!(r.only.get("1920x1080").is_none());
        let mut ctx = fake("only", false);
        let e = apply(&ctx, &[("settings:resolution".into(), Op::Set("1600x900".into()))]).unwrap_err();
        assert!(e.contains("nativa Z"), "{e}");
        let e = apply(&ctx, &[("settings:resolution".into(), Op::Set("3840x1200".into()))]).unwrap_err();
        assert!(e.contains("v1.3.1-rc.4 ou v1.3.1"), "{e}");
        apply(&ctx, &[("settings:resolution".into(), Op::Set("1920x1080".into()))]).unwrap();
        ctx.builds = Some(vec!["rc4".into()]);
        apply(&ctx, &[("settings:resolution".into(), Op::Set("3840x1200".into()))]).unwrap();
        assert!(apply(&ctx, &[("settings:resolution".into(), Op::Set("2560x1080".into()))]).is_err());
        ctx.builds = Some(["rc4", "C", "D", "E", "F", "I", "J", "Z"].map(String::from).to_vec());
        apply(&ctx, &[("settings:resolution".into(), Op::Set("2560x1080".into()))]).unwrap();
        assert!(std::fs::read_to_string(ctx.settings()).unwrap().contains("resolution = 2560x1080"));
    }

    /// The start's automatic variables are the three rules together, each skipped where the player chose.
    #[test]
    fn auto_env_joins_the_three_rules() {
        let all_stages: Vec<String> = ["D", "E", "J", "U"].map(String::from).to_vec();
        let three = auto_env_of(&[], 15.9, true, true, &all_stages);
        assert_eq!(three, vec![
            ("LARP_ALLOCATOR".to_string(), "system".to_string()),
            ("LARP_MESH_FOLD32".to_string(), "1".to_string()),
            ("LARP_XEFG_HUDLESS".to_string(), "fallback".to_string()),
        ]);
        let mine = [("LARP_MESH_FOLD32".to_string(), "0".to_string())];
        assert!(!auto_env_of(&mine, 15.9, true, true, &all_stages).iter().any(|(k, _)| k == "LARP_MESH_FOLD32"), "player's choice wins");
        assert_eq!(auto_env_of(&[], 32.0, false, true, &all_stages), vec![("LARP_XEFG_HUDLESS".to_string(), "fallback".to_string())]);
        assert!(auto_env_of(&[], 15.9, true, false, &all_stages).is_empty(), "LARP 1.3.0: nothing");
    }

    /// The automatic adjustment's steps: start variables at the start and on the screen (never over the
    /// player's choice), file lines written and put back, a line the player changed left alone.
    #[test]
    fn automatic_adjustment_reaches_the_start_and_the_files() {
        use crate::autotune;
        let mut ctx = fake("autotune", true);
        ctx.native = Some(true);
        ctx.builds = Some(["D", "E", "J", "U", "Z"].map(String::from).to_vec());
        let path = autotune::path_of(&ctx);
        let mut st = autotune::State::default();
        st.values.insert(autotune::HEAP.into(), "192".into());
        st.values.insert(autotune::ALLOCATOR.into(), "system".into());
        autotune::save(&path, &st).unwrap();
        let env = start_env(&ctx);
        assert!(env.contains(&("LARP_HEAP_MB".to_string(), "192".to_string())), "{env:?}");
        assert!(env.contains(&("LARP_ALLOCATOR".to_string(), "system".to_string())));
        let s = status(&ctx, false, false);
        assert_eq!(s.values["env:LARP_HEAP_MB"].auto_value.as_deref(), Some("192"));
        // the player's choice wins at the start
        apply(&ctx, &[("env:LARP_HEAP_MB".into(), Op::Set("64".into()))]).unwrap();
        let env = start_env(&ctx);
        assert!(env.contains(&("LARP_HEAP_MB".to_string(), "64".to_string())) && !env.contains(&("LARP_HEAP_MB".to_string(), "192".to_string())));
        // a build that does not read it: not passed
        ctx.builds = Some(["D", "E", "J", "U"].map(String::from).to_vec());
        assert!(!start_env(&ctx).iter().any(|(k, v)| k == "LARP_HEAP_MB" && v == "192"));
        ctx.builds = Some(["D", "E", "J", "U", "Z"].map(String::from).to_vec());
        // a file step: written with the previous line kept, put back by the undo
        let mut st = autotune::load(&path);
        autotune::apply_file(&ctx, &mut st, autotune::STREAM, Some("3000")).unwrap();
        st.values.insert(autotune::STREAM.into(), "3000".into());
        autotune::save(&path, &st).unwrap();
        assert_eq!(file_key(&ctx, "options", "stream_budget"), Some(Some("3000".into())));
        assert_eq!(status(&ctx, false, false).tuned.get("options:stream_budget").map(String::as_str), Some("3000"), "the screen sees the line as automatic");
        autotune::undo_all(&ctx).unwrap();
        assert_eq!(file_key(&ctx, "options", "stream_budget"), Some(Some("default".into())));
        assert!(status(&ctx, false, false).tuned.is_empty());
        let st = autotune::load(&path);
        assert!(st.values.is_empty() && st.written.is_empty());
        // the values undone by the player are not tried again
        assert_eq!(st.bad.get(autotune::STREAM), Some(&vec!["3000".to_string()]));
        assert_eq!(st.bad.get(autotune::HEAP), Some(&vec!["192".to_string()]));
        assert_eq!(st.history.last().unwrap().kind, autotune::Kind::UndoAll);
        // a line the player changed after the step is theirs: switching off leaves it
        let mut st = autotune::load(&path);
        autotune::apply_file(&ctx, &mut st, autotune::RESERVE, Some("10240")).unwrap();
        autotune::save(&path, &st).unwrap();
        assert_eq!(file_key(&ctx, "menu", "card_budget"), Some(Some("10240".into())));
        put_file_key(&ctx, "menu", "card_budget", Some("8192")).unwrap();
        autotune::set_enabled(&ctx, false).unwrap();
        assert_eq!(file_key(&ctx, "menu", "card_budget"), Some(Some("8192".into())));
        assert!(!autotune::load(&path).enabled);
        let mut st = autotune::load(&path);
        st.values.insert(autotune::TEXHEAP.into(), "128".into());
        autotune::save(&path, &st).unwrap();
        assert!(!start_env(&ctx).iter().any(|(k, _)| k == "LARP_TEXHEAP_MB"), "switched off: nothing passed");
    }

    /// The 0.4.7 engine's video memory defaults: the sized texture heaps, tile heaps and spare trim are
    /// on by themselves on cards up to 12 GB, the texture heap is 32 MB under 10 GB and the small copies
    /// are packed on any card under 10 GB. The screen says "automatic" (no plain Off as the default),
    /// and Off is a value the engine reads as off ("0"), written and passed as such, never the line
    /// taken out (that is on now).
    #[test]
    fn video_memory_defaults_follow_the_047_engine_and_off_writes_zero() {
        let ui: Value = serde_json::from_str(UI).unwrap();
        let row = |id: &str| ui["options"].as_array().unwrap().iter().find(|o| o["id"] == id).unwrap().clone();
        for k in ["LARP_TEXHEAP_SIZED", "LARP_TILE_HEAPS", "LARP_SPARE_TRIM"] {
            let id = format!("env:{k}");
            let r = row(&id);
            assert!(r["def"]["en"].as_str().unwrap().starts_with("automatic (on for cards up to 12 GB"), "{id}");
            assert!(r["def"]["pt"].as_str().unwrap().starts_with("automático"), "{id}");
            assert!(validate(find(&id).unwrap(), "0").is_ok(), "{id}: Off is a value");
        }
        let mb = row("env:LARP_TEXHEAP_MB");
        assert!(mb["def"]["en"].as_str().unwrap().contains("32 under 10 GB"));
        let pack = row("env:LARP_PACK_COPIES");
        assert!(!pack["desc"]["en"].as_str().unwrap().contains("AMD") && pack["desc"]["en"].as_str().unwrap().contains("any card under 10 GB"));
        // Off reaches the start as 0
        let mut ctx = fake("vram047", true);
        ctx.native = Some(true);
        ctx.builds = Some(["D", "E", "J", "U", "Z"].map(String::from).to_vec());
        apply(&ctx, &[("env:LARP_TEXHEAP_SIZED".into(), Op::Set("0".into())), ("env:LARP_SPARE_TRIM".into(), Op::Set("0".into()))]).unwrap();
        let env = start_env(&ctx);
        assert!(env.contains(&("LARP_TEXHEAP_SIZED".to_string(), "0".to_string())) && env.contains(&("LARP_SPARE_TRIM".to_string(), "0".to_string())), "{env:?}");
    }

    /// The improvements the 0.4.7 engine turns on by itself each get a switch in their own section: the
    /// "default" choice (no variable, on) plus the value the engine reads as off, written and passed as
    /// such; only on a build of stage U or later.
    #[test]
    fn the_047_improvements_have_a_switch_that_really_turns_them_off() {
        let ui: Value = serde_json::from_str(UI).unwrap();
        let groups = ui["groups"].as_array().unwrap();
        let g = groups.iter().position(|x| x["pt"] == "Melhorias da 0.4.7").expect("the section") as u64;
        let rows: Vec<&Value> = ui["options"].as_array().unwrap().iter().filter(|o| o["g"].as_u64() == Some(g)).collect();
        let off = [
            ("LARP_MIMALLOC_PURGE_DELAY", "1000"), ("LARP_ALIAS_LET_GO", "0"), ("LARP_ALIAS_ZERO", "0"), ("LARP_ALIAS_SHARE_BY_NEED", "0"),
            ("LARP_COLD_SKIP", "0"), ("LARP_LIGHT_REFRESH", "0"), ("LARP_OPT_FEED_UNLOCKED", "0"), ("LARP_BARRIER_MERGE", "0"),
            ("LARP_WARM_V2", "0"), ("LARP_STREAM_KEEP_POOL", "0"), ("LARP_CULL_FIRST", "0"), ("LARP_ASYNC_RESIDENT", "0"),
            ("LARP_FILLED_LEVELS", "0"), ("LARP_SHADER_OPT", "127"), ("LARP_SHADER_OPTIN", "0"), ("LARP_SUN_TILE_COUNT", "0"),
            ("LARP_TRANSITION_RUNS", "0"), ("LARP_COALESCE_LIST_BARRIERS", "0"), ("LARP_TWIN_VERSIONING", "0"),
        ];
        assert_eq!(rows.len(), off.len(), "{:?}", rows.iter().map(|r| r["id"].as_str()).collect::<Vec<_>>());
        for (k, v) in off {
            let id = format!("env:{k}");
            let r = rows.iter().find(|r| r["id"] == id.as_str()).unwrap_or_else(|| panic!("{id} in the section"));
            assert_eq!((r["access"].as_str(), r["section"].as_str(), r["store"].as_str()), (Some("write"), Some("main"), Some("env")), "{id}");
            let pick = &r["pick"];
            assert!(pick["def"]["pt"].as_str().is_some_and(|s| !s.is_empty()) && pick["def"]["en"].as_str().is_some(), "{id}: the default choice has a label");
            assert_eq!(pick["v"][v]["pt"].as_str(), Some("Desligado"), "{id}: {v} is Off");
            let o = find(&id).unwrap();
            assert_eq!(validate(o, v).as_deref(), Ok(v), "{id}");
            assert!(o.native && (o.builds == ["U"] || o.builds == ["Z"]), "{id}: {:?}", o.builds);
        }
        // the extra choices
        let row = |id: &str| rows.iter().find(|r| r["id"] == id).unwrap();
        assert_eq!(row("env:LARP_ALIAS_ZERO")["pick"]["v"]["1"]["en"].as_str(), Some("Full"));
        assert_eq!(row("env:LARP_SHADER_OPTIN")["pick"]["v"]["all"]["en"].as_str(), Some("All"));
        assert!(validate(find("env:LARP_SHADER_OPT").unwrap(), "0").is_err(), "only the fast math switch, not the bisecting 0");
        // Off reaches the start on a stage U build, not on one before it
        let mut ctx = fake("v047", true);
        ctx.native = Some(true);
        ctx.builds = Some(["D", "E", "J", "U", "Z"].map(String::from).to_vec());
        apply(&ctx, &[
            ("env:LARP_COLD_SKIP".into(), Op::Set("0".into())),
            ("env:LARP_SHADER_OPT".into(), Op::Set("127".into())),
            ("env:LARP_MIMALLOC_PURGE_DELAY".into(), Op::Set("1000".into())),
        ]).unwrap();
        let env = start_env(&ctx);
        for (k, v) in [("LARP_COLD_SKIP", "0"), ("LARP_SHADER_OPT", "127"), ("LARP_MIMALLOC_PURGE_DELAY", "1000")] {
            assert!(env.contains(&(k.to_string(), v.to_string())), "{k}: {env:?}");
        }
        ctx.builds = Some(["D", "E", "J"].map(String::from).to_vec());
        assert!(!start_env(&ctx).iter().any(|(k, _)| k == "LARP_COLD_SKIP"), "an older build does not get it");
    }

    /// The adjustment's 128 MB texture heap reaches the start only on a card of 12 GB or more whose
    /// texture heaps are not sized (an 8 GB card keeps the engine's 32 MB heaps).
    #[test]
    fn the_adjustment_texture_heap_follows_the_card_at_the_start() {
        use crate::autotune;
        let mut ctx = fake("autotune-texheap", true);
        ctx.native = Some(true);
        ctx.builds = Some(["D", "E", "J", "U", "Z"].map(String::from).to_vec());
        let path = autotune::path_of(&ctx);
        let passed = |ctx: &Ctx| start_env(ctx).iter().any(|(k, v)| k == "LARP_TEXHEAP_MB" && v == "128");
        let mut st = autotune::State::default();
        st.values.insert(autotune::TEXHEAP.into(), "128".into());
        // a record from before (card unknown): not passed
        autotune::save(&path, &st).unwrap();
        assert!(!passed(&ctx));
        // 8 GB and 12 GB cards: the engine's own heaps stay
        for card in [8192, 12288] {
            st.card_mb = Some(card);
            autotune::save(&path, &st).unwrap();
            assert!(!passed(&ctx), "{card} MB");
        }
        // 16 GB card: passed
        st.card_mb = Some(16376);
        autotune::save(&path, &st).unwrap();
        assert!(passed(&ctx));
        // 12 GB card with the sized heaps turned off by the player: passed; turned on on 16 GB: not
        st.card_mb = Some(12288);
        autotune::save(&path, &st).unwrap();
        apply(&ctx, &[("env:LARP_TEXHEAP_SIZED".into(), Op::Set("0".into()))]).unwrap();
        assert!(passed(&ctx));
        st.card_mb = Some(16376);
        autotune::save(&path, &st).unwrap();
        apply(&ctx, &[("env:LARP_TEXHEAP_SIZED".into(), Op::Set("1".into()))]).unwrap();
        assert!(!passed(&ctx));
    }

    /// The options screen gets what the start passes by itself (auto_value) only on the rows the player
    /// left alone; a chosen row shows the choice and no automatic value.
    #[test]
    fn status_shows_the_automatic_values() {
        let mut ctx = fake("autoval", true);
        ctx.native = Some(true);
        ctx.builds = Some(["D", "E", "J", "U"].map(String::from).to_vec());
        ctx.ram_gb = Some(15.9);
        ctx.nvidia = Some(true);
        let st = status(&ctx, false, false);
        assert_eq!(st.values["env:LARP_ALLOCATOR"].auto_value.as_deref(), Some("system"));
        assert_eq!(st.values["env:LARP_MESH_FOLD32"].auto_value.as_deref(), Some("1"));
        assert_eq!(st.values["env:LARP_XEFG_HUDLESS"].auto_value.as_deref(), Some("fallback"));
        assert!(st.values.iter().filter(|(_, v)| v.auto_value.is_some()).count() == 3, "only the three automatic rows");
        // the player's choice: no automatic value on that row, the others stay
        apply(&ctx, &[("env:LARP_MESH_FOLD32".into(), Op::Set("0".into()))]).unwrap();
        let st = status(&ctx, false, false);
        assert_eq!(st.values["env:LARP_MESH_FOLD32"].current.as_deref(), Some("0"));
        assert_eq!(st.values["env:LARP_MESH_FOLD32"].auto_value, None);
        assert_eq!(st.values["env:LARP_ALLOCATOR"].auto_value.as_deref(), Some("system"));
        // 32 GB on AMD/Intel: only XeSS-FG's interface is automatic
        ctx.ram_gb = Some(32.0);
        ctx.nvidia = Some(false);
        let st = status(&ctx, false, false);
        assert_eq!(st.values["env:LARP_ALLOCATOR"].auto_value, None);
        assert_eq!(st.values["env:LARP_XEFG_HUDLESS"].auto_value.as_deref(), Some("fallback"));
    }

    /// XeSS-FG's interface in fallback unless the player chose (or turned the capture off), never on
    /// a build without the option.
    #[test]
    fn xefg_starts_in_fallback() {
        let u = vec!["D".to_string(), "E".to_string(), "J".to_string(), "U".to_string()];
        let on = Some(("LARP_XEFG_HUDLESS".to_string(), "fallback".to_string()));
        assert_eq!(auto_xefg_hudless_of(&[], true, &u), on);
        assert_eq!(auto_xefg_hudless_of(&[("LARP_XEFG_HUDLESS".into(), "interpolate".into())], true, &u), None, "player's choice wins");
        assert_eq!(auto_xefg_hudless_of(&[("LARP_FG_HUDLESS".into(), "0".into())], true, &u), None, "capture off stays off");
        assert_eq!(auto_xefg_hudless_of(&[], false, &u), None, "LARP 1.3.0 does not read it");
        assert_eq!(auto_xefg_hudless_of(&[], true, &[]), None, "build without it");
    }

    /// The folded mesh shaders on an NVIDIA card with a build that reads LARP_MESH_FOLD32, never over
    /// the player's own choice (0 included), never on AMD/Intel or a build without it.
    #[test]
    fn nvidia_starts_with_folded_mesh_shaders() {
        let u = vec!["J".to_string(), "U".to_string()];
        let on = Some(("LARP_MESH_FOLD32".to_string(), "1".to_string()));
        assert_eq!(auto_mesh_fold_of(&[], true, true, &u), on);
        assert_eq!(auto_mesh_fold_of(&[], false, true, &u), None, "AMD/Intel: nothing");
        assert_eq!(auto_mesh_fold_of(&[("LARP_MESH_FOLD32".into(), "0".into())], true, true, &u), None, "player's choice wins");
        assert_eq!(auto_mesh_fold_of(&[], true, false, &u), None, "LARP 1.3.0 does not read it");
        assert_eq!(auto_mesh_fold_of(&[], true, true, &["J".to_string()]), None, "build before stage U");
    }

    /// The system heap below 24 GB of RAM on a build that reads LARP_ALLOCATOR, never over the player's
    /// own choice, never on a build without it; mimalloc (nothing passed) from 24 GB up.
    #[test]
    fn little_ram_starts_with_the_system_heap() {
        let j = vec!["J".to_string(), "U".to_string()];
        let sys = Some(("LARP_ALLOCATOR".to_string(), "system".to_string()));
        assert_eq!(auto_allocator_of(&[], 15.9, true, &j), sys);
        assert_eq!(auto_allocator_of(&[], 23.9, true, &j), sys);
        assert_eq!(auto_allocator_of(&[], 24.0, true, &j), None, "24 GB: mimalloc");
        assert_eq!(auto_allocator_of(&[], 31.9, true, &j), None);
        assert_eq!(auto_allocator_of(&[], 0.0, true, &j), None, "RAM unknown: nothing");
        assert_eq!(auto_allocator_of(&[("LARP_ALLOCATOR".into(), "mimalloc".into())], 15.9, true, &j), None, "player's choice wins");
        assert_eq!(auto_allocator_of(&[], 15.9, false, &j), None, "LARP 1.3.0 does not read it");
        assert_eq!(auto_allocator_of(&[], 15.9, true, &["D".to_string()]), None, "build before stage J");
        // the start: through medir.ps1 with the variable, even with no option chosen
        let mut ctx = fake("lowram", true);
        ctx.native = Some(true);
        ctx.builds = Some(j.clone());
        ctx.ram_gb = Some(15.9);
        let a = launch_args(&ctx, PlayMode::Normal, false);
        assert!(a[4].contains("'LARP_ALLOCATOR=system'") && a[4].contains("medir.ps1"), "{}", a[4]);
        ctx.ram_gb = Some(32.0);
        let a = launch_args(&ctx, PlayMode::Normal, false);
        assert!(!a.iter().any(|x| x.contains("LARP_ALLOCATOR")), "{a:?}");
    }

    /// Series S: upscaler_mode native is not offered nor written (V20-01); a native in the file stays.
    #[test]
    fn series_s_leaves_native_out_of_the_upscaler_modes() {
        assert_eq!(upscaler_modes_for(None, true), ["ultra quality", "quality", "balanced", "performance", "ultra performance"]);
        assert_eq!(upscaler_modes_for(None, false).len(), 6);
        assert!(upscaler_modes_for(Some("off"), true).is_empty());
        let mut ctx = fake("series-s", true);
        ctx.series_s = Some(true);
        let e = apply(&ctx, &[("settings:upscaler_mode".into(), Op::Set("native".into()))]).unwrap_err();
        assert!(e.contains("Series S"), "{e}");
        assert!(status(&ctx, false, false).series_s);
        apply(&ctx, &[("settings:upscaler_mode".into(), Op::Set("quality".into()))]).unwrap();
        ctx.series_s = Some(false);
        apply(&ctx, &[("settings:upscaler_mode".into(), Op::Set("native".into()))]).unwrap();
        // the real choice: the kit's record (series-s in the fake), Series X only when chosen
        ctx.series_s = None;
        assert!(ctx.series_s());
    }

    fn bind_lines(text: &str) -> Vec<(String, String)> {
        text.lines().filter_map(controls_entry).filter(|(k, _)| BIND_NAMES.contains(&k.as_str())).map(|(k, v)| (k, v.to_string())).collect()
    }

    /// controls:profile does what F10 > Controles does (mouse.rs apply_profile_to): Modern takes
    /// every binding out, Classic writes LARP's Classic PC layout; one write, a backup, Undo whole.
    #[test]
    fn profile_switch_rewrites_the_bindings_like_f10() {
        // the text alone
        let t = "# mine\nsensitivity = 1.5\nJump = MOUSE3 ; old\nA = SPACE\nprofile = custom\nflightfire = X\n";
        let m = profile_text(t, "modern");
        assert_eq!(m, "# mine\nsensitivity = 1.5\nprofile = modern\n");
        let c = profile_text(t, "classic");
        assert_eq!(bind_lines(&c), CLASSIC_PRESET.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>());
        assert!(c.starts_with("# mine\nsensitivity = 1.5\nprofile = classic\n"), "{c}");
        assert_eq!(controls_get(&c, "walk").as_deref(), Some("G"));
        assert_eq!(controls_get(&c, "melee"), None);
        let k = profile_text(t, "custom");
        assert_eq!(k, "# mine\nsensitivity = 1.5\nJump = MOUSE3 ; old\nA = SPACE\nprofile = custom\nflightfire = X\n");
        assert_eq!(profile_text("", "modern"), "# ShieldSix: mouse and keyboard controls (editable live via F10 -> Controls)\nprofile = modern\n");
        let head = profile_text("", "classic");
        assert!(head.starts_with("# ShieldSix") && !head.to_ascii_lowercase().contains("larp"), "a new controls.ini names ShieldSix, not the upstream build");

        // through the guarded path: one write, a backup, history with the whole file
        let ctx = fake("profile", false);
        let file = ctx.controls();
        std::fs::write(&file, "sensitivity = 2\r\njump = MOUSE3\r\nprofile = classic\r\n").unwrap();
        let before = std::fs::read_to_string(&file).unwrap();
        assert_eq!(change_in(&ctx, &[(PROFILE_ID.into(), Op::Set("modern".into()))], || false, || Some(())).unwrap(), 1);
        let now = std::fs::read_to_string(&file).unwrap();
        assert_eq!(now, "sensitivity = 2\r\nprofile = modern\r\n");
        assert_eq!(std::fs::read_dir(ctx.backups()).unwrap().count(), 1);
        let st = status(&ctx, false, false);
        assert_eq!(st.values[PROFILE_ID].current.as_deref(), Some("modern"));
        assert!(st.values[PROFILE_ID].modified && st.values[PROFILE_ID].undo);
        // Undo puts the whole file back (the jump key too)
        apply(&ctx, &[(PROFILE_ID.into(), Op::Previous)]).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        // classic: LARP's layout, keys outside it gone; "Restaurar padrão" is Classic PC too
        apply(&ctx, &[(PROFILE_ID.into(), Op::Set("modern".into()))]).unwrap();
        apply(&ctx, &[(PROFILE_ID.into(), Op::Default)]).unwrap();
        let c = std::fs::read_to_string(&file).unwrap();
        assert_eq!(bind_lines(&c).len(), CLASSIC_PRESET.len());
        assert!(c.contains("enter_vehicle = F, E\r\n") && c.contains("profile = classic\r\n") && c.contains("sensitivity = 2\r\n"));
        assert!(!status(&ctx, false, false).values[PROFILE_ID].modified);
        // a change by hand since (F10 or an editor): Undo refused, nothing lost
        let edited = c.replace("jump = B", "jump = N");
        std::fs::write(&file, &edited).unwrap();
        assert!(!status(&ctx, false, false).values[PROFILE_ID].undo);
        assert!(apply(&ctx, &[(PROFILE_ID.into(), Op::Previous)]).unwrap_err().contains("mudou"));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), edited);
        // a group reset with a key and the profile: the profile goes last, the layout stays whole
        apply(&ctx, &[("controls:bind:jump".into(), Op::Default), (PROFILE_ID.into(), Op::Default)]).unwrap();
        assert_eq!(bind_lines(&std::fs::read_to_string(&file).unwrap()).len(), CLASSIC_PRESET.len());
        assert!(validate(find(PROFILE_ID).unwrap(), "classic; x").is_err());
        // the game open (or opened while waiting for the lock): nothing written
        let snap = std::fs::read(&file).unwrap();
        assert!(change_in(&ctx, &[(PROFILE_ID.into(), Op::Set("modern".into()))], || true, || Some(())).is_err());
        let calls = std::cell::Cell::new(0);
        let late = || {
            calls.set(calls.get() + 1);
            calls.get() > 1
        };
        assert!(change_in(&ctx, &[(PROFILE_ID.into(), Op::Set("modern".into()))], late, || Some(())).is_err());
        assert!(change_in(&ctx, &[(PROFILE_ID.into(), Op::Set("modern".into()))], || false, || None::<()>).is_err());
        assert_eq!(std::fs::read(&file).unwrap(), snap);
    }

    /// The default settings.ini is the build's own (`default_text`): parsed the build's way every
    /// line is blank, a comment, a section or `key = default`, each key once, under the build's three
    /// sections, and every settings.ini option of the catalog is in it.
    #[test]
    fn default_settings_ini_is_the_builds_and_parses_clean() {
        let t = DEFAULT_SETTINGS_INI;
        assert!(!t.contains('\r') && t.ends_with('\n'));
        let mut keys = std::collections::BTreeSet::new();
        let mut sections = Vec::new();
        for l in t.lines() {
            let x = l.trim();
            if x.is_empty() || x.starts_with([';', '#']) {
                continue;
            }
            if x.starts_with('[') && x.ends_with(']') {
                sections.push(x.to_string());
                continue;
            }
            let (k, v) = entry(l).unwrap_or_else(|| panic!("stray line: {l}"));
            assert_eq!(v, "default", "{k}");
            assert!(keys.insert(k.to_string()), "{k} twice");
        }
        assert_eq!(sections, ["[picture]", "[untested]", "[layer]"]);
        assert_eq!(keys.len(), 125);
        for o in all().iter().filter(|o| o.src == "settings.ini" && o.store.as_deref() != Some("env")) {
            assert!(keys.contains(o.ini_key()) || ini_get(t, o.ini_key()).is_some(), "{} missing from the default settings.ini", o.id);
        }
    }

    #[test]
    fn default_settings_written_once_never_over_the_players() {
        let ctx = fake("defaults", false);
        let settings = ctx.settings();
        // there already: untouched
        let before = std::fs::read_to_string(&settings).unwrap();
        assert!(!ensure_default_settings(&ctx.larp).unwrap());
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), before);
        // none yet: the build's default, the advisor asked to offer itself, the menu's lines kept
        std::fs::remove_file(&settings).unwrap();
        assert!(ensure_default_settings(&ctx.larp).unwrap());
        assert_eq!(std::fs::read_to_string(&settings).unwrap(), DEFAULT_SETTINGS_INI);
        let menu = std::fs::read_to_string(ctx.menu()).unwrap();
        assert_eq!(menu_get(&menu, "recommend_prompt").as_deref(), Some("ask"));
        assert_eq!(menu_get(&menu, "style").as_deref(), Some("new"));
        assert!(status(&ctx, false, false).larp_ran);
        // a folder that is no game folder (no bin): nothing written
        let other = Larp::new(tmp("defaults-nobin"));
        assert!(!ensure_default_settings(&other).unwrap());
        assert!(!other.root.join("data").exists());
    }

    #[test]
    fn profile_fg_choice_goes_in_as_start_variables() {
        let both = profile_fg_env_of("display_mode = borderless\nmfg_unlocker = 0\nfg_backend = ngx\n");
        assert_eq!(both, [("LARP_MFG_UNLOCKER".to_string(), "0".to_string()), ("LARP_FG_BACKEND".to_string(), "ngx".to_string())]);
        // the build maps 1 / streamline itself: nothing added
        assert!(profile_fg_env_of("mfg_unlocker = 1\nfg_backend = streamline\n").is_empty());
        assert!(profile_fg_env_of("").is_empty());
        // the payload's launch.ps1 does the same for the plain start
        let launch = include_str!("../../scripts/larp-payload/launch.ps1");
        assert!(launch.contains("$env:LARP_MFG_UNLOCKER = '0'") && launch.contains("$env:LARP_FG_BACKEND = 'ngx'"));
    }

    #[test]
    fn int8_frame_generation_only_with_dlss_frame_generation_on() {
        let env = || vec![("LARP_DLSS_INT8".to_string(), "auto-int8".to_string()), ("LARP_DLSS_INT8_FG".to_string(), "1".to_string())];
        let has = |e: &[(String, String)]| e.iter().any(|(k, _)| k == "LARP_DLSS_INT8_FG");
        assert!(has(&int8_fg_gate(env(), "frame_generator = dlss\nframe_generation = 2x\n")));
        assert!(has(&int8_fg_gate(env(), "frame_generator = DLSS\nframe_generation = 4x\n")));
        // another generator, frame generation off or left to the default: not passed, INT8 itself stays
        for s in ["frame_generator = fsr\nframe_generation = 2x\n", "frame_generator = xess\nframe_generation = 2x\n", "frame_generator = dlss\nframe_generation = off\n", "frame_generator = dlss\n", "frame_generation = 2x\n", ""] {
            let e = int8_fg_gate(env(), s);
            assert!(!has(&e) && e.iter().any(|(k, _)| k == "LARP_DLSS_INT8"), "{s}");
        }
        // an explicit 0 is no frame generation: kept as it is
        let off = vec![("LARP_DLSS_INT8_FG".to_string(), "0".to_string())];
        assert_eq!(int8_fg_gate(off.clone(), ""), off);
    }

    #[test]
    fn effective_start_variable_values() {
        // on by default (in words): left out is 1, on is 1
        assert_eq!(env_effective("LARP_DEFER_LISTS", None).as_deref(), Some("1"));
        assert_eq!(env_effective("LARP_DEFER_LISTS", Some("on")).as_deref(), Some("1"));
        assert_eq!(env_effective("LARP_DEFER_LISTS", Some("auto")).as_deref(), Some("auto"));
        // off by default, a value of the list, a number
        assert_eq!(env_effective("LARP_DLSS_INT8_FG", None).as_deref(), Some("0"));
        assert_eq!(env_effective("LARP_CORES", None).as_deref(), Some("fast"));
        assert_eq!(env_effective("LARP_PRELOAD", None).as_deref(), Some("0"));
        // no one value (by the card, the game decides) or not in the catalog: unknown
        assert_eq!(env_effective("LARP_PACK_COPIES", None), None);
        assert_eq!(env_effective("LARP_DLSS_PRESET", None), None);
        assert_eq!(env_effective("LARP_NOT_A_THING", None), None);
        assert_eq!(env_effective("LARP_NOT_A_THING", Some("X")).as_deref(), Some("x"));
    }

    #[test]
    fn frame_generation_choice_is_one_consistent_batch() {
        let none = |_: &str| None;
        let ids = |v: &[(String, Op)]| v.iter().map(|(i, o)| format!("{i}={o:?}")).collect::<Vec<_>>().join(" ");
        // off keeps the generator; DLSS INT8 not set: nothing else
        assert_eq!(ids(&fg_changes("off", Some("3x"), &none).unwrap()), "settings:frame_generation=Set(\"off\")");
        // FSR and DLSS INT8 only make 2x; XeSS up to 4x; DLSS up to 6x; below 2x is 2x
        let fsr = fg_changes("fsr", Some("4x"), &none).unwrap();
        assert_eq!(ids(&fsr), "settings:frame_generator=Set(\"fsr\") settings:frame_generation=Set(\"2x\")");
        assert_eq!(fg_changes("xess", Some("6x"), &none).unwrap()[1].1, Op::Set("4x".into()));
        assert_eq!(fg_changes("dlss", Some("5x"), &none).unwrap()[1].1, Op::Set("5x".into()));
        assert_eq!(fg_changes("dlss", None, &none).unwrap()[1].1, Op::Set("2x".into()));
        assert_eq!(fg_changes("dlss", Some("1x"), &none).unwrap()[1].1, Op::Set("2x".into()));
        assert!(fg_changes("mvfg", None, &none).is_err());
        assert!(fg_changes("dlss", Some("abc"), &none).is_err());
        // DLSS INT8: the generator is DLSS and both start variables go in; Reflex off is turned on
        let off_reflex = |id: &str| (id == "settings:reflex").then(|| "off".to_string());
        let i8 = fg_changes("dlss-int8", Some("3x"), &off_reflex).unwrap();
        assert_eq!(ids(&i8), "settings:frame_generator=Set(\"dlss\") settings:frame_generation=Set(\"2x\") env:LARP_DLSS_INT8=Set(\"auto-int8\") env:LARP_DLSS_INT8_FG=Set(\"1\") settings:reflex=Set(\"on\")");
        // leaving DLSS INT8 takes its frame generation variable out (the acceleration stays)
        let was_i8 = |id: &str| match id { "env:LARP_DLSS_INT8_FG" => Some("1".to_string()), "env:LARP_DLSS_INT8" => Some("auto-int8".to_string()), _ => None };
        let back = fg_changes("xess", Some("2x"), &was_i8).unwrap();
        assert_eq!(ids(&back), "settings:frame_generator=Set(\"xess\") settings:frame_generation=Set(\"2x\") env:LARP_DLSS_INT8_FG=Default");
        // FSR with Reflex off: Reflex stays as the player left it
        assert!(!ids(&fg_changes("fsr", None, &off_reflex).unwrap()).contains("reflex"));
    }

    #[test]
    fn repair_keeps_the_players_frame_generation() {
        let ctx = fake("fgkeep", true);
        std::fs::write(ctx.settings(), "upscaler = dlss\nframe_generator = dlss\nframe_generation = 2x\nreflex = boost\n").unwrap();
        std::fs::write(ctx.menu(), "fg_backend = streamline\nmfg_unlocker = 0\nstyle = new\n").unwrap();
        let keep = fg_keep(&ctx);
        // the Intel profile re-run by a repair
        std::fs::write(ctx.settings(), "upscaler = xess\nframe_generator = xess\nframe_generation = 2x\nreflex = boost\n").unwrap();
        std::fs::write(ctx.menu(), "fg_backend = ngx\nmfg_unlocker = 0\nstyle = new\n").unwrap();
        fg_put_back(&ctx, &keep).unwrap();
        assert_eq!(std::fs::read_to_string(ctx.settings()).unwrap(), "upscaler = dlss\nframe_generator = dlss\nframe_generation = 2x\nreflex = boost\n");
        assert_eq!(std::fs::read_to_string(ctx.menu()).unwrap(), "fg_backend = streamline\nmfg_unlocker = 0\nstyle = new\n");
    }

    #[test]
    fn xess_then_dlss_puts_the_profile_menu_back() {
        let mut ctx = fake("fgback", true);
        ctx.builds = Some(vec!["U".to_string()]);
        ctx.native = Some(true);
        let menu = |ctx: &Ctx| {
            let m = std::fs::read_to_string(ctx.menu()).unwrap();
            (menu_get(&m, "fg_backend"), menu_get(&m, "mfg_unlocker"), menu_get(&m, "display_mode"))
        };
        let pick = |ctx: &Ctx, tech: &str, mult: &str| {
            let state = read_state(ctx);
            let cur = |id: &str| find(id).and_then(|o| current_value(ctx, o, state.as_ref()));
            apply(ctx, &fg_changes(tech, Some(mult), &cur).unwrap()).unwrap();
        };
        // the profile's DLSS-G through Streamline with the unlocker
        std::fs::write(ctx.menu(), "display_mode = borderless\nfg_backend = streamline\nmfg_unlocker = 1\n").unwrap();
        pick(&ctx, "xess", "2x");
        assert_eq!(menu(&ctx), (Some("ngx".into()), Some("0".into()), Some("borderless".into())));
        // XeSS -> DLSS: the two lines come back, nothing else changes
        pick(&ctx, "dlss", "3x");
        assert_eq!(menu(&ctx), (Some("streamline".into()), Some("1".into()), Some("borderless".into())));
        let s = std::fs::read_to_string(ctx.settings()).unwrap();
        assert_eq!((ini_get(&s, "frame_generator").as_deref(), ini_get(&s, "frame_generation").as_deref()), (Some("dlss"), Some("3x")));
        // DLSS -> XeSS -> DLSS INT8: the same way back, with the two start variables in the kit's record
        pick(&ctx, "xess", "2x");
        pick(&ctx, "dlss-int8", "2x");
        // the INT8 package and the MFG Unlocker do not run together: the unlocker goes off
        assert_eq!(menu(&ctx), (Some("streamline".into()), Some("0".into()), Some("borderless".into())));
        let env = env_choices(read_state(&ctx).as_ref());
        assert_eq!((env.get("LARP_DLSS_INT8").map(String::as_str), env.get("LARP_DLSS_INT8_FG").map(String::as_str)), (Some("auto-int8"), Some("1")));
        // DLSS INT8 -> FSR: the INT8 generation variable goes out, the menu stays
        pick(&ctx, "fsr", "4x");
        assert!(!env_choices(read_state(&ctx).as_ref()).contains_key("LARP_DLSS_INT8_FG"));
        assert_eq!(ini_get(&std::fs::read_to_string(ctx.settings()).unwrap(), "frame_generation").as_deref(), Some("2x"));
        assert_eq!(menu(&ctx).0.as_deref(), Some("streamline"));
        // the unlocker set by hand after XeSS is kept; the backend is Streamline for DLSS anyway
        pick(&ctx, "xess", "2x");
        let m = std::fs::read_to_string(ctx.menu()).unwrap();
        std::fs::write(ctx.menu(), menu_set(&m, "mfg_unlocker", "1")).unwrap();
        pick(&ctx, "dlss", "2x");
        assert_eq!(menu(&ctx), (Some("streamline".into()), Some("1".into()), Some("borderless".into())));
        // ngx left by a profile (no history of XeSS here) does not stay under DLSS: Streamline
        let fresh = fake("fgfresh", true);
        std::fs::write(fresh.menu(), "fg_backend = ngx\nmfg_unlocker = 0\n").unwrap();
        pick(&fresh, "dlss", "2x");
        assert_eq!(std::fs::read_to_string(fresh.menu()).unwrap(), "fg_backend = streamline\nmfg_unlocker = 0\n");
    }

    #[test]
    fn old_stream_numbers_are_judged_by_card_maker_and_pool() {
        // NVIDIA or Intel of 9000 MB or more: any number under the pool is old
        assert!(stale_stream_number("3200", 12288, "nvidia", false, 3977));
        assert!(stale_stream_number(" 3000 ", 10240, "intel", false, 6236));
        assert!(stale_stream_number("2500", 9000, "", false, 3977), "maker unknown: as NVIDIA");
        // at or above the pool it cuts nothing: left as it is
        assert!(!stale_stream_number("3977", 12288, "nvidia", false, 3977));
        assert!(!stale_stream_number("5000", 12288, "nvidia", false, 3977));
        // AMD: 3000 or less is the remedy for menus that close by themselves, above it is old
        assert!(!stale_stream_number("3000", 12288, "amd", false, 6236));
        assert!(!stale_stream_number("2500", 16368, "amd", false, 6236));
        assert!(stale_stream_number("3200", 12288, "amd", false, 6236));
        // under 9000 MB, integrated, default, garbage: never touched
        assert!(!stale_stream_number("2500", 8192, "nvidia", false, 3977));
        assert!(!stale_stream_number("3200", 16000, "intel", true, 3977));
        assert!(!stale_stream_number("default", 12288, "nvidia", false, 3977));
        assert!(!stale_stream_number("0", 12288, "nvidia", false, 3977));
        assert!(!stale_stream_number("abc", 12288, "nvidia", false, 3977));
    }

    #[test]
    fn the_stream_clean_up_runs_once_on_both_files_and_tells_the_player() {
        let ctx = fake("stream-mig", false);
        std::fs::write(ctx.larp.root.join("options.ini"), "; x\nframe_rate = 60\nstream_budget = 3200\n").unwrap();
        std::fs::write(ctx.menu(), "display_mode = borderless\nstream_budget = 3200\nstyle = new\n").unwrap();
        // card memory unknown: nothing, and it looks again next time
        assert!(migrate_stream_budget(&ctx, 0, "nvidia", false).is_none());
        assert!(!ctx.store.join(STREAM_MIGRATION_FILE).is_file());
        // a 12 GB NVIDIA (Series X here, pool 6236): both lines back to the default
        let note = migrate_stream_budget(&ctx, 12288, "nvidia", false).expect("cleaned");
        assert!(note.pt.contains("3200 MB") && !note.pt.contains('\u{2014}'));
        assert_eq!(file_key(&ctx, "options", "stream_budget"), Some(Some("default".into())));
        assert_eq!(file_key(&ctx, "menu", "stream_budget"), Some(None), "the F10 line taken out");
        assert!(std::fs::read_to_string(ctx.menu()).unwrap().contains("style = new"), "the rest of the menu stays");
        // the screen says it beside the row while the line stays at the default
        let st = status(&ctx, false, false);
        assert!(st.notes.get("options:stream_budget").is_some_and(|n| n.pt.contains("3200 MB")), "{:?}", st.notes);
        // once: a number the player writes after it stays
        put_file_key(&ctx, "options", "stream_budget", Some("3000")).unwrap();
        assert!(migrate_stream_budget(&ctx, 12288, "nvidia", false).is_none());
        assert_eq!(file_key(&ctx, "options", "stream_budget"), Some(Some("3000".into())));
        assert!(!status(&ctx, false, false).notes.get("options:stream_budget").is_some_and(|n| n.pt.contains("Voltou")), "no note once the player chose");
    }

    #[test]
    fn the_stream_clean_up_leaves_small_cards_and_the_amd_remedy() {
        // only the menu has a number (options.ini at default): still cleaned on a big card
        let ctx = fake("stream-mig-menu", false);
        std::fs::write(ctx.menu(), "stream_budget = 2500\n").unwrap();
        assert!(migrate_stream_budget(&ctx, 10240, "nvidia", false).is_some());
        assert_eq!(file_key(&ctx, "menu", "stream_budget"), Some(None));
        // an 8 GB card: nothing touched, but the clean-up is done for this PC
        let small = fake("stream-mig-8", false);
        std::fs::write(small.larp.root.join("options.ini"), "stream_budget = 2500\n").unwrap();
        assert!(migrate_stream_budget(&small, 8192, "nvidia", false).is_none());
        assert_eq!(file_key(&small, "options", "stream_budget"), Some(Some("2500".into())));
        assert!(small.store.join(STREAM_MIGRATION_FILE).is_file());
        // AMD 12 GB with 3000 (the remedy) in options.ini and 3500 in the menu: only the menu goes
        let amd = fake("stream-mig-amd", false);
        std::fs::write(amd.larp.root.join("options.ini"), "stream_budget = 3000\n").unwrap();
        std::fs::write(amd.menu(), "stream_budget = 3500\n").unwrap();
        assert!(migrate_stream_budget(&amd, 12288, "amd", false).is_some());
        assert_eq!(file_key(&amd, "options", "stream_budget"), Some(Some("3000".into())));
        assert_eq!(file_key(&amd, "menu", "stream_budget"), Some(None));
        // no options.ini (a folder not set up): nothing, not marked done
        let bare = fake("stream-mig-bare", false);
        std::fs::remove_file(bare.larp.root.join("options.ini")).unwrap();
        assert!(migrate_stream_budget(&bare, 12288, "nvidia", false).is_none());
        assert!(!bare.store.join(STREAM_MIGRATION_FILE).is_file());
    }

    #[test]
    fn stale_choices_are_the_old_caps_and_the_old_model() {
        let env: BTreeMap<String, String> = [
            ("LARP_ARENA_KEEP", "256"),
            ("LARP_RT_POSITIONS_MB", "384"),
            ("LARP_KEPT_MIPS_MB", "256"),
            ("LARP_DLSS_PRESET", "e"),
            ("LARP_FMA_SPLIT", "1"),
            ("LARP_DEFER_LISTS", "1"),
            ("LARP_NO_TEARING", "1"),
        ]
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
        let keys = |v: Vec<(String, String)>| v.into_iter().map(|(k, _)| k).collect::<Vec<_>>();
        // the split asked on stays on every card: the engine leaves it off by itself now
        assert_eq!(keys(stale_choices(&env)), ["LARP_ARENA_KEEP", "LARP_DLSS_PRESET", "LARP_KEPT_MIPS_MB", "LARP_RT_POSITIONS_MB"]);
        // the engine's own size or more, another model, the split off, words: the player's, kept
        let kept: BTreeMap<String, String> = [("LARP_ARENA_KEEP", "512"), ("LARP_RT_POSITIONS_MB", "1024"), ("LARP_KEPT_MIPS_MB", "2048"), ("LARP_DLSS_PRESET", "K"), ("LARP_FMA_SPLIT", "0"), ("LARP_ARENA_KEEP_X", "1")]
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        assert!(stale_choices(&kept).is_empty());
    }

    #[test]
    fn old_choices_are_cleaned_once_on_stage_v() {
        let state = r#"{"profile":"2-dlss-fg","choices":{"console":{"value":"series-s"},"env":{"LARP_ARENA_KEEP":"256","LARP_RT_POSITIONS_MB":"384","LARP_DLSS_PRESET":"E","LARP_FMA_SPLIT":"1","LARP_NO_TEARING":"1"}}}"#;
        let mut ctx = fake("choices-mig", true);
        std::fs::write(ctx.state(), state).unwrap();
        // not on stage V: nothing, not marked done
        ctx.builds = Some(vec!["U".to_string()]);
        assert!(migrate_old_choices(&ctx).is_none());
        assert!(!ctx.store.join(CHOICES_MIGRATION_FILE).is_file());
        ctx.builds = Some(["U", "V"].iter().map(|s| s.to_string()).collect());
        assert!(migrate_old_choices(&ctx).is_some());
        let left = env_choices(read_state(&ctx).as_ref());
        assert_eq!(left.into_iter().collect::<Vec<_>>(), [("LARP_FMA_SPLIT".to_string(), "1".to_string()), ("LARP_NO_TEARING".to_string(), "1".to_string())]);
        // the rest of the record stays, and a copy was made first
        let st = read_state(&ctx).unwrap();
        assert_eq!(st.get("profile").and_then(Value::as_str), Some("2-dlss-fg"));
        assert!(std::fs::read_dir(ctx.backups()).unwrap().flatten().any(|e| e.file_name().to_string_lossy().starts_with("state.json.")));
        let rec: ChoicesMigration = serde_json::from_str(&std::fs::read_to_string(ctx.store.join(CHOICES_MIGRATION_FILE)).unwrap()).unwrap();
        assert_eq!(rec.removed.get("LARP_ARENA_KEEP").map(String::as_str), Some("256"));
        assert_eq!(rec.removed.len(), 3);
        // once per PC: a value the player sets again stays
        std::fs::write(ctx.state(), r#"{"choices":{"env":{"LARP_ARENA_KEEP":"256"}}}"#).unwrap();
        assert!(migrate_old_choices(&ctx).is_none());
        assert_eq!(env_choices(read_state(&ctx).as_ref()).get("LARP_ARENA_KEEP").map(String::as_str), Some("256"));
        // only stale ones: the record is written, the kit's record untouched, no line
        let clean = fake("choices-mig-clean", true);
        let mut clean = clean;
        clean.builds = Some(vec!["V".to_string()]);
        std::fs::write(clean.state(), r#"{"choices":{"env":{"LARP_DLSS_PRESET":"K"}}}"#).unwrap();
        assert!(migrate_old_choices(&clean).is_none());
        assert!(clean.store.join(CHOICES_MIGRATION_FILE).is_file());
        assert_eq!(env_choices(read_state(&clean).as_ref()).get("LARP_DLSS_PRESET").map(String::as_str), Some("K"));
        // the last choice taken out drops the empty env object
        let last = fake("choices-mig-last", true);
        let mut last = last;
        last.builds = Some(vec!["V".to_string()]);
        std::fs::write(last.state(), r#"{"choices":{"console":{"value":"series-s"},"env":{"LARP_ARENA_KEEP":"128"}}}"#).unwrap();
        assert!(migrate_old_choices(&last).is_some());
        let st = read_state(&last).unwrap();
        assert!(st.get("choices").and_then(|c| c.get("env")).is_none() && st.get("choices").and_then(|c| c.get("console")).is_some());
        // no kit record yet: nothing, not marked done
        let bare = fake("choices-mig-bare", false);
        let mut bare = bare;
        bare.builds = Some(vec!["V".to_string()]);
        assert!(migrate_old_choices(&bare).is_none());
        assert!(!bare.store.join(CHOICES_MIGRATION_FILE).is_file());
    }

    #[test]
    fn stage_v_does_not_pass_the_variables_it_never_reads() {
        let v: Vec<String> = ["C", "D", "E", "F", "J", "I", "Z", "U", "rc4", "V"].iter().map(|s| s.to_string()).collect();
        let u: Vec<String> = ["C", "D", "E", "F", "J", "I", "Z", "U", "rc4"].iter().map(|s| s.to_string()).collect();
        // stage U's minimum anisotropy and the old vehicle and stream rows: none reaches the engine on V
        for var in ["LARP_ANISOTROPY", "LARP_SECONDARY_BIAS", "LARP_VRS", "LARP_FSR_VERSION", "LARP_REFLEX_SLEEP", "LARP_PAGER_BACKOFF"] {
            let o = all().iter().find(|o| o.var() == var).unwrap_or_else(|| panic!("{var} in the catalog"));
            assert!(o.not_builds.iter().any(|b| b == "V"), "{var}");
            assert!(!o.fits(&v), "{var}: not on stage V");
        }
        assert!(all().iter().find(|o| o.var() == "LARP_ANISOTROPY").unwrap().fits(&u));
        // what stage V reads is still passed
        for var in ["LARP_ARENA_KEEP", "LARP_RT_POSITIONS_MB", "LARP_DLSS_PRESET", "LARP_FMA_SPLIT", "LARP_DEFER_LISTS", "LARP_LOADING_SCREEN", "LARP_WEATHER_FIX", "LARP_NO_TEARING", "LARP_DLSS_INT8"] {
            let o = all().iter().find(|o| o.var() == var && o.store.as_deref() == Some("env")).unwrap_or_else(|| panic!("{var} in the catalog"));
            assert!(o.fits(&v), "{var}: read on stage V");
        }
        let chosen: BTreeMap<String, String> = [("LARP_ANISOTROPY".to_string(), "16".to_string()), ("LARP_DEFER_LISTS".to_string(), "1".to_string())].into_iter().collect();
        assert_eq!(launch_env_of(chosen, true, &v), [("LARP_DEFER_LISTS".to_string(), "1".to_string())]);
    }

    #[test]
    fn stage_v_gets_none_of_the_dead_heap_mesh_and_interface_variables() {
        // stage V stands on U (and on Z, I, J... below it): its tokens carry U and Z too
        let v: Vec<String> = ["C", "D", "E", "F", "J", "I", "Z", "U", "V"].iter().map(|s| s.to_string()).collect();
        let u: Vec<String> = ["C", "D", "E", "F", "J", "I", "Z", "U"].iter().map(|s| s.to_string()).collect();
        for var in ["LARP_HEAP_MB", "LARP_TEXHEAP_MB", "LARP_TEXHEAP_SIZED", "LARP_TEXHEAP_COMMITTED", "LARP_TILE_HEAPS", "LARP_STREAM_CATEGORIES_ONLY", "LARP_MESH_FOLD32", "LARP_XEFG_HUDLESS", "LARP_VIEW_HEAP"] {
            let o = all().iter().find(|o| o.var() == var).unwrap_or_else(|| panic!("{var} in the catalog"));
            assert_eq!(o.not_builds, vec!["V".to_string()], "{var}");
            assert!(!o.fits(&v), "{var}: not on stage V");
            assert!(o.fits(&u), "{var}: still on stage U");
        }
        // the start's automatic variables: on V only what it reads (no folded mesh shaders, no HUD-less fallback)
        let auto_v = auto_env_of(&[], 16.0, true, true, &v);
        assert!(!auto_v.iter().any(|(k, _)| k == "LARP_MESH_FOLD32" || k == "LARP_XEFG_HUDLESS"), "{auto_v:?}");
        let auto_u = auto_env_of(&[], 16.0, true, true, &u);
        assert!(auto_u.iter().any(|(k, _)| k == "LARP_MESH_FOLD32"), "{auto_u:?}");
        // a recorded choice of one of them is not passed on V either
        let chosen: BTreeMap<String, String> = [("LARP_HEAP_MB".to_string(), "192".to_string()), ("LARP_MESH_FOLD32".to_string(), "1".to_string())].into_iter().collect();
        assert!(launch_env_of(chosen.clone(), true, &v).is_empty());
        assert_eq!(launch_env_of(chosen, true, &u).len(), 2);
    }
}
