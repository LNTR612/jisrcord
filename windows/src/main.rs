//! Jisr starts Discord Phoenix behind a gateway of its own and runs plugins there.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod accounts;
mod codec;
mod config;
mod crash;
mod debug;
mod gateway;
mod listen;
mod makers;
mod names;
mod os;
mod pace;
mod panel;
mod phoenix;
mod plugins;
mod proxy;
mod saved;
mod secrets;
mod sql;
mod state;
mod tls;
mod update;
mod ws;

use anyhow::{bail, Context, Result};
use sha2::Digest as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;

const HELP: &str = "jisr [discord arguments]   start Discord Phoenix with plugins
jisr update                look for updates now
jisr phoenix               download the newest Discord Phoenix from Discord (about 340 MB)
jisr version";

/// Where this program is. After an update the system only knows the file that was replaced.
pub fn program_file() -> &'static Path {
    static FILE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    FILE.get_or_init(|| std::env::current_exe().unwrap_or_default())
}

/// The Phoenix this Jisr started last.
static CHILD: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static RESTART: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn restarting() -> bool {
    RESTART.load(std::sync::atomic::Ordering::Relaxed)
}

/// Closes Discord, and starts all of Jisr again once it is gone.
pub fn restart() {
    if RESTART.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return;
    }
    tokio::spawn(async {
        let mark = std::process::id().to_string();
        // Lets the page that asked have its answer
        tokio::time::sleep(Duration::from_millis(200)).await;
        for hard in [false, true] {
            os::close(os::ours(&mark, CHILD.load(std::sync::atomic::Ordering::Relaxed)), hard);
            tokio::time::sleep(Duration::from_secs(8)).await;
        }
    });
}

/// Jisr's icon beside the clock, on Windows.
fn tray(host: Arc<plugins::Host>) {
    os::PLUGINS_OFF.store(!host.config.lock().unwrap().put_off.is_empty(), std::sync::atomic::Ordering::Relaxed);
    let runtime = tokio::runtime::Handle::current();
    os::tray(move |what| {
        let _in = runtime.enter();
        match what {
            // Started a second time, it brings the Discord that is open to the front
            os::Tray::Open => drop(std::process::Command::new(program_file()).spawn()),
            os::Tray::Restart => restart(),
            os::Tray::Plugins => {
                let host = host.clone();
                tokio::spawn(async move {
                    match host.all_off_or_back().await {
                        Ok((many, on)) => host.toast("Jisr", &format!("{many} plugins are {} now", if on { "on" } else { "off" })),
                        Err(err) => host.toast("Jisr", &format!("{err:#}")),
                    }
                });
            }
            // This run ends by itself once its Discord is gone
            os::Tray::Crashes => {
                let folder = crash::folder(&host.paths.data);
                let _ = std::fs::create_dir_all(&folder);
                os::show(&folder);
            }
            os::Tray::Quit => os::close(os::ours(&std::process::id().to_string(), CHILD.load(std::sync::atomic::Ordering::Relaxed)), true),
        }
    });
}

fn main() -> Result<()> {
    program_file();
    os::one_heap();
    let args: Vec<String> = std::env::args().skip(1).collect();
    os::console();
    // Whoever starts Jisr from an icon on Windows sees no terminal
    let told = cfg!(windows) && !args.first().is_some_and(|a| ["update", "phoenix", "unpack"].contains(&a.as_str()));
    let end = start(args);
    if let Err(err) = &end {
        crash::ended(err);
    }
    if let (Err(err), true) = (&end, told) {
        os::toast("Jisr", &format!("{err:#}"));
    }
    os::finish();
    if restarting() {
        // A link this was opened with was followed already
        os::again(program_file(), std::env::args().skip(1).filter(|a| !a.contains("://")));
    }
    std::process::exit(end?)
}

fn start(args: Vec<String>) -> Result<i32> {
    match args.first().map(String::as_str) {
        Some("version" | "--version") => {
            println!("jisr {}", env!("CARGO_PKG_VERSION"));
            return Ok(0);
        }
        Some("help" | "--help" | "-h") => {
            println!("{HELP}");
            return Ok(0);
        }
        _ => {}
    }
    let paths = config::Paths::new()?;
    rustls::crypto::CryptoProvider::install_default((*tls::provider()).clone()).ok();
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
    let code = runtime.block_on(run(paths, args))?;
    runtime.shutdown_timeout(Duration::from_millis(300));
    Ok(code)
}

fn program(config: &config::Config, paths: &config::Paths) -> Result<PathBuf> {
    // The one that stands by itself gets too old, as nothing updates it. Then Jisr's own takes over
    if let Some(path) = config.phoenix.as_ref().filter(|path| !os::alone(path)) {
        return Ok(os::chosen(path));
    }
    os::programs(paths)
        .into_iter()
        .find(|p| p.is_file())
        .context("Discord Phoenix was not found. Run `jisr phoenix` to download it")
}

/// Puts Jisr's icon where its menu entry finds it. An update brings a new program and no new entry, so
/// an entry from before Jisr had its own is changed here.
fn icon(paths: &config::Paths) -> Result<()> {
    const ICON: &[u8] = include_bytes!("../assets/icon.png");
    let file = paths.data.join("icon.png");
    if std::fs::read(&file).ok().as_deref() != Some(ICON) {
        config::write_atomic(&file, ICON)?;
    }
    let entry = paths.data.with_file_name("applications").join("jisr.desktop");
    if let Ok(text) = std::fs::read_to_string(&entry) {
        let ours = text.replace("\nIcon=discord\n", &format!("\nIcon={}\nStartupWMClass=com.discord.libdiscord\n", file.display()));
        if ours != text {
            config::write_atomic(&entry, ours.as_bytes())?;
        }
    }
    Ok(())
}

async fn run(paths: config::Paths, args: Vec<String>) -> Result<i32> {
    if let Err(err) = icon(&paths) {
        eprintln!("jisr: icon: {err:#}");
    }
    let config = paths.load();
    let http = reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .tls_certs_only(mozilla()?)
        .pool_idle_timeout(Duration::from_secs(60))
        .build()?;
    if args.first().is_some_and(|a| a == "phoenix") {
        phoenix::install(&paths, &http).await?;
        return Ok(0);
    }
    // `unpack` and `update` work next to a running Jisr; anything else is for Phoenix
    let beside = args.first().is_some_and(|a| a == "unpack" || a == "update");
    // One whose Discord just closed is about to end. Handing over to it would open Discord without Jisr
    for _ in 0..100 {
        match panel::running(&paths).filter(|_| !beside) {
            Some(other) if !os::still_running(&other.to_string()) => tokio::time::sleep(Duration::from_millis(100)).await,
            _ => break,
        }
    }
    if let Some(other) = panel::running(&paths).filter(|_| !beside) {
        // A link or a second click: Phoenix hands it to the one already open
        eprintln!("jisr: already running (pid {other})");
        let mut command = tokio::process::Command::new(program(&config, &paths)?);
        return Ok(command.args(&args).status().await?.code().unwrap_or(1));
    }
    if !beside && !make_room().await {
        // Phoenix brings the one that stays to the front
        return Ok(tokio::process::Command::new(program(&config, &paths)?).args(&args).status().await?.code().unwrap_or(1));
    }
    let hub = gateway::Hub::new(http);
    *hub.accounts.lock().unwrap() = accounts::load(&paths.data.join("accounts.json"));
    // Before anyone signs in, so the right one is in front from the start
    hub.next(os::front_account());
    let host = plugins::Host::start(paths, config.clone(), hub);
    if args.first().is_some_and(|a| a == "update") {
        update::run(&host).await.iter().for_each(|line| println!("{line}"));
        return Ok(0);
    }
    if let (Some("unpack"), Some(file)) = (args.first().map(String::as_str), args.get(1)) {
        println!("{} plugins", update::unpack(&host.paths, &serde_json::from_slice(&std::fs::read(file)?)?)?);
        return Ok(0);
    }
    crash::watch(&host.paths.data);
    crash::know(&host);
    let _alive = crash::Alive::begin(&host.paths.data, &host.paths.runtime);
    #[cfg(feature = "test-upstream")]
    if let Some(how) = std::env::var("JISR_TEST_FALL").ok().filter(|_| !crash::folder(&host.paths.data).exists()) {
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(1500)).await;
            match how.as_str() {
                "panic" => panic!("a test fell for 123456789012345678"),
                // SAFETY: none, that is the point
                _ => unsafe { std::ptr::null_mut::<u8>().write_volatile(1) },
            }
        });
    }
    host.sync_all().await;
    tokio::spawn(listen::follow(host.clone()));

    let authority = tls::Authority::new()?;
    let bundle = host.paths.runtime.join("trust.pem");
    config::write_atomic(&bundle, &authority.bundle()?)?;
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?.to_string();
    let proxy = Arc::new(proxy::Proxy { host: host.clone(), authority, tls: tls::upstream_config() });
    tokio::spawn(proxy.serve(listener));

    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let panel = panel::Panel::new(host.clone(), listener.local_addr()?.port())?;
    let pages = format!("{}:{}", panel.port, panel.key);
    tokio::spawn(panel.serve(listener));

    {
        let host = host.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(20)).await;
            loop {
                if host.config.lock().unwrap().auto_update {
                    update::run(&host).await;
                    phoenix::keep_new(&host).await;
                }
                tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
            }
        });
    }

    tray(host.clone());
    {
        let host = host.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(Duration::from_millis(250)).await;
                if let Some(user) = host.hub.next(os::front_account()) {
                    host.switch(&user).await;
                }
            }
        });
    }
    let code = discord(&host, &args, &address, &bundle, &pages).await;
    host.stop();
    // Another Jisr that started meanwhile has put its own there, and its Discord can't connect without them
    if panel::mine(&host.paths) {
        let _ = std::fs::remove_file(bundle);
        let _ = std::fs::remove_file(host.paths.runtime.join("panel.json"));
    }
    code
}

fn mozilla() -> Result<Vec<reqwest::Certificate>> {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().map(|der| Ok(reqwest::Certificate::from_der(der)?)).collect()
}

/// Runs Discord, and again without what of Jisr's is inside it if that brought it down.
async fn discord(host: &Arc<plugins::Host>, args: &[String], proxy: &str, bundle: &Path, access: &str) -> Result<i32> {
    loop {
        host.begin();
        let config = host.config.lock().unwrap().clone();
        let program = program(&config, &host.paths)?;
        // Another Jisr is tried again, as it may be the one that no longer crashes
        let ours: String = std::fs::read(std::env::current_exe()?.with_file_name("release.json")).map(|list| sha2::Sha256::digest(list).iter().take(6).map(|b| format!("{b:02x}")).collect()).unwrap_or_default();
        let build = format!("{} {ours} {}", env!("CARGO_PKG_VERSION"), program.canonicalize().unwrap_or_else(|_| program.clone()).display());
        let library = std::env::current_exe()?.with_file_name(os::FILES[2]);
        let pages = config.pages && library.is_file() && config.pages_off_for.as_ref() != Some(&build);
        let _ = std::fs::remove_file(host.looks_file());
        let changer = host.paths.changer();
        let allowed = config.looks_off_for.as_ref() != Some(&build);
        let looks = changer.is_file() && allowed && host.write_looks()?;
        host.natives_off.store(!allowed, std::sync::atomic::Ordering::Relaxed);
        let natives = pages && allowed && host.uses_native();
        let people = pages && host.runs("voice-buttons") && config.people_off_for.as_ref() != Some(&build);
        let hover = pages && config.hover_off_for.as_ref() != Some(&build);
        if !looks {
            let _ = std::fs::remove_file(host.looks_file());
        }
        let inside: Vec<&Path> = [(pages, library.as_path()), (looks, changer.as_path())].into_iter().filter(|(on, _)| *on).map(|(_, file)| file).collect();
        let (began, before) = (Instant::now(), crash::places(&host.paths.data));
        let end = session(host, &config, &program, args, proxy, bundle, access, &inside, pages, people, hover).await?;
        if restarting() {
            return Ok(end.code);
        }
        if end.crashed {
            let inside: Vec<&str> = [(pages, "pages"), (hover, "hover buttons"), (people, "buttons beside people"), (looks, "looks"), (natives, "libraries"), (config.stereo, "stereo")].into_iter().filter(|(on, _)| *on).map(|(_, name)| name).collect();
            crash::discord(host, end.code, began.elapsed(), before, &if inside.is_empty() { "nothing".to_owned() } else { inside.join(", ") });
        }
        // One thing after another, so that what did nothing wrong stays on
        if hover && host.runs("user-voice-show") && end.crashed {
            host.log("jisr", "error", "Discord crashed with UserVoiceShow's button on people's rows, so that is off for this version");
            host.change(|c| c.hover_off_for = Some(build))?;
            os::toast("Jisr", "Discord كرّش، فطفّيت زر النقل اللي يطلع فوق الأشخاص وفتحته من جديد. الباقي شغال. السجل في Crash Logs.");
            continue;
        }
        if people && end.crashed {
            host.log("jisr", "error", "Discord crashed with VoiceButtons' buttons beside people, so those are off for this version");
            host.change(|c| c.people_off_for = Some(build))?;
            os::toast("Jisr", "Discord كرّش، فطفّيت أزرار VoiceButtons جنب الناس وفتحته من جديد. الباقي شغال. السجل في Crash Logs.");
            continue;
        }
        if (looks || natives) && end.crashed {
            host.log("jisr", "error", "Discord crashed with plugins that change it on, so those are off for this version");
            host.change(|c| c.looks_off_for = Some(build))?;
            os::toast("Jisr", "Discord كرّش، فطفّيت البلوقنات اللي تغيّر شكله وصوته، وفتحته من جديد. الباقي شغال. السجل في Crash Logs.");
            continue;
        }
        if !(pages && end.crashed) {
            if end.crashed {
                os::toast("Jisr", &format!("Discord كرّش. {}", crash::WHERE));
            }
            return Ok(end.code);
        }
        host.log("jisr", "error", "Discord crashed with Jisr's settings pages on, so they are off for this version");
        host.change(|c| c.pages_off_for = Some(build))?;
        os::toast("Jisr", "Discord كرّش، فطفّيت صفحات Jisr داخل الإعدادات وفتحته من جديد. الباقي شغال. السجل في Crash Logs.");
    }
}

/// Makes Arabic come out right in Phoenix, which lays every line out from the left. A line it breaks
/// itself ends up below its own second half, so long ones are broken here. And a line with a number,
/// a name or Latin letters in it is marked to run from the right.
fn lay_out(text: &str) -> String {
    lines_of(text, 28)
}

pub fn lines_of(text: &str, most: usize) -> String {
    let mut lines = Vec::new();
    for line in text.split('\n') {
        // Spaces in a {variable} or a (link) are not between words
        let (mut braces, mut link, mut wide, mut now, mut before) = (0, false, 0, String::new(), ' ');
        let mut word = String::new();
        for c in line.chars() {
            match c {
                '{' => braces += 1,
                '}' => {
                    braces -= 1;
                    wide += if braces == 0 { 8 } else { 0 };
                }
                '(' if before == ']' => link = true,
                ')' if link => link = false,
                ' ' if braces == 0 && !link => {
                    if wide > most && !now.is_empty() {
                        lines.push(std::mem::take(&mut now));
                        wide = word.chars().count();
                    }
                    now = if now.is_empty() { std::mem::take(&mut word) } else { format!("{now} {}", std::mem::take(&mut word)) };
                    wide += 1;
                    before = c;
                    continue;
                }
                _ if braces == 0 && !link => wide += 1,
                _ => {}
            }
            word.push(c);
            before = c;
        }
        if wide > most && !now.is_empty() {
            lines.push(std::mem::take(&mut now));
        }
        lines.push(if now.is_empty() { word } else { format!("{now} {word}") });
    }
    lines.iter().map(|line| from_right(line)).collect::<Vec<_>>().join("\n")
}

/// Marks a line with Arabic, and anything besides letters in it, to run from the right.
pub fn from_right(line: &str) -> String {
    let letter = |c: char| c == ' ' || c == '\u{061f}' || (('\u{0600}'..='\u{06ff}').contains(&c) && c != '\u{060c}');
    let arabic = |c: char| ('\u{0621}'..='\u{064a}').contains(&c);
    if line.chars().any(arabic) && !line.chars().all(letter) { format!("\u{202b}{line}\u{202c}") } else { line.to_owned() }
}

#[test]
fn arabic_lines() {
    assert_eq!(lay_out("رد"), "رد");
    assert_eq!(lay_out("قبل {n, plural, other {# يوم}}"), "\u{202b}قبل {n, plural, other {# يوم}}\u{202c}");
    let long = "هذا نص طويل جدًا لا يمكن أن يكون في سطر واحد لأن فيه كلمات كثيرة";
    let out = lay_out(long);
    assert!(out.lines().count() == 3 && out.lines().all(|l| l.chars().count() <= 29) && out.replace('\n', " ") == long, "{out}");
    assert_eq!(lay_out("[رابط طويل](onClick now)").lines().count(), 1);
}

/// The Arabic interface, if its plugin is on: `lang/ar.json` with the user's own words over it,
/// in the shape native/language.c reads. Phoenix reads its texts as it starts, so this comes first.
fn language(host: &plugins::Host) -> Result<Option<PathBuf>> {
    if !host.installed().get("arabic").is_some_and(|m| host.is_on(m)) {
        return Ok(None);
    }
    type Words = std::collections::BTreeMap<String, String>;
    let mut words: Words = serde_json::from_str(include_str!("../lang/ar.json"))?;
    let own = host.paths.config.join("arabic.json");
    match std::fs::read_to_string(&own).map(|text| serde_json::from_str::<Words>(&text)) {
        Ok(Ok(theirs)) => words.extend(theirs),
        Ok(Err(err)) => host.log("arabic", "warn", &format!("arabic.json: {err}")),
        Err(_) => {}
    }
    let mut out = Vec::new();
    for (text, translation) in words.iter().filter(|(a, b)| !a.is_empty() && !b.is_empty() && !a.contains('\0') && !b.contains('\0')) {
        for part in [text.as_str(), &lay_out(translation)] {
            out.extend_from_slice(part.as_bytes());
            out.push(0);
        }
    }
    let file = host.paths.runtime.join("language");
    config::write_atomic(&file, &out)?;
    Ok(Some(file))
}

struct End {
    code: i32,
    crashed: bool,
}

#[allow(clippy::too_many_arguments)] // one call, and each is a different thing
async fn session(
    host: &Arc<plugins::Host>,
    config: &config::Config,
    program: &Path,
    args: &[String],
    proxy: &str,
    bundle: &Path,
    access: &str,
    inside: &[&Path],
    pages: bool,
    people: bool,
    hover: bool,
) -> Result<End> {
    let mark = std::process::id().to_string();
    let mut libraries: Vec<PathBuf> = config.preload.clone();
    let beside = std::env::current_exe()?.with_file_name(os::FILES[1]);
    if beside.is_file() {
        libraries.push(beside);
    } else {
        host.log("jisr", "warn", os::NO_LIBRARY);
        // On Windows there is no other way for Discord to reach Jisr
        if cfg!(windows) && !cfg!(feature = "test-upstream") {
            bail!(os::NO_LIBRARY);
        }
    }
    libraries.extend(inside.iter().map(|file| file.to_path_buf()));
    let mut env: Vec<(&str, std::ffi::OsString)> = vec![("JISR_STEREO", if config.stereo { "1" } else { "0" }.into())];
    // What became of it is written there, for the pages and Debug Dev
    let said = host.paths.runtime.join("stereo");
    let _ = std::fs::remove_file(&said);
    env.push(("JISR_CRASH", host.paths.data.join("crash.txt").into_os_string()));
    if let Some(how) = config.stereo_how() {
        env.extend([("JISR_STEREO_HOW", how.into()), ("JISR_STEREO_SAID", said.into_os_string())]);
    }
    match language(host) {
        Ok(Some(file)) => env.push(("JISR_LANGUAGE", file.into())),
        Ok(None) => {}
        Err(err) => host.log("arabic", "error", &format!("{err:#}")),
    }
    if host.uses_native() && !host.natives_off.load(std::sync::atomic::Ordering::Relaxed) {
        env.push(("JISR_NATIVES", "1".into()));
    }
    if host.looks_file().is_file() {
        env.push(("JISR_LOOKS", host.looks_file().into()));
    }
    if pages {
        let home = host.paths.data.join("pages");
        std::fs::create_dir_all(&home)?;
        env.extend([("JISR_UI", access.into()), ("JISR_UI_HOME", home.into_os_string()), ("JISR_PLUGINS", host.paths.user_plugins.clone().into_os_string()), ("JISR_THEMES", host.paths.themes.clone().into_os_string())]);
        if host.runs("client-theme") {
            env.push(("JISR_THEMES_ON", "1".into()));
        }
        if hover {
            env.push(("JISR_HOVER_BUTTONS", "1".into()));
        }
        if people {
            env.push(("JISR_VOICE_PEOPLE", "1".into()));
        }
    }
    host.pages.store(pages, std::sync::atomic::Ordering::Relaxed);
    let started = Instant::now();
    let mut child = os::start(os::Launch { program: program.to_owned(), args, mark: &mark, gateway: proxy, trust: bundle.to_owned(), libraries, env })?;
    CHILD.store(child.id().unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    tokio::spawn(greet(host.clone(), mark.clone(), child.id()));
    {
        // Phoenix always calls Discord within seconds, so silence means it found a way around
        let host = host.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(45)).await;
            if !host.hub.reached() {
                host.log("jisr", "error", "Discord is not going through Jisr, so plugins are off");
                os::toast("Jisr", os::AROUND);
            }
        });
    }
    let status = tokio::select! {
        status = child.wait() => status?,
        _ = os::told_to_stop() => return Ok(End { code: 1, crashed: false }),
    };
    if started.elapsed() < Duration::from_secs(5) && !restarting() && !host.hub.connected() {
        os::toast("Jisr", "Discord closed right away. If it was already open, quit it from the tray first, then start Jisr.");
    }
    // Phoenix restarts itself after an update, and the new process still needs this gateway
    host.pages.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut quiet = 0;
    while quiet < 3 {
        tokio::time::sleep(Duration::from_millis(if restarting() { 100 } else { 1000 })).await;
        quiet = if os::still_running(&mark) { 0 } else { quiet + 1 };
    }
    Ok(End { code: status.code().unwrap_or(1), crashed: os::crashed(status) })
}

/// Phoenix looks the same with and without Jisr, so say which one this is.
async fn greet(host: Arc<plugins::Host>, mark: String, child: Option<u32>) {
    for _ in 0..240 {
        if host.hub.connected() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    if !host.hub.connected() {
        return;
    }
    let on = host.running_count();
    host.toast("Jisr شغال", &format!("{on} بلوقنات شغالة. افتح إعدادات Discord، ثم Jisr Settings."));
    let waiting = host.waiting();
    if !waiting.is_empty() && !host.pages.load(std::sync::atomic::Ordering::Relaxed) {
        let prefix = host.config.lock().unwrap().prefix.clone();
        host.toast("Jisr", &format!("{} يبي يشغّل كود خارجي. اكتب {prefix}jisr وتشوف كيف تسمح أو ترفض.", waiting.join("، ")));
    }
    if os::others(&mark, child) {
        host.log("jisr", "warn", "another Discord is open without Jisr");
        host.toast("فيه Discord ثاني مفتوح بدون Jisr", "البلوقنات ما تشتغل فيه، وشكله نفس هذا. سكّره عشان ما تتلخبط.");
    }
}

/// Closes another Discord that is open, if the user says so. False when it stays.
async fn make_room() -> bool {
    if os::in_the_way().is_empty() {
        return true;
    }
    if !os::ask("فيه Discord ثاني مفتوح بدون Jisr (مثل Sunbird)، وما يشتغلون مع بعض.\nأسكره وأفتح Jisr؟ إذا أنت في مكالمة بتنقطع.").await {
        return false;
    }
    // The user's own Discord, which they just said to close
    os::close(os::in_the_way(), false);
    for _ in 0..100 {
        if os::in_the_way().is_empty() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    os::toast("Jisr", "Discord الثاني ما تسكر. سكّره من أيقونته تحت، وبعدها افتح Jisr.");
    false
}
