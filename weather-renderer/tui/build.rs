fn main() -> Result<(), Box<dyn std::error::Error>> {
    weather_build_support::emit_git_version("BUILD_VERSION");
    weather_build_support::emit_tui_inventory()?;
    Ok(())
}
