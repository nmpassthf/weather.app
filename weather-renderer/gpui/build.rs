fn main() -> Result<(), Box<dyn std::error::Error>> {
    weather_build_support::emit_gpui_inventory()?;
    Ok(())
}
