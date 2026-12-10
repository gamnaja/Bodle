#![windows_subsystem = "windows"]
#[cfg(test)]
mod hygiene;
mod app;
mod association;
mod audioview;
mod input;
mod install;
mod listview;
mod media;
mod menu;
mod mpv;
mod playlist;
mod settings;
mod setup;
mod single;
mod strings;
mod theme;
mod thumbs;
mod titlebar;
mod toast;
mod trackmemo;
mod transport;
mod vector;
mod win;
use app::{clock_text, App};
use mpv::{Player, Update};
use std::{
    cell::RefCell,
    collections::VecDeque,
    path::{Path, PathBuf},
    ptr::null,
    time::{Duration, Instant},
};
use win::*;

pub(crate) struct Input {
    window: H,
    msg: u32,
    w: usize,
    l: isize,
}
thread_local! {pub(crate) static INPUT:RefCell<VecDeque<Input>>=RefCell::new(VecDeque::new());}
/// WM_NCHITTEST for the music window: buttons, the rail and list rows are client (1); the art and
/// empty space are a caption (2), so dragging them moves the window. `None` outside music mode and
/// for child windows.
fn music_hit(h: H, l: isize) -> Option<isize> {
    if unsafe { GetWindowLongW(h, -16) } as u32 & 0x40000000 != 0 {
        return None;
    }
    // try_with: the thread-local may already be gone while windows are torn down
    let layout = audioview::DRAG_HIT.try_with(|d| *d.borrow()).ok().flatten()?;
    let mut p = app::pos(l);
    unsafe {
        ScreenToClient(h, &mut p);
    }
    let local = Point { x: p.x * 96 / layout.dpi, y: p.y * 96 / layout.dpi };
    Some(if layout.hit(local).is_none() { 2 } else { 1 })
}
pub(crate) unsafe extern "system" fn procedure(h: H, m: u32, w: usize, l: isize) -> isize {
    match m {
        0x14 => return 1,
        // answered synchronously: the system asks while it tracks the pointer
        0x84 => return music_hit(h, l).unwrap_or_else(|| DefWindowProcW(h, m, w, l)),
        // double-click or right-click on the music window's caption area: ours, not the system's
        0xa3 | 0xa5 if w == 2 && music_hit(h, l).is_some() => {}
        0x4a => {
            // decode synchronously: the sender's buffer is only valid during this call
            if l == 0 {
                return 0;
            }
            let cds = &*(l as *const single::CopyData);
            if cds.tag != single::TAG {
                return 0;
            }
            let words = if cds.size == 0 || cds.data.is_null() {
                &[][..]
            } else {
                std::slice::from_raw_parts(cds.data, cds.size as usize / 2)
            };
            let paths = single::decode(words);
            single::HANDOFF.with(|q| q.borrow_mut().extend(paths));
            INPUT.with(|q| {
                q.borrow_mut().push_back(Input {
                    window: h,
                    msg: m,
                    w: 0,
                    l: 0,
                })
            });
            return 1;
        }
        // the framed video window's minimum size; the music window and fullscreen have no
        // sizing frame and keep their own fixed sizes
        0x24 => {
            let result = DefWindowProcW(h, m, w, l);
            if let Some(min) = app::min_track(GetWindowLongW(h, -16) as u32, GetDpiForWindow(h)) {
                // MINMAXINFO: reserved, max size, max position, min track size, max track size
                (*(l as *mut [Point; 5]))[3] = min;
            }
            return result;
        }
        // Windows is shutting down: save inside the call, since the process may end as soon as
        // WM_ENDSESSION returns; the queued copy saves again (or first, when no App is parked)
        0x11 | 0x16 => {
            if m == 0x11 || w != 0 {
                app::save_for_session_end();
            }
            INPUT.with(|q| q.borrow_mut().push_back(Input { window: h, msg: m, w, l }));
            return (m == 0x11) as isize;
        }
        0x0f => {
            ValidateRect(h, null());
        }
        0x10 | 0x05 | 0x113 | 0x100 | 0x200 | 0x201 | 0x202 | 0x203 | 0x204 | 0x205 | 0x20a
        | 0x20e | 0x215 | 0x232 | 0x233 | thumbs::READY => {}
        0x104 if matches!(w, 0xbc | 0xbe | 0xbf | 13) => {}
        _ => return DefWindowProcW(h, m, w, l),
    }
    INPUT.with(|q| {
        q.borrow_mut().push_back(Input {
            window: h,
            msg: m,
            w,
            l,
        })
    });
    0
}
fn main() {
    let exe = std::env::current_exe().unwrap();
    let args = std::env::args_os().skip(1).collect::<Vec<_>>();
    // every message from here on, the installer's included, uses the saved language
    let language = settings::data_dir().map(|d| settings::Settings::load(&d.join("settings.ini")).language);
    strings::set_language(language.as_deref().unwrap_or("auto"));
    // installer verbs come before the single-instance claim and the media paths
    let verb = args.first().and_then(|a| a.to_str());
    let code = match (verb, args.len()) {
        (Some("--install"), 2) => Some(install::run_install(Path::new(&args[1]))),
        (Some("--uninstall-files"), 2) => Some(install::run_uninstall_files(Path::new(&args[1]))),
        (Some("--uninstall"), 1) => Some(install::run_uninstall()),
        _ => None,
    };
    if let Some(code) = code {
        std::process::exit(code);
    }
    // started anywhere but the recorded install (a download, dist): the install window, which
    // then opens the installed copy with the same files. BODLE_NO_INSTALL=1 plays in place.
    let developer = std::env::var_os("BODLE_NO_INSTALL").is_some_and(|v| v == "1");
    let option = args.iter().any(|a| a.to_string_lossy().starts_with("--"));
    if !developer && !option && !install::running_installed(&exe) {
        std::process::exit(install::offer(&exe, &args));
    }
    if args.first().is_some_and(|s| s == "--register") {
        if let Err(e) = association::register(&exe) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if args.first().is_some_and(|s| s == "--probe") && args.len() == 3 {
        let path = Path::new(&args[1]);
        let report = Path::new(&args[2]);
        let result = probe(&exe, path);
        let ok = result.is_ok();
        let _ = std::fs::write(report, result.unwrap_or_else(|s| format!("ERROR {s}")));
        if !ok {
            std::process::exit(1);
        }
        return;
    }
    // a second launch hands its paths (possibly none) to the running window and leaves
    let paths: Vec<PathBuf> = args
        .iter()
        .map(|a| std::path::absolute(a).unwrap_or_else(|_| PathBuf::from(a)))
        .collect();
    let _instance = match single::claim() {
        Some(g) => g,
        None => {
            if single::forward(&paths) {
                return;
            }
            // no window answered: the first instance may be gone, so try to take over once
            match single::claim() {
                Some(g) => g,
                None => {
                    message(0, strings::not_responding());
                    std::process::exit(1);
                }
            }
        }
    };
    let data_dir = settings::data_dir();
    match App::create(exe, data_dir.as_deref()) {
        Ok(a) => a.run(paths),
        Err(e) => {
            message(0, &e);
            std::process::exit(1);
        }
    }
}
fn probe(exe: &Path, file: &Path) -> Result<String, String> {
    let p = Player::new(&exe.with_file_name("libmpv-2.dll"))?;
    p.initialize(None, None)?;
    p.command(&["loadfile", &file.to_string_lossy()])?;
    let start = Instant::now();
    let mut loaded = false;
    loop {
        match p.event() {
            Update::Loaded => {
                loaded = true;
                p.pick_tracks();
            }
            Update::End(Some(e)) => return Err(e),
            _ => {}
        }
        if loaded && p.number("time-pos") > 0.25 {
            break;
        }
        if start.elapsed() > Duration::from_secs(12) {
            return Err("Playback timeout".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let mut out = format!(
        "mpv={}\nffmpeg={}\n{}\n",
        p.get("mpv-version").unwrap_or_default(),
        p.get("ffmpeg-version").unwrap_or_default(),
        clock_text(&p)
    );
    for k in [
        "video-codec",
        "audio-codec-name",
        "time-pos",
        "sub-text",
        "decoder-list/count",
    ] {
        out.push_str(&format!("{k}={}\n", p.get(k).unwrap_or_default()));
    }
    for t in p.tracks() {
        out.push_str(&format!(
            "{} {} external={} selected={} {}\n",
            t.kind,
            t.id,
            t.external,
            t.selected,
            t.label()
        ));
    }
    Ok(out)
}
