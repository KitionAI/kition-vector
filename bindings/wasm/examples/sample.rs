//! Writes the editor's sample drawing (`web/public/sample/Sample.kvector`) natively, with no
//! WebAssembly build: [`kition_vector_kit::sample::file`].
//!
//! `cargo run -p kition-vector-kit --example sample -- web/public/sample/Sample.kvector`

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args().nth(1).ok_or("usage: sample <path of the .kvector to write>")?;
    std::fs::write(&out, kition_vector_kit::sample::file()?)?;
    println!("wrote {out}");
    Ok(())
}
