//! Guard for the text the player reads: no backstage words on screen. The option catalog the UI shows
//! (data/larp-opcoes-ui.json, its visible fields) and every UI string literal in src (i18n and pages;
//! mocks, tests and the owner's banners left out) must not carry a start variable name (LARP_*), the
//! word env, the package scripts, who-overrides-whom wording, test-status wording, the game's names
//! or the long dash. Only tests live here.

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use std::path::{Path, PathBuf};

    /// Lowercase terms; `true` = whole word only (a letter, digit or _ on either side means no match),
    /// `false` = anywhere. "testad" catches testado/testada/testados.
    const BANNED: &[(&str, bool)] = &[
        ("larp_", false),
        ("env", true),
        ("launch.ps1", false),
        ("medir.ps1", false),
        ("precedência", false),
        ("precedencia", false),
        ("precedence", false),
        ("quem vence", false),
        ("who wins", false),
        ("testad", false),
        ("tested", true),
        ("untested", true),
        ("a confirmar", true),
        ("não verificad", false),
        ("nao verificad", false),
        ("unverified", true),
        ("gta", true),
        ("grand theft", false),
        ("rockstar", false),
        ("lucia", true),
        ("leonida", false),
        ("\u{2014}", false),
        // file names, folders and error codes (the owner's rule: no path, file or code on screen)
        ("device lost", false),
        ("docs/", false),
    ];

    /// File endings: a match needs a name before the dot and no letter after the ending
    /// (settings.ini, nvngx_dlss.dll, play.log; ".initial" or "1.0" are fine).
    const FILE_ENDS: &[&str] = &[".ini", ".dll", ".asi", ".exe", ".ps1", ".log", ".json", ".toml", ".pdb"];
    /// Folder prefixes of the game and kit (bin\dlss, mods\, data\7952987A).
    const FOLDERS: &[&str] = &["bin\\", "mods\\", "data\\", "installer\\", "backups\\", "duke-larp-xess"];

    fn word(c: Option<char>) -> bool {
        c.is_some_and(|c| c.is_alphanumeric() || c == '_')
    }

    /// Names the player needs to see as they are: the game's program in their own copy (how they
    /// recognize the folder to pick).
    const ALLOWED: &[&str] = &["game_scarlett_master.exe"];

    /// The banned term found in `text`, if any.
    fn banned(text: &str) -> Option<&'static str> {
        let mut low = text.to_lowercase();
        for a in ALLOWED {
            low = low.replace(a, "");
        }
        for &(term, whole) in BANNED {
            let mut from = 0;
            while let Some(i) = low[from..].find(term) {
                let at = from + i;
                let end = at + term.len();
                // "testad" only at a word start (contestado is fine)
                let start_ok = !word(low[..at].chars().next_back());
                let ok = if whole { start_ok && !word(low[end..].chars().next()) } else { term != "testad" || start_ok };
                if ok {
                    return Some(term);
                }
                from = at + term.chars().next().map_or(1, char::len_utf8);
            }
        }
        for &end in FILE_ENDS {
            let mut from = 0;
            while let Some(i) = low[from..].find(end) {
                let at = from + i;
                let before = low[..at].chars().next_back();
                if before.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '*') && !word(low[at + end.len()..].chars().next()) {
                    return Some(end);
                }
                from = at + 1;
            }
        }
        for &dir in FOLDERS {
            let mut from = 0;
            while let Some(i) = low[from..].find(dir) {
                let at = from + i;
                if !word(low[..at].chars().next_back()) {
                    return Some(dir);
                }
                from = at + 1;
            }
        }
        // error codes and addresses: 0x and three or more hex digits (0x887A0005)
        let b = low.as_bytes();
        for i in 0..b.len().saturating_sub(4) {
            if b[i] == b'0' && b[i + 1] == b'x' && (i == 0 || !b[i - 1].is_ascii_alphanumeric()) && b[i + 2..].iter().take_while(|c| c.is_ascii_hexdigit()).count() >= 3 {
                return Some("0x");
            }
        }
        None
    }

    fn visible_fields(o: &Value) -> Vec<(String, &Value)> {
        let mut out = Vec::new();
        for f in ["label", "desc", "def", "apply", "gpu", "f10", "risk", "conf", "note", "nativeNote"] {
            if let Some(v) = o.get(f).filter(|v| !v.is_null()) {
                out.push((f.to_string(), v));
            }
        }
        if let Some(imp) = o.get("impact").and_then(Value::as_object) {
            for (k, v) in imp.iter().filter(|(_, v)| !v.is_null()) {
                out.push((format!("impact.{k}"), v));
            }
        }
        out
    }

    /// Comments out, then the string literals ("", '', and `` with the ${...} parts dropped) with
    /// their line. A literal with no space is a key or an id, not text, and is left out.
    fn literals(src: &str) -> Vec<(usize, String)> {
        let c: Vec<char> = src.chars().collect();
        let (mut i, mut line, mut out) = (0usize, 1usize, Vec::new());
        let at = |i: usize| c.get(i).copied();
        while i < c.len() {
            let ch = c[i];
            if ch == '\n' {
                line += 1;
                i += 1;
            } else if ch == '/' && at(i + 1) == Some('/') {
                while i < c.len() && c[i] != '\n' {
                    i += 1;
                }
            } else if ch == '/' && at(i + 1) == Some('*') {
                i += 2;
                while i < c.len() && !(c[i] == '*' && at(i + 1) == Some('/')) {
                    if c[i] == '\n' {
                        line += 1;
                    }
                    i += 1;
                }
                i += 2;
            } else if ch == '"' || ch == '\'' || ch == '`' {
                let (start, mut s) = (line, String::new());
                i += 1;
                while i < c.len() && c[i] != ch && (ch == '`' || c[i] != '\n') {
                    if c[i] == '\\' {
                        s.push(c[i]);
                        i += 1;
                    } else if ch == '`' && c[i] == '$' && at(i + 1) == Some('{') {
                        let mut depth = 0;
                        while i < c.len() {
                            match c[i] {
                                '{' => depth += 1,
                                '}' => {
                                    depth -= 1;
                                    if depth == 0 {
                                        break;
                                    }
                                }
                                '\n' => line += 1,
                                _ => {}
                            }
                            i += 1;
                        }
                        s.push(' ');
                        i += 1;
                        continue;
                    }
                    if let Some(&x) = c.get(i) {
                        if x == '\n' {
                            line += 1;
                        }
                        s.push(x);
                    }
                    i += 1;
                }
                i += 1;
                if s.trim().contains(' ') {
                    out.push((start, s));
                }
            } else {
                i += 1;
            }
        }
        out
    }

    fn ui_sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_lowercase();
            if p.is_dir() {
                ui_sources(&p, out);
            } else if (name.ends_with(".ts") || name.ends_with(".tsx"))
                && !name.contains("mock")
                && !name.contains(".test.")
                && name != "banners.ts"
                // only regexes and path handling, no text of its own (the parser reads regexes badly)
                && name != "kittext.ts"
                // the exported report for the team (a file, not the screen): it names the logs it quotes
                && name != "mdexport.ts"
            {
                out.push(p);
            }
        }
    }

    #[test]
    fn the_matcher_catches_the_words_and_spares_the_rest() {
        assert_eq!(banned("Use LARP_HDR=1"), Some("larp_"));
        assert_eq!(banned("o env vence"), Some("env"));
        assert_eq!(banned("Quem vence: F10"), Some("quem vence"));
        assert_eq!(banned("já testado"), Some("testad"));
        assert_eq!(banned("Not verified, untested"), Some("untested"));
        assert_eq!(banned("abre o GTA"), Some("gta"));
        assert_eq!(banned("a \u{2014} b"), Some("\u{2014}"));
        assert_eq!(banned("pelo launch.ps1"), Some("launch.ps1"));
        assert_eq!(banned("Esses valores já estavam no settings.ini"), Some(".ini"));
        assert_eq!(banned("Device Lost (0x887A0005)"), Some("device lost"));
        assert_eq!(banned("erro 0x887E0003 da placa"), Some("0x"));
        assert_eq!(banned("copie para bin\\D3D12"), Some("bin\\"));
        assert_eq!(banned("Pasta do SDL3.dll"), Some(".dll"));
        assert_eq!(banned("G (Classic PC, docs/controls.example.ini)"), Some("docs/"));
        for fine in ["environment", "contestado", "Lucian", "envio", "opção de abertura", "attested", "versão 1.0.2.1", "3840x2160", ".initial", "binário"] {
            assert_eq!(banned(fine), None, "{fine}");
        }
        let l = literals("const a = \"um texto\"; // LARP_X comentario\n/* launch.ps1 */ const b = `x ${env.name} y`; const c = 'id';");
        assert_eq!(l.iter().map(|(_, s)| s.as_str()).collect::<Vec<_>>(), vec!["um texto", "x   y"]);
    }

    #[test]
    fn option_texts_on_screen_have_no_backstage_words() {
        let ui: Value = serde_json::from_str(include_str!("../data/larp-opcoes-ui.json")).unwrap();
        let mut bad = Vec::new();
        for o in ui["options"].as_array().unwrap() {
            for (f, v) in visible_fields(o) {
                for lang in ["pt", "en"] {
                    if let Some(t) = v.get(lang).and_then(Value::as_str) {
                        if let Some(term) = banned(t) {
                            bad.push(format!("{} {f}.{lang} [{term}]: {t}", o["id"]));
                        }
                    }
                }
            }
        }
        for g in ui["groups"].as_array().unwrap() {
            for lang in ["pt", "en"] {
                if let Some(term) = g[lang].as_str().and_then(banned) {
                    bad.push(format!("grupo [{term}]: {}", g[lang]));
                }
            }
        }
        assert!(bad.is_empty(), "{} texto(s) de bastidor (larp-opcoes-jogador.json):\n{}", bad.len(), bad.join("\n"));
    }

    #[test]
    fn ui_strings_have_no_backstage_words() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("src");
        let mut files = Vec::new();
        ui_sources(&src, &mut files);
        assert!(files.iter().any(|p| p.ends_with("pt.ts")) && files.iter().any(|p| p.ends_with("Options.tsx")), "{files:?}");
        let mut bad = Vec::new();
        for p in &files {
            let text = std::fs::read_to_string(p).unwrap();
            for (line, s) in literals(&text) {
                if let Some(term) = banned(&s) {
                    bad.push(format!("{}:{line} [{term}]: {}", p.strip_prefix(&src).unwrap_or(p).display(), s.chars().take(120).collect::<String>()));
                }
            }
        }
        assert!(bad.is_empty(), "{} texto(s) de bastidor na UI:\n{}", bad.len(), bad.join("\n"));
    }
}
