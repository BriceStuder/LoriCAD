#![no_main]

use libfuzzer_sys::fuzz_target;
use loricad_files::{FileFormat, DxfFormat};

// Any bytes must come back as a drawing or an error: never a panic, a hang
// or a huge allocation.
fuzz_target!(|data: &[u8]| {
    let _ = DxfFormat.read(data);
});
