#![windows_subsystem = "windows"]

mod achievements;
mod gamefiles;
mod html;
mod log;
mod save;
mod steam;
mod vdf;
mod win;

use std::collections::HashMap;
use std::env;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::cell::Cell;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use achievements::{load_requirements, load_sources, Kind, Progress, Tag};
use html::Notice;
use save::Character;

thread_local! {
    static FORCE_RU: Cell<Option<bool>> = const { Cell::new(None) };
}

// Messages outside the page follow the Windows display language: Russian or English.
pub fn tr<'a>(en: &'a str, ru: &'a str) -> &'a str {
    static RU: OnceLock<bool> = OnceLock::new();
    let ru_mode = FORCE_RU.with(Cell::get).unwrap_or_else(|| *RU.get_or_init(win::ui_is_russian));
    if ru_mode {
        ru
    } else {
        en
    }
}

// The same message in English and Russian, for the page: it can switch languages.
pub fn both(make: impl Fn() -> String) -> (String, String) {
    let run = |ru| {
        FORCE_RU.with(|c| c.set(Some(ru)));
        let s = make();
        FORCE_RU.with(|c| c.set(None));
        s
    };
    (run(false), run(true))
}

// Appends where the log is, so a user can attach it to a bug report.
fn with_log(text: &str) -> String {
    match log::path() {
        Some(p) => format!("{text}\n\n{} {}", tr("Details are in the log:", "Подробности в журнале:"), p.display()),
        None => text.to_string(),
    }
}

// The exe has no console: without this a panic would close it without a word.
fn install_panic_hook() {
    panic::set_hook(Box::new(|info| {
        let msg = info.to_string();
        log::write(&format!("PANIC: {}", msg.replace('\n', " ")));
        eprintln!("{msg}");
        // Request threads answer with an error page instead (see `handle`).
        if std::thread::current().name() == Some("main") {
            win::error_box(&with_log(&format!(
                "{}\n\n{msg}",
                tr(
                    "The program hit an unexpected error and has to close. Please report it and attach the log file.",
                    "В программе произошла непредвиденная ошибка, и она будет закрыта. Пожалуйста, сообщите о ней и приложите файл журнала.",
                )
            )));
        }
    }));
}

fn find_saves() -> Vec<PathBuf> {
    let Some(appdata) = env::var_os("APPDATA") else {
        return Vec::new();
    };
    let mut saves: Vec<PathBuf> = fs::read_dir(PathBuf::from(appdata).join("DarkSoulsIII"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path().join("DS30000.sl2"))
        .filter(|p| p.is_file())
        .collect();
    saves.sort();
    saves
}

enum LoadError {
    Io(PathBuf, std::io::Error),
    Save(PathBuf, save::SaveError),
}

impl std::fmt::Display for LoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            LoadError::Io(p, e) => write!(f, "{} {}: {e}", tr("Cannot read", "Не удалось прочитать"), p.display()),
            LoadError::Save(p, e) => write!(f, "{}: {e}", p.display()),
        }
    }
}

fn load(path: &Path) -> Result<save::Loaded, LoadError> {
    let file = fs::read(path).map_err(|e| LoadError::Io(path.to_path_buf(), e))?;
    save::read_characters(&file).map_err(|e| LoadError::Save(path.to_path_buf(), e))
}

fn print_text_report(path: &Path, characters: &[Character]) {
    let reqs = load_requirements();
    println!("Save: {}", path.display());
    for c in characters {
        let progress = Progress::of(c);
        println!("\n=== Slot {}: {} (NG+{})", c.slot + 1, c.name, c.ng_cycle);
        for kind in Kind::ALL {
            let needed: Vec<_> = reqs
                .iter()
                .filter(|r| r.kind == kind && r.counts_for_achievement())
                .collect();
            let have = needed.iter().filter(|r| progress.has(r)).count();
            println!("{}: {}/{}", kind.title(), have, needed.len());
            for r in reqs.iter().filter(|r| r.kind == kind && !progress.has(r)) {
                let tag = match r.tag {
                    Tag::Base => "",
                    Tag::NgPlus => " [NG+]",
                    Tag::NgPlusPlus => " [NG++]",
                    Tag::Dlc => " [DLC]",
                };
                println!("  [ ] {}{tag}", r.name);
            }
        }
    }
}

// Names, descriptions and icons from the installed game. Never fatal: without them
// the page uses built-in names and placeholder icons, and the notice says why.
fn game_items(
    steam_dir: Option<&Path>,
    reqs: &[achievements::Requirement],
    sources: &[achievements::Source],
    icon_dir: &Path,
) -> (HashMap<String, gamefiles::GameItem>, Option<Notice>) {
    let mut out = HashMap::new();
    let Some(steam_dir) = steam_dir else {
        return (out, None); // reported once as "no_steam"
    };
    // the art behind the title, copied next to the icons so the page can load it
    if let Some(hero) = steam::library_hero(steam_dir) {
        if fs::create_dir_all(icon_dir).and_then(|_| fs::copy(&hero, icon_dir.join("hero.jpg"))).is_ok() {
            let item = gamefiles::GameItem { icon: Some("hero.jpg".into()), ..Default::default() };
            out.insert("ui|hero".into(), item);
        }
    }
    let Some(game_dir) = gamefiles::find_game_dir(steam_dir) else {
        log::write(&format!("game not found in the Steam libraries of {}", steam_dir.display()));
        return (out, Some(Notice::new("no_game", "").plain(steam_dir.display().to_string())));
    };
    log::write(&format!("game: {}", game_dir.display()));
    let keyed: Vec<(String, u32)> = reqs
        .iter()
        .filter_map(|r| {
            let id = match r.kind {
                Kind::Rings | Kind::Sorceries | Kind::Miracles | Kind::Pyromancies => r.key,
                Kind::Infusion => achievements::source_for(r, sources)?.id,
                Kind::Gestures => return None,
            };
            Some((format!("{}|{}", r.kind.id(), r.name), id))
        })
        .collect();
    let mut keyed = keyed;
    keyed.extend(sources.iter().map(|s| (format!("src|{}", s.name), s.id)));
    let ids: Vec<u32> = keyed.iter().map(|(_, id)| *id).collect();
    // In its own thread: a bug in reading unusual game files must not close the program.
    // The panic hook logs it there without the "has to close" box.
    let loaded = std::thread::scope(|s| {
        std::thread::Builder::new()
            .name("game files".into())
            .spawn_scoped(s, || gamefiles::load(&game_dir, &ids, icon_dir))
            .map(|h| h.join())
    });
    let data = match loaded {
        Ok(Ok(Ok(d))) => d,
        Ok(Ok(Err(e))) => {
            log::write(&format!("game files: {e}"));
            let notice = Notice::new("game_read", "").detail(|| format!("{}: {e}", game_dir.display()));
            return (out, Some(notice));
        }
        Ok(Err(_)) | Err(_) => {
            log::write("game files: the reader stopped with an error (see PANIC above)");
            let notice = Notice::new("game_read", "").detail(|| {
                format!(
                    "{}: {}",
                    game_dir.display(),
                    tr("unexpected error while reading the game files", "непредвиденная ошибка при чтении файлов игры")
                )
            });
            return (out, Some(notice));
        }
    };
    let mut total = 0;
    let mut missing = 0;
    for (key, id) in keyed {
        total += 1;
        match data.items.get(&id) {
            Some(g) => {
                if g.icon.is_none() || g.name_en.is_none() {
                    missing += 1;
                }
                out.insert(key, g.clone());
            }
            None => missing += 1,
        }
    }
    for r in reqs.iter().filter(|r| r.kind == Kind::Gestures) {
        total += 1;
        match data.gestures.get(&(r.key as usize)) {
            Some(g) => {
                if g.icon.is_none() || g.name_en.is_none() {
                    missing += 1;
                }
                out.insert(format!("{}|{}", r.kind.id(), r.name), g.clone());
            }
            None => missing += 1,
        }
    }
    if data.paper {
        let paper = gamefiles::GameItem { icon: Some("paper.png".into()), ..Default::default() };
        out.insert("ui|paper".into(), paper);
    }
    if data.logo {
        let logo = gamefiles::GameItem { icon: Some("logo.png".into()), ..Default::default() };
        out.insert("ui|logo".into(), logo);
    }
    log::write(&format!("game items: {total} wanted, {missing} without an icon or name"));
    let notice = (missing > 0).then(|| Notice::new("game_partial", format!("{missing}/{total}")));
    (out, notice)
}

struct Ctx {
    save_arg: Option<PathBuf>,
    steam_dir: Option<PathBuf>,
    out_dir: PathBuf,
    reqs: Vec<achievements::Requirement>,
    sources: Vec<achievements::Source>,
    game: HashMap<String, gamefiles::GameItem>,
    game_notice: Option<Notice>,
}

fn no_save_text() -> &'static str {
    tr(
        "Dark Souls III save not found.\n\n\
         The program looks for it in %APPDATA%\\DarkSoulsIII. Launch the game at least once \
         and create a character, then run the program again.\n\n\
         You can also drag your DS30000.sl2 file onto ds3-autochecklist.exe.",
        "Сохранение Dark Souls III не найдено.\n\n\
         Программа ищет его в папке %APPDATA%\\DarkSoulsIII. Запустите игру хотя бы раз \
         и создайте персонажа, затем запустите программу снова.\n\n\
         Можно также перетащить файл DS30000.sl2 на ds3-autochecklist.exe.",
    )
}

fn saves(ctx_arg: &Option<PathBuf>) -> Vec<PathBuf> {
    match ctx_arg {
        Some(p) => vec![p.clone()],
        None => find_saves(),
    }
}

// The Steam id folder the save lives in, if it looks like one.
fn account_folder(save: &Path) -> String {
    steam::account_id_from_save(save)
        .and_then(|_| save.parent()?.file_name()?.to_str())
        .unwrap_or_default()
        .to_string()
}

fn steam_achievements(
    steam_dir: Option<&Path>,
    save: &Path,
    label: &str,
    notices: &mut Vec<Notice>,
) -> Option<Vec<steam::Achievement>> {
    let dir = steam_dir?; // reported once as "no_steam"
    let Some(account) = steam::account_id_from_save(save) else {
        notices.push(Notice::new("ach_account", "").plain(save.display().to_string()));
        return None;
    };
    let Some(loaded) = steam::load(dir, account) else {
        notices.push(Notice::new("ach_schema", label));
        return None;
    };
    if !loaded.progress_found {
        notices.push(Notice::new("ach_progress", label));
    }
    Some(loaded.list)
}

fn build(ctx: &Ctx) -> Result<String, String> {
    let paths = saves(&ctx.save_arg);
    if paths.is_empty() {
        return Err(no_save_text().into());
    }
    let mut loaded = Vec::new();
    let mut errors = Vec::new();
    for path in &paths {
        match load(path) {
            Ok(l) => loaded.push((path.clone(), l)),
            Err(e) => errors.push(e),
        }
    }
    if loaded.is_empty() {
        return Err(errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("\n\n"));
    }

    let mut notices: Vec<Notice> = Vec::new();
    if ctx.steam_dir.is_none() {
        notices.push(Notice::new("no_steam", ""));
    }
    notices.extend(ctx.game_notice.clone());
    notices.extend(errors.iter().map(|e| Notice::new("save_err", "").detail(|| e.to_string())));

    let several = loaded.len() > 1;
    let mut accounts = Vec::new();
    for (i, (path, l)) in loaded.iter().enumerate() {
        let label = if several { format!("Steam #{}", i + 1) } else { String::new() };
        for p in &l.problems {
            let slot = if several { format!("{} ({label})", p.slot + 1) } else { (p.slot + 1).to_string() };
            let code = if p.busy() { "slot_busy" } else { "slot_err" };
            notices.push(Notice::new(code, slot).detail(|| format!("{}: {p}", path.display())));
        }
        let achievements = steam_achievements(ctx.steam_dir.as_deref(), path, &label, &mut notices);
        accounts.push(html::Account {
            label,
            id: account_folder(path),
            characters: &l.characters,
            achievements,
        });
    }

    let mut seen: Vec<Notice> = Vec::new();
    notices.retain(|n| {
        let new = !seen.contains(n);
        seen.push(n.clone());
        new
    });
    for n in &notices {
        log::write(&format!("notice {} {}: {}", n.code, n.arg, n.detail.0));
    }
    Ok(html::render(&accounts, &ctx.reqs, &ctx.sources, &ctx.game, &win::local_time_string(), &notices))
}

const PORT: u16 = 47213;
const IDLE: Duration = Duration::from_secs(180);

fn respond(mut s: TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = s.write_all(head.as_bytes()).and_then(|_| s.write_all(body));
}

fn error_page(text: &str) -> String {
    let text = with_log(text).replace('&', "&amp;").replace('<', "&lt;");
    format!(
        "<!DOCTYPE html><meta charset=utf-8><title>Dark Souls 3 AutoChecklist</title>\
         <body style=\"background:#0d0c0b;color:#ece4d6;font:16px 'Segoe UI',sans-serif;padding:40px\">\
         <pre style=\"white-space:pre-wrap\">{text}</pre><button onclick=\"location.reload()\">{}</button>",
        tr("Retry", "Повторить")
    )
}

// Only pages opened as 127.0.0.1 or localhost are served: a web site that points its own
// domain name at 127.0.0.1 (DNS rebinding) would otherwise be able to read the report.
fn host_allowed(req: &str) -> bool {
    req.lines()
        .skip(1)
        .take_while(|l| !l.is_empty())
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("host"))
        .is_some_and(|(_, v)| {
            let v = v.trim();
            v == format!("127.0.0.1:{PORT}") || v == format!("localhost:{PORT}")
        })
}

fn handle(mut s: TcpStream, ctx: &Ctx) {
    let _ = s.set_read_timeout(Some(Duration::from_secs(5)));
    let mut buf = [0u8; 4096];
    let mut n = 0;
    while n < buf.len() {
        match s.read(&mut buf[n..]) {
            Ok(0) | Err(_) => break,
            Ok(k) => n += k,
        }
        if buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut parts = req.split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    if !host_allowed(&req) {
        return respond(s, "403 Forbidden", "text/plain", b"");
    }
    if method != "GET" {
        return respond(s, "405 Method Not Allowed", "text/plain", b"");
    }
    let path = path.split('?').next().unwrap_or("");
    match path {
        "/" => {
            let page = match panic::catch_unwind(AssertUnwindSafe(|| build(ctx))) {
                Ok(Ok(p)) => p,
                Ok(Err(e)) => {
                    log::write(&format!("page: {}", e.replace('\n', " ")));
                    error_page(&e)
                }
                // already logged by the panic hook
                Err(_) => error_page(tr(
                    "The program hit an unexpected error while reading the save.",
                    "При чтении сохранения в программе произошла непредвиденная ошибка.",
                )),
            };
            respond(s, "200 OK", "text/html; charset=utf-8", page.as_bytes())
        }
        "/ping" => respond(s, "200 OK", "text/plain", b"ds3-autochecklist"),
        _ => {
            let name = path.strip_prefix("/icons/").unwrap_or("");
            match icon_type(name).and_then(|kind| Some((kind, fs::read(ctx.out_dir.join("icons").join(name)).ok()?))) {
                Some((kind, img)) => respond(s, "200 OK", kind, &img),
                None => respond(s, "404 Not Found", "text/plain", b""),
            }
        }
    }
}

// Only a plain file name in the icons folder, no path: letters, digits, "_", "-" and
// one dot before the extension.
fn icon_type(name: &str) -> Option<&'static str> {
    let (stem, ext) = name.rsplit_once('.')?;
    let plain = !stem.is_empty() && stem.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'-');
    match ext {
        "png" if plain => Some("image/png"),
        "jpg" if plain => Some("image/jpeg"),
        _ => None,
    }
}

fn ours_running() -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&(Ipv4Addr::LOCALHOST, PORT).into(), Duration::from_secs(1)) else {
        return false;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = s.write_all(format!("GET /ping HTTP/1.1\r\nHost: 127.0.0.1:{PORT}\r\n\r\n").as_bytes());
    let mut r = String::new();
    let _ = s.read_to_string(&mut r);
    r.contains("ds3-autochecklist")
}

fn serve(listener: TcpListener, ctx: Ctx) {
    let ctx = Arc::new(ctx);
    let last = Arc::new(Mutex::new(Instant::now()));
    let _ = listener.set_nonblocking(true);
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                let _ = stream.set_nonblocking(false);
                *last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
                let ctx = Arc::clone(&ctx);
                std::thread::spawn(move || handle(stream, &ctx));
            }
            Err(_) => {
                if last.lock().unwrap_or_else(|e| e.into_inner()).elapsed() > IDLE {
                    log::write("no page open for a while, exiting");
                    return;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn cannot_open_browser_text(url: &str) -> String {
    format!(
        "{}\n\n{url}",
        tr(
            "The browser could not be opened automatically. Open this address in your browser:",
            "Не удалось автоматически открыть браузер. Откройте этот адрес в браузере:",
        )
    )
}

fn main() {
    install_panic_hook();
    let mut args: Vec<OsString> = env::args_os().skip(1).collect();
    let text_mode = args.first().is_some_and(|a| a == "--text");
    if text_mode {
        win::attach_parent_console();
        args.remove(0);
    }
    let no_open = args.first().is_some_and(|a| a == "--no-open");
    if no_open {
        args.remove(0);
    }
    let save_arg = args.first().map(PathBuf::from);

    if text_mode {
        let paths = saves(&save_arg);
        if paths.is_empty() {
            eprintln!("{}", no_save_text());
            std::process::exit(1);
        }
        let mut failed = false;
        for path in &paths {
            match load(path) {
                Ok(l) => {
                    for p in &l.problems {
                        eprintln!("Warning: {}: {p}", path.display());
                    }
                    print_text_report(path, &l.characters);
                }
                Err(e) => {
                    eprintln!("Error: {e}");
                    failed = true;
                }
            }
        }
        std::process::exit(failed as i32);
    }

    let url = format!("http://127.0.0.1:{PORT}/");
    if !no_open && save_arg.is_none() && ours_running() {
        if !win::open_in_browser(OsStr::new(&url)) {
            win::error_box(&cannot_open_browser_text(&url));
        }
        return;
    }

    let out_dir = env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(env::temp_dir)
        .join("ds3-autochecklist");
    log::init(&out_dir);
    log::write(&format!("--- start v{} {:?}", env!("CARGO_PKG_VERSION"), env::args_os().collect::<Vec<_>>()));
    let steam_dir = steam::steam_dir();
    log::write(&format!("steam: {steam_dir:?}"));
    let reqs = load_requirements();
    let sources = load_sources();
    let (game, game_notice) = game_items(steam_dir.as_deref(), &reqs, &sources, &out_dir.join("icons"));
    let ctx = Ctx { save_arg, steam_dir, out_dir, reqs, sources, game, game_notice };
    log::write(&format!("saves: {:?}", saves(&ctx.save_arg)));

    let page = match build(&ctx) {
        Ok(p) => p,
        Err(e) => {
            log::write(&format!("fatal: {}", e.replace('\n', " ")));
            win::error_box(&with_log(&e));
            std::process::exit(1);
        }
    };
    // The saved copy is a fallback; the local page works without it.
    let out = ctx.out_dir.join("report.html");
    let write_error = fs::create_dir_all(&ctx.out_dir).and_then(|_| fs::write(&out, page)).err();
    if let Some(e) = &write_error {
        log::write(&format!("cannot write {}: {e}", out.display()));
    }
    if no_open {
        if let Some(e) = write_error {
            win::error_box(&with_log(&format!(
                "{} {}: {e}",
                tr("Cannot write the report to", "Не удалось сохранить отчёт в"),
                out.display()
            )));
            std::process::exit(1);
        }
        return;
    }
    match TcpListener::bind((Ipv4Addr::LOCALHOST, PORT)) {
        Ok(listener) => {
            log::write(&format!("serving {url}"));
            if !win::open_in_browser(OsStr::new(&url)) {
                log::write("cannot open the browser");
                // in its own thread: the page must be served while the box is open
                let text = cannot_open_browser_text(&url);
                std::thread::spawn(move || win::error_box(&text));
            }
            serve(listener, ctx);
        }
        Err(e) => {
            log::write(&format!("port {PORT} unavailable ({e}), opening the saved copy"));
            let opened = write_error.is_none() && win::open_in_browser(out.as_os_str());
            if !opened {
                let reason = match write_error {
                    Some(we) => format!(
                        "{} {}: {we}",
                        tr("The report could not be saved to", "Отчёт не удалось сохранить в"),
                        out.display()
                    ),
                    None => format!(
                        "{} {}",
                        tr(
                            "The report was saved, but the browser did not open it:",
                            "Отчёт сохранён, но браузер не открыл его:"
                        ),
                        out.display()
                    ),
                };
                win::error_box(&with_log(&format!(
                    "{}\n\n{reason}",
                    tr(
                        "Port 47213 is busy (maybe the program is already running), so the report cannot be shown as a local page.",
                        "Порт 47213 занят (возможно, программа уже запущена), поэтому отчёт нельзя открыть как локальную страницу.",
                    )
                )));
                std::process::exit(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_check() {
        let req = |host: &str| format!("GET / HTTP/1.1\r\nHost: {host}\r\nAccept: */*\r\n\r\n");
        assert!(host_allowed(&req("127.0.0.1:47213")));
        assert!(host_allowed(&req("localhost:47213")));
        assert!(host_allowed("GET / HTTP/1.1\r\nhost:127.0.0.1:47213\r\n\r\n"));
        assert!(!host_allowed(&req("evil.example:47213")));
        assert!(!host_allowed(&req("127.0.0.1")));
        assert!(!host_allowed("GET / HTTP/1.1\r\n\r\n"));
    }

    // The local server end to end on a free port, with a synthetic save: the page, an
    // icon, and the requests it must refuse.
    #[test]
    fn serves_page_and_refuses_the_rest() {
        let dir = env::temp_dir().join(format!("ds3ac-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("icons")).unwrap();
        fs::write(dir.join("icons").join("05007.png"), b"png bytes").unwrap();
        fs::write(dir.join("log.txt"), b"secret").unwrap();
        let save = dir.join("DS30000.sl2");
        fs::write(&save, crate::save::tests::synthetic_save()).unwrap();
        let ctx = Arc::new(Ctx {
            save_arg: Some(save),
            steam_dir: None,
            out_dir: dir.clone(),
            reqs: load_requirements(),
            sources: load_sources(),
            game: HashMap::new(),
            game_notice: None,
        });
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let addr = listener.local_addr().unwrap();
        let server = {
            let ctx = Arc::clone(&ctx);
            std::thread::spawn(move || {
                for s in listener.incoming().take(7) {
                    handle(s.unwrap(), &ctx);
                }
            })
        };
        let ask = |head: &str| {
            let mut s = TcpStream::connect(addr).unwrap();
            s.write_all(format!("{head}\r\n\r\n").as_bytes()).unwrap();
            let mut r = Vec::new();
            s.read_to_end(&mut r).unwrap();
            String::from_utf8_lossy(&r).into_owned()
        };
        let host = format!("Host: 127.0.0.1:{PORT}");
        let page = ask(&format!("GET / HTTP/1.1\r\n{host}"));
        assert!(page.starts_with("HTTP/1.1 200"), "{}", &page[..page.len().min(200)]);
        assert!(page.contains("\"name\":\"Ashen One\""));
        assert!(ask(&format!("GET /icons/05007.png HTTP/1.1\r\n{host}")).ends_with("png bytes"));
        assert!(ask(&format!("GET /icons/../log.txt HTTP/1.1\r\n{host}")).starts_with("HTTP/1.1 404"));
        assert!(ask(&format!("GET /icons/..%5Clog.txt HTTP/1.1\r\n{host}")).starts_with("HTTP/1.1 404"));
        assert!(ask(&format!("GET /ping HTTP/1.1\r\n{host}")).ends_with("ds3-autochecklist"));
        assert!(ask("GET / HTTP/1.1\r\nHost: evil.example:47213").starts_with("HTTP/1.1 403"));
        assert!(ask(&format!("POST / HTTP/1.1\r\n{host}")).starts_with("HTTP/1.1 405"));
        server.join().unwrap();
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn icon_names() {
        assert_eq!(icon_type("05007.png"), Some("image/png"));
        assert_eq!(icon_type("gesture_29.png"), Some("image/png"));
        assert_eq!(icon_type("paper_light.png"), Some("image/png"));
        assert_eq!(icon_type("hero.jpg"), Some("image/jpeg"));
        for bad in ["", ".png", "..png", "../log.txt", "..\\x.png", "a/b.png", "x.png.txt", "a.b.png",
            "%2e%2e.png", "C:x.png", "log.txt", "report.html"] {
            assert_eq!(icon_type(bad), None, "{bad}");
        }
    }

    #[test]
    fn data_files_parse() {
        let reqs = load_requirements();
        let base = |k: Kind| reqs.iter().filter(|r| r.kind == k && r.counts_for_achievement()).count();
        assert_eq!(base(Kind::Rings), 107);
        assert_eq!(base(Kind::Infusion), 15);
        assert_eq!(base(Kind::Gestures), 33);
        assert!(!load_sources().is_empty());
    }
}
