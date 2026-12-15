//! `skill-manager` binary: CLI parsing and wiring of concrete adapters.
//!
//! The GUI (GTK) and MCP server attach here as their lanes land; `doctor`
//! is available from the foundation slice onward.

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use sm_store::Store;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "skill-manager",
    version,
    about = "Manage reusable agent skills across repositories (Ubuntu/Wayland)"
)]
struct Cli {
    /// Run as an MCP stdio server instead of the GUI.
    #[arg(long)]
    mcp: bool,
    /// Allow write operations through the MCP server.
    #[arg(long, requires = "mcp")]
    mcp_allow_write: bool,
    /// Open the GUI at a starting page/action (for global-shortcut
    /// bindings, e.g. `skill-manager --activate snap`).
    #[arg(
        long,
        value_name = "ACTION",
        value_parser = clap::builder::PossibleValuesParser::new([
            "library", "quickcopy", "quick-copy", "settings", "updates", "snap"
        ]),
        conflicts_with = "mcp"
    )]
    activate: Option<String>,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Print data locations and verify the database opens and migrates.
    Doctor,
}

fn data_db_path() -> Result<PathBuf> {
    let data_dir = dirs::data_dir().context("could not resolve XDG data directory")?;
    Ok(data_dir.join("skill-manager").join("skill-manager.db"))
}

fn doctor() -> Result<()> {
    let db_path = data_db_path()?;
    let store =
        Store::open(&db_path).with_context(|| format!("open database at {}", db_path.display()))?;
    println!("skill-manager {}", env!("CARGO_PKG_VERSION"));
    println!("database:       {}", db_path.display());
    println!("schema version: {}", store.schema_version()?);
    println!("projects:       {}", store.project_count()?);
    println!("status:         ok");
    Ok(())
}

/// Production GUI composition: real store + store-backed sources +
/// verified Wayland clipboard. Only compiled with `--features gui`
/// (GTK headers exist only in the Ubuntu 24.04 build container).
#[cfg(feature = "gui")]
fn run_gui(activate: Option<&str>) -> Result<()> {
    use std::sync::Arc;

    let store = Arc::new(Store::open(&data_db_path()?)?);
    let clipboard: Arc<dyn sm_domain::ClipboardPort> =
        Arc::new(sm_platform::WlClipboard::with_std_runner());
    // Read-only capability probe (stays outside sm-ui by design): drives
    // the Settings hotkey guidance copy (portal vs GNOME custom shortcut).
    let portal_available = sm_platform::hotkeys::detect_global_shortcuts_portal(
        &sm_platform::hotkeys::default_portals_dir(),
    );
    let git: Arc<dyn sm_domain::GitPort> = Arc::new(sm_platform::StdGit::with_std_runner());
    let hotkeys: Arc<dyn sm_domain::HotkeyPort> = if portal_available {
        Arc::new(sm_platform::AshpdHotkeyPort::new())
    } else {
        Arc::new(sm_platform::UnavailableHotkeyPort)
    };
    let packages_root = match data_db_path()?.parent() {
        Some(parent) => parent.join("packages"),
        None => PathBuf::from("packages"),
    };
    let snap: Arc<dyn sm_ui::library_model::SnapSource> =
        Arc::new(sm_ui::store_source::StoreSnapSource::new(
            Arc::new(sm_platform::PortalScreenshot::new()),
            Arc::new(sm_platform::YdotoolPaste::with_std_runner()),
        ));
    sm_ui::run(
        Box::new(sm_ui::store_source::StoreLibrarySource::new(store.clone())),
        Box::new(sm_ui::store_source::StoreQuickCopySource::new(
            store.clone(),
            clipboard.clone(),
            git.clone(),
        )),
        Box::new(sm_ui::store_source::StoreSettingsSource::new(
            store.clone(),
            portal_available,
        )),
        Box::new(sm_ui::store_source::StoreTasksSource::new(store.clone())),
        Box::new(sm_ui::store_source::StoreSettingsSource::new(
            store.clone(),
            portal_available,
        )),
        Box::new(sm_ui::store_source::StoreCommandsSource::new(store.clone())),
        Box::new(sm_ui::store_source::StorePackagesSource::new(
            store.clone(),
            git.clone(),
            packages_root,
            Arc::new(sm_platform::StdProcess::with_std_runner())
                as Arc<dyn sm_domain::ProcessPort>,
        )),
        Box::new(sm_ui::store_source::StoreSettingsSource::new(
            store.clone(),
            portal_available,
        )),
        // Empty roots: the shell derives watched roots from configured
        // projects (and rebuilds on project add/remove).
        Some(sm_ui::WatcherInit { roots: vec![] }),
        std::sync::Arc::new(sm_platform::XdgOpener::with_std_runner())
            as std::sync::Arc<dyn sm_domain::OpenerPort>,
        hotkeys,
        snap,
        match activate {
            Some("quickcopy" | "quick-copy") => sm_ui::InitialAction::QuickCopy,
            Some("settings") => sm_ui::InitialAction::Settings,
            Some("updates") => sm_ui::InitialAction::Updates,
            Some("snap") => sm_ui::InitialAction::Snap,
            _ => sm_ui::InitialAction::Library,
        },
        clipboard,
    );
    Ok(())
}

/// File logging to `<state_dir>/skill-manager/logs/` (daily rolling).
/// File-only by design: stdout stays clean for MCP stdio, and a GUI
/// launched from the desktop has no useful stderr. The Settings
/// "Export report" bundle reads the newest log file's tail.
/// Returns the guard that must live for the process lifetime.
fn init_logging() -> Option<tracing_appender::non_blocking::WorkerGuard> {
    let state_dir = dirs::state_dir()?;
    let log_dir = state_dir.join("skill-manager").join("logs");
    std::fs::create_dir_all(&log_dir).ok()?;
    let appender = tracing_appender::rolling::daily(log_dir, "skill-manager.log");
    let (writer, guard) = tracing_appender::non_blocking(appender);
    let filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_ansi(false)
        .with_writer(writer)
        .with_target(true)
        .init();
    Some(guard)
}

fn main() -> Result<()> {
    let _log_guard = init_logging();
    tracing::info!(
        version = env!("CARGO_PKG_VERSION"),
        "skill-manager starting"
    );
    let cli = Cli::parse();
    match cli.command {
        Some(Command::Doctor) => doctor(),
        None if cli.mcp => {
            eprintln!(
                "skill-manager: MCP server on stdio (writes: {})",
                if cli.mcp_allow_write {
                    "allowed"
                } else {
                    "refused"
                }
            );
            let store = std::sync::Arc::new(Store::open(&data_db_path()?)?);
            sm_mcp::McpServer::run_stdio_blocking(store, cli.mcp_allow_write)
                .map_err(|e| anyhow::anyhow!("MCP server exited with error: {e}"))
        }
        None => {
            #[cfg(feature = "gui")]
            {
                run_gui(cli.activate.as_deref())
            }
            #[cfg(not(feature = "gui"))]
            {
                eprintln!("This build has no GUI (built without `--features gui`).");
                eprintln!(
                    "The GUI build requires GTK headers from the Ubuntu 24.04 container (see testing/)."
                );
                eprintln!("Run `skill-manager doctor` to verify paths and database.");
                Ok(())
            }
        }
    }
}
