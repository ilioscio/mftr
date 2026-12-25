//! Writes the painted materials' layers as PPM images, for review (15 §3.1):
//! `cargo run --release -p mftr-client --example materials -- OUT_DIR`. Each layer's R, G, B and A
//! come side by side in grey, at half size.

use mftr_client::materials::{LAYERS, MACRO_SIZE, SIZE, layers, macro_noise};
use std::io::Write;

fn sheet(path: &std::path::Path, rgba: &[u8], n: usize) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(std::fs::File::create(path)?);
    writeln!(out, "P5 {} {} 255", n * 4, n)?;
    for y in 0..n {
        for c in 0..4 {
            let row: Vec<u8> = (0..n).map(|x| rgba[(y * n + x) * 4 + c]).collect();
            out.write_all(&row)?;
        }
    }
    Ok(())
}

fn main() -> std::io::Result<()> {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("OUT_DIR"));
    let t = std::time::Instant::now();
    let all = layers();
    println!("{LAYERS} layers painted in {:?}", t.elapsed());
    let t = std::time::Instant::now();
    let m = macro_noise();
    println!("macro noise in {:?}", t.elapsed());
    for (name, layer) in ["grass", "dirt", "paving", "rock", "water", "snow", "leaves"].iter().zip(&all) {
        sheet(&dir.join(format!("{name}.pgm")), layer, SIZE)?;
    }
    sheet(&dir.join("macro.pgm"), &m, MACRO_SIZE)
}
