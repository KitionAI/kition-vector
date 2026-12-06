//! Writes the dusk poster example (`examples/dusk-poster.kvector`) from its SVG
//! (`examples/dusk-poster.svg`), read by the kit's own importer: [`kition_vector_kit::sample::dusk_poster`].
//!
//! `cargo run -p kition-vector-kit --example dusk_poster -- examples/dusk-poster.kvector`

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("usage: dusk_poster <path of the .kvector to write>")?;
    let svg = std::path::Path::new(&out).with_extension("svg");
    let bytes = std::fs::read(&svg).map_err(|error| format!("{}: {error}", svg.display()))?;
    std::fs::write(&out, kition_vector_kit::sample::dusk_poster(&bytes)?)?;
    println!("wrote {out}");
    Ok(())
}
