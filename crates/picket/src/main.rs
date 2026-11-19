//! `picket`: local daemon, agent hook client, ctl and installer.

mod agent;
mod ctl;
mod daemon;
mod hook;
mod install;
mod util;

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};

#[derive(Debug, Parser)]
#[command(
    name = "picket",
    version,
    about = "Answer coding-agent prompts from a desktop UI"
)]
struct Cli {
    /// Socket path (overrides PICKET_SOCKET and PICKET_HOME).
    #[arg(long, global = true, value_name = "PATH")]
    socket: Option<PathBuf>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Debug, Subcommand)]
enum Cmd {
    /// Run the daemon in the foreground until SIGINT/SIGTERM.
    Daemon {
        /// Seconds Claude's questions wait for an answer in Picket before going back to
        /// the terminal (the terminal is held meanwhile). 0 = always answer in the terminal.
        #[arg(long, default_value_t = daemon::DEFAULT_QUESTION_WAIT.as_secs())]
        question_wait: u64,
    },
    /// Agent hook entry point: reads the hook JSON on stdin, always exits 0.
    Hook {
        /// Agent id, e.g. `claude`.
        agent: String,
        /// The agent's hook event name, e.g. `PermissionRequest`.
        event: String,
    },
    /// Inspect and answer pending requests.
    Ctl {
        #[command(subcommand)]
        cmd: CtlCmd,
    },
    /// Install the agent hooks.
    Install(InstallArgs),
    /// Remove the agent hooks.
    Uninstall(InstallArgs),
    /// Check the installation and the daemon.
    Doctor,
}

#[derive(Debug, clap::Args)]
struct InstallArgs {
    agent: String,
    /// Settings file to edit instead of the agent's default.
    #[arg(long, value_name = "PATH")]
    settings: Option<PathBuf>,
    /// Show the change, write nothing.
    #[arg(long)]
    dry_run: bool,
    /// Do not ask for confirmation.
    #[arg(long)]
    yes: bool,
}

#[derive(Debug, Subcommand)]
enum CtlCmd {
    /// Print sessions and pending requests once.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Subscribe and print every message as one JSON line until EOF.
    Watch {
        /// Connect with role `ui` (counts as a UI for deferral of blocking requests).
        #[arg(long)]
        as_ui: bool,
    },
    /// Answer a pending request.
    Answer {
        request_id: String,
        #[command(flatten)]
        decision: ctl::AnswerArgs,
        /// Message for --deny.
        #[arg(long, requires = "deny")]
        message: Option<String>,
    },
}

fn main() -> ExitCode {
    let is_hook = std::env::args().skip(1).any(|a| a == "hook");
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) if is_hook && e.use_stderr() => return ExitCode::SUCCESS, // fail open
        Err(e) => e.exit(),
    };
    init_logging(&cli.cmd);
    let socket = cli
        .socket
        .clone()
        .unwrap_or_else(picket_ipc::default_socket_path);

    if let Cmd::Hook { agent, event } = &cli.cmd {
        if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            rt.block_on(hook::run(agent, event, &socket));
        }
        return ExitCode::SUCCESS;
    }

    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(e) => {
            eprintln!("picket: cannot start runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = rt.block_on(async {
        match cli.cmd {
            Cmd::Daemon { question_wait } => {
                daemon::run(&socket, std::time::Duration::from_secs(question_wait)).await
            }
            Cmd::Hook { .. } => Ok(()),
            Cmd::Ctl { cmd } => match cmd {
                CtlCmd::List { json } => ctl::list(&socket, json).await,
                CtlCmd::Watch { as_ui } => ctl::watch(&socket, as_ui).await,
                CtlCmd::Answer {
                    request_id,
                    decision,
                    message,
                } => ctl::answer(&socket, &request_id, &decision, message.as_deref()).await,
            },
            Cmd::Install(a) => run_install(install::Action::Install, a),
            Cmd::Uninstall(a) => run_install(install::Action::Uninstall, a),
            Cmd::Doctor => {
                print!("{}", ctl::doctor(&socket).await);
                Ok(())
            }
        }
    });
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("picket: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run_install(action: install::Action, a: InstallArgs) -> anyhow::Result<()> {
    install::run(action, &a.agent, a.settings, a.dry_run, a.yes)
}

/// JSON logs to stderr when `PICKET_LOG` is set. Otherwise the daemon logs
/// plain `info` and other commands only warnings; the hook stays silent.
fn init_logging(cmd: &Cmd) {
    use tracing_subscriber::EnvFilter;
    let level = std::env::var("PICKET_LOG").ok().filter(|v| !v.is_empty());
    let builder = tracing_subscriber::fmt().with_writer(std::io::stderr);
    match (level, cmd) {
        (Some(level), _) => {
            let _ = builder
                .json()
                .with_env_filter(EnvFilter::new(level))
                .try_init();
        }
        (None, Cmd::Hook { .. }) => {}
        (None, Cmd::Daemon { .. }) => {
            let _ = builder.with_env_filter(EnvFilter::new("info")).try_init();
        }
        (None, _) => {
            let _ = builder.with_env_filter(EnvFilter::new("warn")).try_init();
        }
    }
}
