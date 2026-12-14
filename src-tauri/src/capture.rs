//! Capture and overlay programs open when Jogar is clicked (OBS, RivaTuner, TikTok LIVE Studio,
//! Medal): they hook into the game's picture and can close it (the 5060 Ti crash of 14/12 had OBS's
//! graphics-hook64.dll on the frame-generation thread). Jogar never waits for this: the game starts
//! and the screen shows a calm notice with how to avoid it (OBS: Captura de janela instead of Captura
//! de jogo). Each program can be silenced for good (`prefs.capture_quiet`).

/// Process images (lower case) and the program each one is, with the ids of the crash card
/// (`crash::outsider_text`, i18n `crash.outside`).
pub const PROGRAMS: &[(&str, &str)] = &[
    ("obs64.exe", "obs"),
    ("obs32.exe", "obs"),
    ("rtss.exe", "rtss"),
    ("tiktok live studio.exe", "tiktok"),
    ("tiktoklivestudio.exe", "tiktok"),
    ("medal.exe", "medal"),
];

/// Whether `id` is one of [`PROGRAMS`]' programs.
pub fn known(id: &str) -> bool {
    PROGRAMS.iter().any(|(_, p)| *p == id)
}

/// The programs of [`PROGRAMS`] among `procs` (process image names, any case), each once in the
/// table's order, without those in `quiet`.
pub fn found_in(procs: &[String], quiet: &[String]) -> Vec<&'static str> {
    let mut out: Vec<&'static str> = Vec::new();
    for (exe, id) in PROGRAMS {
        if out.contains(id) || quiet.iter().any(|q| q == id) {
            continue;
        }
        if procs.iter().any(|p| p.trim().eq_ignore_ascii_case(exe)) {
            out.push(id);
        }
    }
    out
}

/// The capture programs open now and not silenced.
pub fn open_now() -> Vec<&'static str> {
    let procs: Vec<String> = crate::sys::processes().into_iter().map(|p| p.exe).collect();
    found_in(&procs, &crate::prefs::load().capture_quiet)
}

/// `quiet` with `id` added once (unknown ids are refused).
pub fn quieted(mut quiet: Vec<String>, id: &str) -> Result<Vec<String>, String> {
    if !known(id) {
        return Err("Programa desconhecido.".into());
    }
    if !quiet.iter().any(|q| q == id) {
        quiet.push(id.to_string());
    }
    Ok(quiet)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    #[test]
    fn capture_programs_found_once_and_silenced_per_program() {
        let procs = s(&["explorer.exe", "OBS64.EXE", "obs32.exe", "RTSS.exe", "TikTok LIVE Studio.exe", "Medal.exe", "Discord.exe"]);
        assert_eq!(found_in(&procs, &[]), ["obs", "rtss", "tiktok", "medal"]);
        assert_eq!(found_in(&procs, &s(&["obs", "medal"])), ["rtss", "tiktok"]);
        assert!(found_in(&s(&["explorer.exe", "obs-browser-page.exe", "MSIAfterburner.exe"]), &[]).is_empty());
        assert_eq!(found_in(&s(&["TikTokLIVEStudio.exe"]), &[]), ["tiktok"]);
        // every id has the crash card's words
        for (_, id) in PROGRAMS {
            assert_ne!(crate::crash::outsider_text(id).0, "mod de fora", "{id}");
        }
    }

    #[test]
    fn quiet_list_takes_known_programs_once() {
        let q = quieted(Vec::new(), "obs").unwrap();
        assert_eq!(quieted(q.clone(), "obs").unwrap(), ["obs"]);
        assert_eq!(quieted(q, "rtss").unwrap(), ["obs", "rtss"]);
        assert!(quieted(Vec::new(), "calc").is_err());
    }
}
