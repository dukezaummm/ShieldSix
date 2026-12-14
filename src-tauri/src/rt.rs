//! The launcher's "Ray tracing" choice (prefs.json `rt_mode`): Automático (the default), Ligado or
//! Desligado, reconciled into settings.ini (and the stage U start variable `LARP_RT`) by the options
//! writer, so every write keeps its copy of the file and its Undo.
//!
//! - Automático follows settings.ini `upscaler_mode`: native, ultra quality and quality keep ray
//!   tracing at the console's values (what Automático itself lowered goes back); balanced,
//!   performance and ultra performance (and the game's own mode, performance) put the sun's ray-traced
//!   shadows (`rt_directional_shadows`) at low, the lowest step the game takes (its list has no off),
//!   and leave every other row as it is: `rt_local_shadows` stays (never under low, which the game's
//!   list cannot go under either), so interiors keep their light.
//! - Ligado: the four ray-traced rows at the console's values (`default`) and no `LARP_RT`, once,
//!   when the mode is picked; a row changed by hand after that is the player's and every Jogar
//!   leaves it as it is.
//! - Desligado: `LARP_RT=off` where the build reads it (stage U and the stages made on it: the ray
//!   tracing structures are not built), the sun's and local lights' shadows at low, distant lights and
//!   moving shadows off. The screen warns that some interiors may light wrong.
//!
//! What a change replaced is kept in `<store>\rt-auto.json`, so going back puts the player's own value
//! back, only while the row still holds what this module wrote (a value changed since, in the F10 menu
//! or the options page, is the player's: it is left alone and never lowered again until the mode or
//! the upscaler's mode moves it).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::options::{self, Ctx, Op};

pub const DIRECTIONAL: &str = "settings:rt_directional_shadows";
pub const LOCAL: &str = "settings:rt_local_shadows";
pub const LOD: &str = "settings:rt_lod_light_shadows";
pub const DYNAMIC: &str = "settings:rt_dynamic_shadows";
pub const ENV: &str = "env:LARP_RT";
/// The rows this module may write, in order.
pub const ROWS: [&str; 5] = [DIRECTIONAL, LOCAL, LOD, DYNAMIC, ENV];

/// The modes prefs.json keeps (anything else reads as `auto`).
pub const MODES: [&str; 3] = ["auto", "on", "off"];

/// A known mode, else `auto`.
pub fn normal_mode(m: &str) -> &'static str {
    MODES.iter().find(|x| x.eq_ignore_ascii_case(m.trim())).copied().unwrap_or("auto")
}

/// Whether Automático lowers ray tracing for this upscaler and mode: an upscaler on (anything but
/// `off`) in balanced, performance or ultra performance, or in the game's own mode (performance).
pub fn auto_lowers(upscaler: Option<&str>, mode: Option<&str>) -> bool {
    if upscaler.is_some_and(|u| u.trim().eq_ignore_ascii_case("off")) {
        return false;
    }
    match mode.map(|m| m.trim().to_ascii_lowercase()) {
        None => true,
        Some(m) => matches!(m.as_str(), "" | "default" | "balanced" | "performance" | "ultra performance"),
    }
}

/// What this module replaced and wrote, per row (`rt-auto.json`).
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
pub struct Mem {
    /// The value before this module's first change (None: not set / the game's own).
    #[serde(default)]
    pub saved: BTreeMap<String, Option<String>>,
    /// What this module wrote last.
    #[serde(default)]
    pub wrote: BTreeMap<String, String>,
    /// Rows the player changed after this module wrote them: left alone until the target moves.
    #[serde(default)]
    pub manual: Vec<String>,
    /// The target the last reconcile aimed at (`low`, `off`, `full`, `on`): a new one clears `manual`.
    #[serde(default)]
    pub target: String,
}

/// The target of each row: Some(value) to hold, None to give back what this module replaced.
fn targets(mode: &str, lowers: bool, env_ok: bool) -> (&'static str, Vec<(&'static str, Option<&'static str>)>) {
    match normal_mode(mode) {
        "off" => {
            let mut t = vec![(DIRECTIONAL, Some("low")), (LOCAL, Some("low")), (LOD, Some("off")), (DYNAMIC, Some("off"))];
            if env_ok {
                t.push((ENV, Some("off")));
            }
            ("off", t)
        }
        "on" => ("on", Vec::new()),
        _ if lowers => ("low", vec![(DIRECTIONAL, Some("low")), (LOCAL, None), (LOD, None), (DYNAMIC, None), (ENV, None)]),
        _ => ("full", ROWS.iter().map(|r| (*r, None)).collect()),
    }
}

/// None for a row not set or at `default` (the game's own).
fn norm(v: Option<&String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("default"))
}

/// The changes for `mode` with the rows as they are now (`cur`), and the record after them. Pure.
/// `env_ok`: the installed build reads `LARP_RT` and the kit can pass start variables.
pub fn plan(mode: &str, lowers: bool, env_ok: bool, cur: &BTreeMap<String, Option<String>>, mem: &Mem) -> (Vec<(String, Op)>, Mem) {
    let (target, rows) = targets(mode, lowers, env_ok);
    let mut m = mem.clone();
    let entering = m.target != target;
    if entering {
        m.manual.clear();
        m.target = target.to_string();
    }
    let now = |id: &str| norm(cur.get(id).and_then(|v| v.as_ref()));
    let mut ops = Vec::new();
    if target == "on" {
        // Ligado: the console's values when the mode is picked (or the record says another target);
        // after that every row is the player's, so a shadow changed by hand (F10, the options page,
        // Aplicar RECOMENDADAS) stays as it is on every Jogar
        if !entering {
            return (ops, m);
        }
        for id in ROWS {
            if now(id).is_some() {
                ops.push((id.to_string(), Op::Default));
            }
        }
        return (ops, Mem { target: target.to_string(), ..Mem::default() });
    }
    for (id, want) in rows {
        let c = now(id);
        let key = id.to_string();
        // a row the player changed after this module wrote it: theirs from now on
        if let Some(w) = m.wrote.get(&key) {
            if c.as_deref() != Some(w.as_str()) {
                m.wrote.remove(&key);
                m.saved.remove(&key);
                if want.is_some() && !m.manual.contains(&key) {
                    m.manual.push(key.clone());
                }
                continue;
            }
        }
        match want {
            Some(v) => {
                if m.manual.contains(&key) || c.as_deref() == Some(v) {
                    continue;
                }
                m.saved.entry(key.clone()).or_insert(c.clone());
                m.wrote.insert(key.clone(), v.to_string());
                ops.push((key, Op::Set(v.to_string())));
            }
            None => {
                if m.wrote.remove(&key).is_some() {
                    match m.saved.remove(&key).flatten() {
                        Some(prev) => ops.push((key, Op::Set(prev))),
                        None => ops.push((key, Op::Default)),
                    }
                }
            }
        }
    }
    (ops, m)
}

fn mem_path(ctx: &Ctx) -> PathBuf {
    ctx.store.join("rt-auto.json")
}

fn load_mem(ctx: &Ctx) -> Mem {
    std::fs::read_to_string(mem_path(ctx)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn save_mem(ctx: &Ctx, m: &Mem) -> Result<(), String> {
    std::fs::create_dir_all(&ctx.store).map_err(|e| e.to_string())?;
    crate::prefs::write_atomic(&mem_path(ctx), serde_json::to_string_pretty(m).map_err(|e| e.to_string())?.as_bytes())
}

/// Brings the rows to `mode` for the upscaler's mode in settings.ini now. The caller holds the kit's
/// lock with the game closed. The number of rows written.
pub fn reconcile(ctx: &Ctx, mode: &str) -> Result<usize, String> {
    if !ctx.larp.bin().is_dir() {
        return Ok(0);
    }
    let st = options::status(ctx, false, false);
    let val = |id: &str| st.values.get(id).and_then(|v| v.current.clone());
    let lowers = auto_lowers(val("settings:upscaler").as_deref(), val("settings:upscaler_mode").as_deref());
    let env_ok = st.kit_state && st.medir && options::find(ENV).is_some_and(|o| o.builds.is_empty() || o.builds.iter().any(|b| st.builds.contains(b)));
    let cur: BTreeMap<String, Option<String>> = ROWS.iter().map(|id| (id.to_string(), val(id))).collect();
    let mem = load_mem(ctx);
    let (ops, next) = plan(mode, lowers, env_ok, &cur, &mem);
    // the start variable only where the build reads it (a restore of one written before stays allowed)
    let kit_env = st.kit_state && st.medir;
    let ops: Vec<(String, Op)> = ops.into_iter().filter(|(id, op)| id != ENV || (kit_env && (env_ok || *op == Op::Default))).collect();
    let n = if ops.is_empty() { 0 } else { options::apply(ctx, &ops)? };
    if next != mem {
        save_mem(ctx, &next)?;
    }
    Ok(n)
}

/// [`reconcile`] with the mode in prefs.json, under the kit's lock and with the game closed (the
/// options page after the upscaler's mode changed, the "Ray tracing" choice). Quiet when it cannot run.
pub fn reconcile_now(ctx: &Ctx) -> Result<usize, String> {
    if crate::game::running() {
        return Ok(0);
    }
    let Some(_held) = crate::kit::hold_patient() else { return Ok(0) };
    if crate::game::running() {
        return Ok(0);
    }
    reconcile(ctx, &crate::prefs::load().rt_mode)
}

/// "Ray tracing" picked on the screen: kept in prefs.json, a new choice clears what the player took
/// over by hand, and the rows follow now (the next Jogar reconciles again in any case).
#[tauri::command]
pub async fn rt_set_mode(mode: String) -> Result<options::Status, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let m = normal_mode(&mode);
        if !MODES.contains(&mode.trim().to_ascii_lowercase().as_str()) {
            return Err(format!("modo de ray tracing desconhecido: {mode}"));
        }
        let larp = crate::larp::resolve(crate::prefs::load().larp_dir.as_deref()).ok_or_else(|| "Escolha a pasta do jogo em Sobre.".to_string())?;
        if let Some(why) = options::refuse_now(crate::game::running(), false) {
            return Err(why);
        }
        {
            let _w = crate::prefs::write_lock();
            let mut p = crate::prefs::load();
            p.rt_mode = m.to_string();
            crate::prefs::save(&p)?;
        }
        let ctx = Ctx::real(larp);
        let mut mem = load_mem(&ctx);
        mem.manual.clear();
        // a choice made now starts over: Ligado picked again puts the console's values back
        mem.target.clear();
        save_mem(&ctx, &mem)?;
        reconcile_now(&ctx)?;
        crate::kit::invalidate_status();
        Ok(options::status(&ctx, crate::game::running(), crate::kit::busy()))
    })
    .await
    .map_err(|e| format!("tarefa interrompida: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cur(rows: &[(&str, Option<&str>)]) -> BTreeMap<String, Option<String>> {
        ROWS.iter()
            .map(|id| (id.to_string(), rows.iter().find(|(r, _)| r == id).and_then(|(_, v)| v.map(str::to_string))))
            .collect()
    }

    fn apply(c: &mut BTreeMap<String, Option<String>>, ops: &[(String, Op)]) {
        for (id, op) in ops {
            c.insert(id.clone(), match op {
                Op::Set(v) => Some(v.clone()),
                _ => None,
            });
        }
    }

    #[test]
    fn modes_and_the_upscalers_mode() {
        assert_eq!(normal_mode("Auto"), "auto");
        assert_eq!(normal_mode("OFF"), "off");
        assert_eq!(normal_mode("whatever"), "auto");
        for m in ["balanced", "performance", "ultra performance", "default"] {
            assert!(auto_lowers(Some("dlss"), Some(m)), "{m}");
        }
        assert!(auto_lowers(None, None), "the game's own mode is performance");
        for m in ["native", "ultra quality", "quality"] {
            assert!(!auto_lowers(Some("fsr"), Some(m)), "{m}");
        }
        assert!(!auto_lowers(Some("off"), Some("performance")), "the title's own upscaler: no mode");
    }

    #[test]
    fn automatic_lowers_only_the_sun_and_gives_it_back() {
        let mut c = cur(&[(LOCAL, Some("high"))]);
        // balanced: only the sun's shadows go to low; local lights, distant and moving shadows untouched
        let (ops, m) = plan("auto", true, true, &c, &Mem::default());
        assert_eq!(ops, vec![(DIRECTIONAL.to_string(), Op::Set("low".into()))]);
        apply(&mut c, &ops);
        assert_eq!(c[LOCAL].as_deref(), Some("high"), "local shadows kept (never under low)");
        // again: nothing to do
        let (again, m) = plan("auto", true, true, &c, &m);
        assert!(again.is_empty());
        // quality: the console's value back (the row was not set before)
        let (back, m) = plan("auto", false, true, &c, &m);
        assert_eq!(back, vec![(DIRECTIONAL.to_string(), Op::Default)]);
        assert_eq!(m.wrote.len() + m.saved.len(), 0);
    }

    #[test]
    fn the_players_own_value_comes_back_and_a_later_change_is_theirs() {
        let mut c = cur(&[(DIRECTIONAL, Some("ultra"))]);
        let (ops, m) = plan("auto", true, true, &c, &Mem::default());
        apply(&mut c, &ops);
        let (back, _) = plan("auto", false, true, &c, &m);
        assert_eq!(back, vec![(DIRECTIONAL.to_string(), Op::Set("ultra".into()))], "the value before goes back");
        // lowered, then the player puts it at high by hand (F10 or the options page)
        c.insert(DIRECTIONAL.into(), Some("high".into()));
        let (none, m2) = plan("auto", true, true, &c, &m);
        assert!(none.is_empty(), "not lowered over the player's choice");
        assert!(m2.manual.contains(&DIRECTIONAL.to_string()));
        let (still, m3) = plan("auto", true, true, &c, &m2);
        assert!(still.is_empty());
        // the upscaler's mode moves to quality and back to balanced: Automático lowers again
        let (_, m4) = plan("auto", false, true, &c, &m3);
        let (low, _) = plan("auto", true, true, &c, &m4);
        assert_eq!(low, vec![(DIRECTIONAL.to_string(), Op::Set("low".into()))]);
    }

    #[test]
    fn off_turns_ray_tracing_off_and_automatic_gives_everything_back() {
        let mut c = cur(&[(LOCAL, Some("medium")), (LOD, Some("on"))]);
        let (ops, m) = plan("off", false, true, &c, &Mem::default());
        let ids: Vec<&str> = ops.iter().map(|(i, _)| i.as_str()).collect();
        assert_eq!(ids, vec![DIRECTIONAL, LOCAL, LOD, DYNAMIC, ENV]);
        assert!(ops.contains(&(ENV.to_string(), Op::Set("off".into()))));
        assert!(ops.contains(&(LOCAL.to_string(), Op::Set("low".into()))), "local shadows at low, the game's lowest");
        apply(&mut c, &ops);
        let (back, m) = plan("auto", false, true, &c, &m);
        apply(&mut c, &back);
        assert_eq!(c, cur(&[(LOCAL, Some("medium")), (LOD, Some("on"))]), "every row as it was");
        assert!(m.wrote.is_empty());
        // a build without LARP_RT: off writes only the settings.ini rows
        let (no_env, _) = plan("off", false, false, &cur(&[]), &Mem::default());
        assert!(!no_env.iter().any(|(i, _)| i == ENV));
    }

    /// The whole way through the options writer, on a fake game folder with the kit and a stage U exe.
    #[test]
    fn reconcile_writes_the_files_and_gives_them_back() {
        let d = std::env::temp_dir().join(format!("shieldsix-rt-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let root = d.join("Larp");
        let data = root.join("data").join("7952987A");
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(&data).unwrap();
        std::fs::write(root.join("bin").join("launch.ps1"), "#").unwrap();
        let ini = |m: &str| format!("[picture]\r\nupscaler = dlss\r\nupscaler_mode = {m}\r\n\r\n[untested]\r\nrt_directional_shadows = ultra\r\nrt_local_shadows = default\r\nrt_lod_light_shadows = default\r\nrt_dynamic_shadows = default\r\n");
        std::fs::write(data.join("settings.ini"), ini("balanced")).unwrap();
        let kit = root.join("DUKE-LARP-XESS");
        std::fs::create_dir_all(kit.join("Backups")).unwrap();
        std::fs::create_dir_all(kit.join("Installer")).unwrap();
        std::fs::write(kit.join("Installer").join("medir.ps1"), "#").unwrap();
        std::fs::write(kit.join("Installer").join("duke.ps1"), "#").unwrap();
        std::fs::write(kit.join("Backups").join("state.json"), "{\"choices\":{}}").unwrap();
        let ctx = Ctx { larp: crate::larp::Larp::new(root.clone()), store: d.join("store"), native: Some(true), builds: Some(vec!["U".into()]), series_s: Some(false), ram_gb: Some(32.0), nvidia: Some(false) };
        let read = || std::fs::read_to_string(data.join("settings.ini")).unwrap();
        let state = || std::fs::read_to_string(kit.join("Backups").join("state.json")).unwrap();
        // Automático in balanced: the sun's shadows at low, nothing else
        assert_eq!(reconcile(&ctx, "auto").unwrap(), 1);
        assert_eq!(options::ini_get(&read(), "rt_directional_shadows").as_deref(), Some("low"));
        assert_eq!(options::ini_get(&read(), "rt_local_shadows").as_deref(), Some("default"));
        assert_eq!(reconcile(&ctx, "auto").unwrap(), 0, "nothing left to do");
        // Desligado: the start variable of stage U and the other rows
        reconcile(&ctx, "off").unwrap();
        assert!(state().contains("\"LARP_RT\": \"off\""), "{}", state());
        assert_eq!(options::ini_get(&read(), "rt_dynamic_shadows").as_deref(), Some("off"));
        // quality in the file (F10 or the kit's tweak) and Automático: everything as it was
        let t = read().replace("upscaler_mode = balanced", "upscaler_mode = quality");
        std::fs::write(data.join("settings.ini"), t).unwrap();
        reconcile(&ctx, "auto").unwrap();
        let t = read();
        assert_eq!(options::ini_get(&t, "rt_directional_shadows").as_deref(), Some("ultra"), "{t}");
        for k in ["rt_local_shadows", "rt_lod_light_shadows", "rt_dynamic_shadows"] {
            assert_eq!(options::ini_get(&t, k).as_deref(), Some("default"), "{k}");
        }
        assert!(!state().contains("LARP_RT"), "{}", state());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn on_puts_the_console_values() {
        let c = cur(&[(DIRECTIONAL, Some("low")), (DYNAMIC, Some("off")), (ENV, Some("off"))]);
        let (ops, m) = plan("on", true, true, &c, &Mem::default());
        assert_eq!(ops, vec![(DIRECTIONAL.to_string(), Op::Default), (DYNAMIC.to_string(), Op::Default), (ENV.to_string(), Op::Default)]);
        assert_eq!(m, Mem { target: "on".into(), ..Mem::default() });
        // later Jogar: a shadow the player changed by hand (F10, the options page, RECOMENDADAS) stays
        let mut c2 = cur(&[]);
        c2.insert(DIRECTIONAL.into(), Some("ultra".into()));
        c2.insert(LOCAL.into(), Some("low".into()));
        let (keep, m2) = plan("on", true, true, &c2, &m);
        assert!(keep.is_empty(), "Ligado does not undo a manual change: {keep:?}");
        let (keep, m3) = plan("on", false, true, &c2, &m2);
        assert!(keep.is_empty(), "nor when the upscaler's mode moves: {keep:?}");
        // the mode picked again (rt_set_mode clears the target): the console's values once more
        let fresh = Mem { target: String::new(), ..m3 };
        let (again, _) = plan("on", true, true, &c2, &fresh);
        assert_eq!(again, vec![(DIRECTIONAL.to_string(), Op::Default), (LOCAL.to_string(), Op::Default)]);
        // every value written is one the catalog takes
        for (id, v) in [(DIRECTIONAL, "low"), (LOCAL, "low"), (LOD, "off"), (DYNAMIC, "off"), (ENV, "off")] {
            let o = options::find(id).unwrap_or_else(|| panic!("{id} in the catalog"));
            assert!(options::validate(o, v).is_ok(), "{id}={v}");
            assert_eq!(o.access, "write", "{id}");
        }
    }
}
