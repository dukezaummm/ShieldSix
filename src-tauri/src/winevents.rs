//! Windows' own events around the moment the game went down, for the crash report: the video
//! drivers (nvlddmkm, amdkmdag, amdkmdap, igfx, Display: TDR and resets), WHEA (hardware errors)
//! and the LiveKernelEvent reports of Windows Error Reporting (a driver that stopped answering).
//! A crash that is a driver reset or a hardware error reads differently from a crash of the game.
//!
//! The idea, the providers and the window (10 min before, 2 min after) are Kelvaroq 0.3.1's
//! (launcher/WindowsEvents.cs:17-151, GPL-3.0-or-later), rewritten here on `wevtutil` (rendered
//! XML: the fields have the same names in every Windows language). Read only: the two logs are read
//! at the same time, each given 10 s, so the section never waits much more than that.

use chrono::{DateTime, Duration, Utc};

/// The System log's providers read.
pub const DRIVERS: &[&str] = &["nvlddmkm", "amdkmdag", "amdkmdap", "igfx", "igfxn", "Display", "Microsoft-Windows-WHEA-Logger"];
const REPORTING: &str = "Windows Error Reporting";
/// Events kept in the report (the nearest the moment when there are more).
pub const MOST: usize = 50;
const TEXT_MOST: usize = 400;

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub provider: String,
    pub id: u32,
    pub level: u8,
    /// `SystemTime` as Windows writes it (UTC, ISO 8601).
    pub time: String,
    pub text: String,
}

fn iso(t: DateTime<Utc>) -> String {
    t.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// The two XPath queries (System drivers, Application LiveKernelEvent reports) for the window.
pub fn queries(moment: DateTime<Utc>) -> (String, String) {
    let window = format!("TimeCreated[@SystemTime>='{}' and @SystemTime<='{}']", iso(moment - Duration::minutes(10)), iso(moment + Duration::minutes(2)));
    let names = DRIVERS.iter().map(|d| format!("Provider[@Name='{d}']")).collect::<Vec<_>>().join(" or ");
    (format!("*[System[({names}) and {window}]]"), format!("*[System[Provider[@Name='{REPORTING}'] and (EventID=1001) and {window}]]"))
}

fn unescape(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        o.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
            o.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let ch = match name {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "amp" => Some('&'),
            n if n.starts_with("#x") || n.starts_with("#X") => u32::from_str_radix(&n[2..], 16).ok().and_then(char::from_u32),
            n if n.starts_with('#') => n[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                o.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                o.push('&');
                rest = &rest[1..];
            }
        }
    }
    o.push_str(rest);
    o
}

/// The value of `attr` in the first `<tag ...>` of `xml`.
fn attr(xml: &str, tag: &str, attr: &str) -> Option<String> {
    let at = xml.find(&format!("<{tag} "))?;
    let head = &xml[at..at + xml[at..].find('>')?];
    let key = format!("{attr}=");
    let v = &head[head.find(&key)? + key.len()..];
    let q = v.chars().next()?;
    let v = &v[1..];
    Some(unescape(&v[..v.find(q)?]))
}

/// The text of the first `<tag>..</tag>` (or `<tag attr..>..</tag>`) of `xml`.
fn inner<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = [format!("<{tag}>"), format!("<{tag} ")].into_iter().filter_map(|o| xml.find(&o)).min()?;
    let start = open + xml[open..].find('>')? + 1;
    if xml[open..start].ends_with("/>") {
        return None;
    }
    let end = start + xml[start..].find(&format!("</{tag}>"))?;
    Some(&xml[start..end])
}

/// The events of `wevtutil qe .. /f:RenderedXml` output (one `<Event>` after another).
pub fn parse(xml: &str) -> Vec<Event> {
    let mut out = Vec::new();
    for part in xml.split("<Event ").skip(1) {
        let e = format!("<Event {part}");
        let Some(provider) = attr(&e, "Provider", "Name") else { continue };
        let Some(time) = attr(&e, "TimeCreated", "SystemTime") else { continue };
        let id = inner(&e, "EventID").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let level = inner(&e, "Level").and_then(|v| v.trim().parse().ok()).unwrap_or(0);
        let text = match inner(&e, "Message").map(unescape).filter(|m| !m.trim().is_empty()) {
            Some(m) => m,
            None => e
                .split("<Data")
                .skip(1)
                .filter_map(|d| {
                    let s = d.find('>')? + 1;
                    if d[..s].ends_with("/>") {
                        return None;
                    }
                    Some(unescape(&d[s..d.find("</Data>")?]))
                })
                .filter(|v| !v.trim().is_empty())
                .collect::<Vec<_>>()
                .join("; "),
        };
        out.push(Event { provider, id, level, time, text });
    }
    out
}

fn level_name(l: u8) -> &'static str {
    match l {
        1 => "critico",
        2 => "erro",
        3 => "aviso",
        0 | 4 => "info",
        _ => "outro",
    }
}

/// One line, at most `n` chars.
fn one_line(s: &str, n: usize) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= n {
        flat
    } else {
        flat.chars().take(n).collect::<String>() + " [cortado]"
    }
}

/// The report's section from what was read: a summary line (each provider/id once, with its count),
/// then the events (Windows Error Reporting ones only when they are a LiveKernelEvent), the nearest
/// [`MOST`] to the moment in time order.
pub fn describe(read: Vec<Event>, moment: DateTime<Utc>) -> String {
    let mut ev: Vec<Event> = read.into_iter().filter(|e| e.provider != REPORTING || e.text.to_ascii_lowercase().contains("livekernelevent")).collect();
    ev.sort_by(|a, b| a.time.cmp(&b.time));
    let mut kinds: Vec<(String, usize)> = Vec::new();
    for e in &ev {
        let k = format!("{} {}", e.provider, e.id);
        match kinds.iter_mut().find(|(n, _)| *n == k) {
            Some((_, c)) => *c += 1,
            None => kinds.push((k, 1)),
        }
    }
    let mut o = String::new();
    let summary = if kinds.is_empty() {
        "nenhum".to_string()
    } else {
        kinds.iter().map(|(k, c)| if *c > 1 { format!("{k} (x{c})") } else { k.clone() }).collect::<Vec<_>>().join("; ")
    };
    o.push_str(&format!("resumo: {summary}\n"));
    o.push_str(&format!("janela: {} a {} (o momento {})\n", iso(moment - Duration::minutes(10)), iso(moment + Duration::minutes(2)), iso(moment)));
    let total = ev.len();
    if total > MOST {
        let dist = |e: &Event| DateTime::parse_from_rfc3339(&e.time).map(|t| (t.with_timezone(&Utc) - moment).num_milliseconds().abs()).unwrap_or(i64::MAX);
        let mut near: Vec<(usize, i64)> = ev.iter().enumerate().map(|(i, e)| (i, dist(e))).collect();
        near.sort_by_key(|(i, d)| (*d, *i));
        let mut keep: Vec<usize> = near.into_iter().take(MOST).map(|(i, _)| i).collect();
        keep.sort_unstable();
        ev = keep.into_iter().map(|i| ev[i].clone()).collect();
        o.push_str(&format!("eventos: {MOST} de {total}, os mais perto do momento\n"));
    } else {
        o.push_str(&format!("eventos: {total}\n"));
    }
    for e in &ev {
        o.push_str(&format!("{} {} {} {}: {}\n", e.time, level_name(e.level), e.provider, e.id, one_line(&e.text, TEXT_MOST)));
    }
    o
}

#[cfg(windows)]
fn query(log: &str, q: &str) -> Result<String, String> {
    use std::os::windows::process::CommandExt;
    let exe = std::env::var_os("SystemRoot").map(|r| std::path::PathBuf::from(r).join("System32").join("wevtutil.exe")).unwrap_or_else(|| "wevtutil.exe".into());
    let mut c = std::process::Command::new(exe);
    // newest first (/rd:true): when the window holds more than the 500 read (a burst of corrected
    // hardware errors), the ones kept are those up to the moment, not the window's first minutes
    c.args(["qe", log, &format!("/q:{q}"), "/f:RenderedXml", "/rd:true", "/c:500"]).creation_flags(crate::larp::CREATE_NO_WINDOW);
    let out = crate::game::output_own(&mut c, std::time::Duration::from_secs(10)).map_err(|e| match e.kind() {
        std::io::ErrorKind::TimedOut => "o wevtutil demorou mais de 10 s e foi interrompido".to_string(),
        _ => e.to_string(),
    })?;
    if !out.status.success() {
        let why = String::from_utf8_lossy(&out.stderr).trim().chars().take(120).collect::<String>();
        return Err(if why.is_empty() { format!("codigo {}", out.status.code().unwrap_or(-1)) } else { why });
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[cfg(not(windows))]
fn query(_log: &str, _q: &str) -> Result<String, String> {
    Err("so no Windows".into())
}

/// The section for the report around `moment` (when the game went down): never fails, a line
/// saying why when a log could not be read.
pub fn read_around(moment: DateTime<Utc>) -> String {
    let (sys_q, app_q) = queries(moment);
    let mut events = Vec::new();
    let mut notes = Vec::new();
    // both logs at once: two reads one after the other could hold the caller 20 s
    let read = std::thread::scope(|s| {
        let app = s.spawn(|| query("Application", &app_q));
        let sys = query("System", &sys_q);
        [("System", sys), ("Application", app.join().unwrap_or_else(|_| Err("falha ao ler".into())))]
    });
    for (log, r) in read {
        match r {
            Ok(x) => events.extend(parse(&x)),
            Err(e) => notes.push(format!("log {log}: nao lido ({e})")),
        }
    }
    let mut o = describe(events, moment);
    for n in notes {
        o.push_str(&n);
        o.push('\n');
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    const XML: &str = r#"<Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name='nvlddmkm'/><EventID Qualifiers='49322'>153</EventID><Level>2</Level><TimeCreated SystemTime='2026-12-10T02:00:05.1234567Z'/></System><EventData><Data>\Device\Video3</Data><Data>Error occurred on GPUID: 100</Data></EventData><RenderingInfo Culture='pt-BR'><Message>O driver de v&#237;deo foi reiniciado &amp; recuperado.</Message></RenderingInfo></Event><Event xmlns='http://schemas.microsoft.com/win/2004/08/events/event'><System><Provider Name="Windows Error Reporting"/><EventID>1001</EventID><Level>4</Level><TimeCreated SystemTime="2026-12-10T02:00:09.0000000Z"/></System><EventData><Data Name="x">LiveKernelEvent</Data><Data>141</Data><Data/></EventData></Event><Event xmlns='x'><System><Provider Name='Windows Error Reporting'/><EventID>1001</EventID><Level>4</Level><TimeCreated SystemTime='2026-12-10T02:00:10.0000000Z'/></System><EventData><Data>APPCRASH</Data></EventData></Event>"#;

    #[test]
    fn rendered_xml_read_in_any_language() {
        let e = parse(XML);
        assert_eq!(e.len(), 3);
        assert_eq!((e[0].provider.as_str(), e[0].id, e[0].level), ("nvlddmkm", 153, 2));
        assert_eq!(e[0].time, "2026-12-10T02:00:05.1234567Z");
        assert!(e[0].text.contains("reiniciado & recuperado"));
        assert_eq!(e[1].provider, "Windows Error Reporting");
        assert_eq!(e[1].text, "LiveKernelEvent; 141");
    }

    #[test]
    fn the_section_keeps_driver_resets_and_live_kernel_events_only() {
        let moment = DateTime::parse_from_rfc3339("2026-12-10T02:00:30Z").unwrap().with_timezone(&Utc);
        let t = describe(parse(XML), moment);
        assert!(t.starts_with("resumo: nvlddmkm 153; Windows Error Reporting 1001\n"), "{t}");
        assert!(t.contains("eventos: 2\n"));
        assert!(t.contains("erro nvlddmkm 153: O driver de vídeo foi reiniciado & recuperado."));
        assert!(!t.contains("APPCRASH"));
        assert!(!t.contains('\u{2014}'));
        let none = describe(Vec::new(), moment);
        assert!(none.starts_with("resumo: nenhum\n") && none.contains("eventos: 0\n"));
    }

    #[test]
    fn many_events_keep_the_nearest_the_moment() {
        let moment = DateTime::parse_from_rfc3339("2026-12-10T02:00:00Z").unwrap().with_timezone(&Utc);
        let ev: Vec<Event> = (0..60)
            .map(|i| Event { provider: "Display".into(), id: 4101, level: 3, time: iso(moment - Duration::seconds(i * 5)), text: format!("n{i}") })
            .collect();
        let t = describe(ev, moment);
        assert!(t.contains("eventos: 50 de 60"));
        assert!(t.contains(": n0\n") && t.contains(": n49\n") && !t.contains(": n50\n"));
        assert!(t.starts_with("resumo: Display 4101 (x60)\n"));
    }

    #[test]
    fn the_query_names_every_provider_and_the_window() {
        let moment = DateTime::parse_from_rfc3339("2026-12-10T02:00:00Z").unwrap().with_timezone(&Utc);
        let (s, a) = queries(moment);
        for d in DRIVERS {
            assert!(s.contains(&format!("Provider[@Name='{d}']")));
        }
        assert!(s.contains("@SystemTime>='2026-12-10T01:50:00.000Z'") && s.contains("@SystemTime<='2026-12-10T02:02:00.000Z'"));
        assert!(a.contains("Windows Error Reporting") && a.contains("EventID=1001"));
    }
}
