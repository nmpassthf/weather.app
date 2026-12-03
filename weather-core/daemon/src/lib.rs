mod cli;
mod logging;
mod path;
mod probe;
mod run;
mod service;
mod stop;

use std::ffi::OsString;

use anyhow::Result;
use clap::Parser;

use crate::{
    cli::{Cli, Command, ServiceCommand},
    probe::probe,
    run::run,
    service::{install_service, reinstall_service, run_windows_service, uninstall_service},
    stop::stop,
};

pub async fn run_from(args: impl IntoIterator<Item = OsString>) -> Result<()> {
    let collected: Vec<OsString> = args.into_iter().collect();
    if collected.len() == 2 && collected[1] == "--about" {
        print!("{}", render_core_about());
        return Ok(());
    }
    let cli = Cli::parse_from(collected);
    match cli.command {
        Command::Run {
            config,
            log_level,
            foreground,
            owner_token,
            windows_service,
        } => {
            if windows_service {
                run_windows_service(config, log_level)
            } else {
                run(config, log_level, foreground, owner_token).await
            }
        }
        Command::Probe { config, verbose } => probe(config, verbose).await,
        Command::Service { command } => match command {
            ServiceCommand::Install {
                backend,
                system,
                path,
                config,
                no_modification_service,
            } => install_service(backend, system, path, config, !no_modification_service),
            ServiceCommand::Reinstall {
                backend,
                system,
                path,
                config,
                no_modification_service,
            } => reinstall_service(backend, system, path, config, !no_modification_service),
            ServiceCommand::Remove {
                backend,
                system,
                path,
                config,
                with_data,
                with_bin,
                all,
            } => uninstall_service(backend, system, path, config, with_data, with_bin, all),
        },
        Command::Status { config, verbose } => probe(config, verbose).await,
        Command::Stop { config } => stop(config).await,
    }
}

fn render_core_about() -> String {
    use std::fmt::Write as _;
    let core = weather_schema::core_packages();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Weather Engine Daemon v{} — Core Open-Source Dependencies",
        env!("CARGO_PKG_VERSION")
    );
    let _ = writeln!(out, "Project License: WTFPL\n");
    let _ = writeln!(out, "[Core Dependencies ({})]", core.len());
    let name_w = core
        .iter()
        .map(|p| p.name.len())
        .max()
        .unwrap_or(16)
        .max(16);
    let ver_w = core
        .iter()
        .map(|p| p.version.len())
        .max()
        .unwrap_or(8)
        .max(8);
    let lic_w = core
        .iter()
        .map(|p| p.license.len())
        .max()
        .unwrap_or(16)
        .clamp(16, 42);
    for pkg in core {
        let _ = writeln!(
            out,
            "  {:<name_w$}  {:<ver_w$}  {:<lic_w$}  {}",
            pkg.name, pkg.version, pkg.license, pkg.repository
        );
    }
    out
}
