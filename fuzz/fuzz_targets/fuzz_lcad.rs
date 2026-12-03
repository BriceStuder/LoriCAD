#![no_main]

use libfuzzer_sys::fuzz_target;
use loricad_files::{FileFormat, NativeFormat};

// Any bytes must come back as a drawing or an error: never a panic, a hang
// or a huge allocation.
fuzz_target!(|data: &[u8]| {
    let _ = NativeFormat.read(data);
});
