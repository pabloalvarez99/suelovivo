//! Writes the invented demo scene: `demo_scene <dir>`.

use std::path::PathBuf;

fn main() -> std::io::Result<()> {
    let dir = std::env::args_os()
        .nth(1)
        .map(PathBuf::from)
        .ok_or_else(|| std::io::Error::other("usage: demo_scene <dir>"))?;
    suelovivo_bindings::demo::scene(400, 2015).write(&dir)
}
