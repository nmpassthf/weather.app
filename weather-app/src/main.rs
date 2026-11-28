use std::{
    ffi::{OsStr, OsString},
    io::{self, IsTerminal as _},
    process::ExitCode,
};

use anyhow::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Daemon,
    Tui,
    Gui,
}

#[derive(Debug, PartialEq, Eq)]
struct Invocation {
    mode: Mode,
    args: Vec<OsString>,
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("weather.app: {error:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<()> {
    let args = std::env::args_os().collect::<Vec<_>>();
    let invocation = dispatch(&args, interactive_launch());
    execute(invocation)
}

fn dispatch(args: &[OsString], interactive: bool) -> Invocation {
    let alias = args
        .first()
        .and_then(|arg| executable_alias(arg))
        .and_then(alias_mode);
    let mut forwarded = args.iter().skip(1).cloned().collect::<Vec<_>>();
    let mode = if let Some(mode) = alias {
        mode
    } else if let Some(mode) = forwarded.first().and_then(selector_mode) {
        forwarded.remove(0);
        mode
    } else if interactive {
        Mode::Tui
    } else {
        Mode::Gui
    };
    Invocation {
        mode,
        args: forwarded,
    }
}

fn executable_alias(arg: &OsStr) -> Option<String> {
    let raw = arg.to_str()?;
    let file_name = raw
        .rsplit(['/', '\\'])
        .next()
        .filter(|name| !name.is_empty())?
        .to_ascii_lowercase();
    Some(
        file_name
            .strip_suffix(".exe")
            .unwrap_or(&file_name)
            .to_string(),
    )
}

fn alias_mode(alias: String) -> Option<Mode> {
    match alias.as_str() {
        "weather-daemon" => Some(Mode::Daemon),
        "weather-tui" => Some(Mode::Tui),
        "weather-gui" => Some(Mode::Gui),
        _ => None,
    }
}

fn selector_mode(arg: &OsString) -> Option<Mode> {
    match arg.to_str()? {
        "daemon" => Some(Mode::Daemon),
        "tui" => Some(Mode::Tui),
        "gui" => Some(Mode::Gui),
        _ => None,
    }
}

fn execute(invocation: Invocation) -> Result<()> {
    match invocation.mode {
        Mode::Daemon => run_daemon(invocation.args),
        Mode::Tui => run_tui(invocation.args),
        Mode::Gui => run_gui(invocation.args),
    }
}

#[cfg(feature = "daemon")]
fn run_daemon(args: Vec<OsString>) -> Result<()> {
    let args = component_args("weather-daemon", args);
    runtime()?.block_on(weather_daemon::run_from(args))
}

#[cfg(not(feature = "daemon"))]
fn run_daemon(_args: Vec<OsString>) -> Result<()> {
    Err(anyhow::anyhow!(
        "daemon support was not compiled; rebuild with --features daemon"
    ))
}

#[cfg(feature = "tui")]
fn run_tui(args: Vec<OsString>) -> Result<()> {
    let args = component_args("weather-tui", args);
    runtime()?.block_on(weather_tui::run_from(
        args,
        weather_tui::RunOptions {
            embedded_daemon: cfg!(feature = "daemon"),
        },
    ))
}

#[cfg(not(feature = "tui"))]
fn run_tui(_args: Vec<OsString>) -> Result<()> {
    Err(anyhow::anyhow!(
        "TUI support was not compiled; rebuild with --features tui"
    ))
}

// Consume the transitional selector only in GUI mode. GPUI stays explicit;
// removed renderers must fail before any runtime or platform initialization.
fn gui_arguments(args: Vec<OsString>, available: bool) -> Result<Vec<OsString>> {
    let mut selected = false;
    let mut forwarded = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--renderer" || arg.to_string_lossy().starts_with("--renderer=") {
            anyhow::ensure!(!selected, "--renderer may only be specified once");
            selected = true;
            let value = if arg == "--renderer" {
                args.next()
            } else {
                Some(OsString::from(
                    arg.to_string_lossy().trim_start_matches("--renderer="),
                ))
            };
            match value.as_deref().and_then(OsStr::to_str) {
                Some("gpui") => {}
                Some("tauri") => anyhow::bail!(
                    "Tauri renderer was removed; use gui (GPUI), or an earlier release for rollback"
                ),
                Some(value) => anyhow::bail!("unknown renderer `{value}`; only gpui is supported"),
                None => anyhow::bail!("--renderer requires gpui"),
            }
        } else {
            forwarded.push(arg);
        }
    }
    anyhow::ensure!(
        available,
        "GUI support was not compiled; rebuild with --features gui"
    );
    Ok(forwarded)
}

// Reject fixture switches before any renderer, runtime, or backend initialization.
fn fixture_argument(args: Vec<OsString>) -> Result<(Option<String>, Vec<OsString>)> {
    let mut fixture = None;
    let mut forwarded = Vec::new();
    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        if arg == "--fixture" || arg.to_string_lossy().starts_with("--fixture=") {
            anyhow::ensure!(
                cfg!(feature = "gui-fixtures"),
                "fixtures require the non-production gui-fixtures build feature"
            );
            anyhow::ensure!(fixture.is_none(), "--fixture may only be specified once");
            let value = if arg == "--fixture" {
                args.next()
            } else {
                Some(OsString::from(
                    arg.to_string_lossy().trim_start_matches("--fixture="),
                ))
            };
            fixture = Some(
                value
                    .and_then(|v| v.into_string().ok())
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| anyhow::anyhow!("--fixture requires a P0 scenario name"))?,
            );
        } else {
            forwarded.push(arg);
        }
    }
    Ok((fixture, forwarded))
}

fn run_gui(args: Vec<OsString>) -> Result<()> {
    let (fixture, args) = fixture_argument(args)?;
    let _args = gui_arguments(args, cfg!(feature = "gui"))?;
    #[cfg(feature = "gui")]
    {
        let mode = match fixture {
            #[cfg(feature = "gui-fixtures")]
            Some(name) => weather_gpui::RunMode::fixture(&name)?,
            #[cfg(not(feature = "gui-fixtures"))]
            Some(_) => {
                anyhow::bail!("fixtures require the non-production gui-fixtures build feature")
            }
            None => weather_gpui::RunMode::Production,
        };
        hide_desktop_console();
        let runtime = runtime()?;
        // AppKit need not return from run. Cleanup completes before GPUI quits.
        weather_gpui::run_with_mode(runtime.handle().clone(), mode)
    }
    #[cfg(not(feature = "gui"))]
    {
        let _ = fixture;
        anyhow::bail!("GUI support was not compiled; rebuild with --features gui")
    }
}

#[cfg(any(feature = "daemon", feature = "tui", test))]
fn component_args(program: &str, args: Vec<OsString>) -> Vec<OsString> {
    std::iter::once(OsString::from(program))
        .chain(args)
        .collect()
}

#[cfg(any(feature = "daemon", feature = "tui", feature = "gui"))]
fn runtime() -> Result<tokio::runtime::Runtime> {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(Into::into)
}

#[cfg(not(windows))]
fn interactive_launch() -> bool {
    io::stdin().is_terminal() || io::stdout().is_terminal() || io::stderr().is_terminal()
}

#[cfg(windows)]
fn interactive_launch() -> bool {
    use windows_sys::Win32::System::Console::GetConsoleProcessList;

    if !(io::stdin().is_terminal() || io::stdout().is_terminal() || io::stderr().is_terminal()) {
        return false;
    }
    let mut processes = [0_u32; 2];
    unsafe { GetConsoleProcessList(processes.as_mut_ptr(), processes.len() as u32) > 1 }
}

#[cfg(all(feature = "gui", windows))]
fn hide_desktop_console() {
    use windows_sys::Win32::{
        System::Console::GetConsoleWindow,
        UI::WindowsAndMessaging::{SW_HIDE, ShowWindow},
    };

    let window = unsafe { GetConsoleWindow() };
    if !window.is_null() {
        unsafe {
            ShowWindow(window, SW_HIDE);
        }
    }
}

#[cfg(all(feature = "gui", not(windows)))]
fn hide_desktop_console() {}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<OsString> {
        values.iter().map(OsString::from).collect()
    }

    #[test]
    fn fixture_entry_rejects_before_renderer_startup() {
        for input in [
            vec!["--fixture"],
            vec!["--fixture=unknown"],
            vec!["--fixture", "normal", "--fixture", "normal"],
        ] {
            assert!(
                execute(dispatch(
                    &args(
                        &["weather.app", "gui"]
                            .into_iter()
                            .chain(input)
                            .collect::<Vec<_>>()
                    ),
                    false
                ))
                .is_err()
            );
        }
        if !cfg!(feature = "gui-fixtures") {
            assert!(
                execute(dispatch(
                    &args(&["weather.app", "gui", "--fixture", "normal"]),
                    false
                ))
                .unwrap_err()
                .to_string()
                .contains("gui-fixtures")
            );
        }
        assert_eq!(
            fixture_argument(args(&["--renderer", "gpui"])).unwrap(),
            (None, args(&["--renderer", "gpui"]))
        );
    }

    #[cfg(feature = "gui-fixtures")]
    #[test]
    fn fixture_selection_is_explicit_and_validated() {
        assert_eq!(
            fixture_argument(args(&["--fixture", "normal"]))
                .unwrap()
                .0
                .as_deref(),
            Some("normal")
        );
        assert!(run_gui(args(&["--renderer", "gpui", "--fixture", "not-a-scenario"])).is_err());
        assert!(run_gui(args(&["--renderer", "tauri", "--fixture", "normal"])).is_err());
    }

    #[test]
    fn gui_default_and_compatible_gpui_selector() {
        assert_eq!(gui_arguments(vec![], true).unwrap(), Vec::<OsString>::new());
        for input in [
            args(&["before", "--renderer", "gpui", "after"]),
            args(&["before", "--renderer=gpui", "after"]),
        ] {
            assert_eq!(
                gui_arguments(input, true).unwrap(),
                args(&["before", "after"])
            );
        }
        assert!(
            gui_arguments(vec![], false)
                .unwrap_err()
                .to_string()
                .contains("--features gui")
        );
    }

    #[test]
    fn removed_and_invalid_selectors_fail_before_startup() {
        for input in [args(&["--renderer", "tauri"]), args(&["--renderer=tauri"])] {
            assert!(
                run_gui(input)
                    .unwrap_err()
                    .to_string()
                    .contains("Tauri renderer was removed")
            );
        }
        for input in [
            args(&["--renderer"]),
            args(&["--renderer", "other"]),
            args(&["--renderer="]),
            args(&["--renderer", "gpui", "--renderer=gpui"]),
        ] {
            assert!(gui_arguments(input, true).is_err());
        }
    }

    #[test]
    fn non_gui_arguments_are_not_consumed() {
        for mode in ["daemon", "tui"] {
            let invocation = dispatch(
                &args(&["weather.app", mode, "--renderer", "gpui", "--help"]),
                false,
            );
            assert_eq!(invocation.args, args(&["--renderer", "gpui", "--help"]));
        }
        assert_eq!(
            dispatch(
                &args(&["weather-daemon", "gui", "--renderer", "gpui"]),
                true
            )
            .args,
            args(&["gui", "--renderer", "gpui"])
        );
    }

    #[test]
    fn explicit_selectors_override_launch_environment() {
        assert_eq!(
            dispatch(&args(&["weather.app", "daemon", "probe"]), true),
            Invocation {
                mode: Mode::Daemon,
                args: args(&["probe"]),
            }
        );
        assert_eq!(
            dispatch(&args(&["weather.app", "gui"]), true).mode,
            Mode::Gui
        );
        assert_eq!(
            dispatch(&args(&["weather.app", "tui"]), false).mode,
            Mode::Tui
        );
    }

    #[test]
    fn busybox_aliases_select_components() {
        assert_eq!(
            dispatch(&args(&["/usr/bin/weather-daemon", "status"]), false),
            Invocation {
                mode: Mode::Daemon,
                args: args(&["status"]),
            }
        );
        assert_eq!(
            dispatch(&args(&["C:\\Weather\\weather-tui.exe"]), false).mode,
            Mode::Tui
        );
        assert_eq!(dispatch(&args(&["weather-gui"]), true).mode, Mode::Gui);
    }

    #[test]
    fn launch_environment_selects_default_frontend() {
        assert_eq!(dispatch(&args(&["weather.app"]), true).mode, Mode::Tui);
        assert_eq!(dispatch(&args(&["weather.app"]), false).mode, Mode::Gui);
    }

    #[test]
    fn component_argument_lists_have_compatible_argv_zero() {
        assert_eq!(
            component_args("weather-daemon", args(&["probe"])),
            args(&["weather-daemon", "probe"])
        );
    }
}
