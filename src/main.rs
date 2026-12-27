//! Jisr starts Discord Phoenix behind a gateway of its own and runs plugins there.
#![cfg_attr(windows, windows_subsystem = "windows")]
mod codec;
mod config;
mod gateway;
mod os;
mod panel;
mod phoenix;
mod plugins;
mod proxy;
mod state;
mod tls;
mod update;
mod ws;

use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::net::TcpListener;

const HELP: &str = "jisr [discord arguments]   start Discord Phoenix with plugins
jisr update                look for updates now
jisr phoenix               download the newest Discord Phoenix from Discord (about 340 MB)
jisr version";

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    os::console();
    // Whoever starts Jisr from an icon on Windows sees no terminal
    let told = cfg!(windows) && !args.first().is_some_and(|a| ["update", "phoenix", "unpack"].contains(&a.as_str()));
    let end = start(args);
    if let (Err(err), true) = (&end, told) {
        os::toast("Jisr", &format!("{err:#}"));
    }
    os::finish();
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
    if let Some(path) = &config.phoenix {
        return Ok(os::chosen(path));
    }
    os::programs(paths)
        .into_iter()
        .find(|p| p.is_file())
        .context("Discord Phoenix was not found. Run `jisr phoenix` to download it")
}

async fn run(paths: config::Paths, args: Vec<String>) -> Result<i32> {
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
    if let Some(other) = panel::running(&paths).filter(|_| !beside) {
        // A link or a second click: Phoenix hands it to the one already open
        eprintln!("jisr: already running (pid {other})");
        let mut command = tokio::process::Command::new(program(&config, &paths)?);
        return Ok(command.args(&args).status().await?.code().unwrap_or(1));
    }
    let host = plugins::Host::start(paths, config.clone(), gateway::Hub::new(http));
    if args.first().is_some_and(|a| a == "update") {
        update::run(&host).await.iter().for_each(|line| println!("{line}"));
        return Ok(0);
    }
    if let (Some("unpack"), Some(file)) = (args.first().map(String::as_str), args.get(1)) {
        println!("{} plugins", update::unpack(&host.paths, &serde_json::from_slice(&std::fs::read(file)?)?)?);
        return Ok(0);
    }
    host.sync_all().await;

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
                }
                tokio::time::sleep(Duration::from_secs(6 * 3600)).await;
            }
        });
    }

    let code = discord(&host, &args, &address, &bundle, &pages).await;
    host.stop();
    let _ = std::fs::remove_file(bundle);
    let _ = std::fs::remove_file(host.paths.runtime.join("panel.json"));
    code
}

fn mozilla() -> Result<Vec<reqwest::Certificate>> {
    webpki_root_certs::TLS_SERVER_ROOT_CERTS.iter().map(|der| Ok(reqwest::Certificate::from_der(der)?)).collect()
}

/// Runs Discord, and once more without Jisr's pages if they brought it down.
async fn discord(host: &Arc<plugins::Host>, args: &[String], proxy: &str, bundle: &Path, access: &str) -> Result<i32> {
    loop {
        let config = host.config.lock().unwrap().clone();
        let program = program(&config, &host.paths)?;
        let build = format!("{} {}", env!("CARGO_PKG_VERSION"), program.canonicalize().unwrap_or_else(|_| program.clone()).display());
        let library = std::env::current_exe()?.with_file_name(os::FILES[2]);
        let pages = config.pages && library.is_file() && config.pages_off_for.as_ref() != Some(&build);
        let end = session(host, &config, &program, args, proxy, bundle, access, pages.then_some(library.as_path())).await?;
        if !(pages && end.crashed) {
            return Ok(end.code);
        }
        host.log("jisr", "error", "Discord crashed with Jisr's settings pages on, so they are off for this version");
        host.change(|c| c.pages_off_for = Some(build))?;
        os::toast("Jisr", "Discord كرّش، فطفّيت صفحات Jisr داخل الإعدادات وفتحته من جديد. الباقي شغال.");
    }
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
    pages: Option<&Path>,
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
    libraries.extend(pages.map(Path::to_owned));
    let mut env = vec![("JISR_STEREO", if config.stereo { "1" } else { "0" }.into())];
    if pages.is_some() {
        let home = host.paths.data.join("pages");
        std::fs::create_dir_all(&home)?;
        env.extend([("JISR_UI", access.into()), ("JISR_UI_HOME", home.into_os_string()), ("JISR_PLUGINS", host.paths.user_plugins.clone().into_os_string())]);
    }
    host.pages.store(pages.is_some(), std::sync::atomic::Ordering::Relaxed);
    let started = Instant::now();
    let mut child = os::start(os::Launch { program: program.to_owned(), args, mark: &mark, gateway: proxy, trust: bundle.to_owned(), libraries, env })?;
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
    if started.elapsed() < Duration::from_secs(5) && !host.hub.connected() {
        os::toast("Jisr", "Discord closed right away. If it was already open, quit it from the tray first, then start Jisr.");
    }
    // Phoenix restarts itself after an update, and the new process still needs this gateway
    host.pages.store(false, std::sync::atomic::Ordering::Relaxed);
    let mut quiet = 0;
    while quiet < 3 {
        tokio::time::sleep(Duration::from_secs(1)).await;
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
    if os::others(&mark, child) {
        host.log("jisr", "warn", "another Discord is open without Jisr");
        host.toast("فيه Discord ثاني مفتوح بدون Jisr", "البلوقنات ما تشتغل فيه، وشكله نفس هذا. سكّره عشان ما تتلخبط.");
    }
}
