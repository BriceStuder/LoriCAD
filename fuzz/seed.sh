#!/bin/sh
# Fills fuzz/corpus with starting files: the ezdxf fixtures for DXF, the same
# drawings saved as .lcad, and (only if present on this machine) the private
# sample DWGs, which are never committed. Run from the fuzz folder.
set -e
mkdir -p corpus/fuzz_dxf corpus/fuzz_lcad corpus/fuzz_dwg
cp ../crates/loricad-files/tests/fixtures/*.dxf corpus/fuzz_dxf/
cargo run --quiet --example make_lcad_seeds
for f in ../private_material/*.dwg; do
    [ -f "$f" ] && [ "$(wc -c < "$f")" -lt 2000000 ] && cp "$f" corpus/fuzz_dwg/
done
true
