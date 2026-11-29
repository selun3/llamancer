//! Emit the actual candidate config for the isolated acceptance fixture.
fn main() -> std::io::Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.len() != 4 {
        return Err(std::io::Error::other("Usage: VERSION ENDPOINT MODEL"));
    }
    let config = llamancer::agents::opencode::local_config(
        &args[1], &args[2], &args[3], 32768, 4096, false, false,
    )?;
    println!(
        "{}",
        serde_json::to_string(&config).map_err(std::io::Error::other)?
    );
    Ok(())
}
