//! Writes `.lcad` seed files for the fuzzer by reading each DXF seed and
//! saving it in the native format: `cargo run --example make_lcad_seeds`.

use loricad_files::{DxfFormat, FileFormat, NativeFormat};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    std::fs::create_dir_all("corpus/fuzz_lcad")?;
    for entry in std::fs::read_dir("corpus/fuzz_dxf")? {
        let path = entry?.path();
        let loaded = DxfFormat.read(&std::fs::read(&path)?)?;
        let bytes = NativeFormat.write(&loaded.document)?.bytes;
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("seed");
        std::fs::write(format!("corpus/fuzz_lcad/{name}.lcad"), bytes)?;
    }
    Ok(())
}
