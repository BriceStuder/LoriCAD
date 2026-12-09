#!/usr/bin/env bash
# Build a release and assemble it as dist/LoriCAD-<version>-<os>/ plus an
# archive of it: the app, the MCP program that must sit next to it, the icon
# drawings it reads at start (icons/), the Python interpreter and the loricad
# Python package plugins run on (python/, sdk/), the licence, the third-party licence
# notices (needs cargo-about, see scripts/third_party.sh) and the MCP guide. Works
# in Git Bash on Windows and on Linux.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(cargo pkgid -p loricad-app | sed 's/.*[#@]//')
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*) os=windows; ext=.exe ;;
  # The x86_64 name stays plain "linux"; other CPUs (ARM) carry theirs.
  Linux) os=linux; ext=; [ "$(uname -m)" = x86_64 ] || os="linux-$(uname -m)" ;;
  *) echo "unsupported system: $(uname -s)" >&2; exit 1 ;;
esac
name="LoriCAD-${version}-${os}"

cargo build --release -p loricad-app -p loricad-mcp

rm -rf "dist/${name}"
mkdir -p "dist/${name}"
cp "target/release/loricad${ext}" "target/release/loricad-mcp${ext}" "dist/${name}/"
cp LICENSE "dist/${name}/LICENSE"
cp README.md "dist/${name}/README.md"
cp docs/mcp.md "dist/${name}/MCP.md"
cp -r assets/icons "dist/${name}/icons"
# What plugins run on: a pinned, trimmed Python and the loricad package. They are
# staged in dist/plugin-runtime, which the installers read, and copied into the archive.
runtime=dist/plugin-runtime
rm -rf "$runtime"
mkdir -p "$runtime/sdk"
bash scripts/fetch_python.sh "$runtime/python"
cp -r sdk/python/loricad "$runtime/sdk/loricad"
case "$os" in windows) py="$runtime/python/python.exe" ;; *) py="$runtime/python/bin/python3" ;; esac
# The shipped interpreter must start and the package must import under it,
# or the release would carry plugins that cannot run.
PYTHONPATH="$runtime/sdk" "$py" -c "import loricad, socket, json, venv, ssl; print('plugins: Python', loricad.API_VERSION)"
# The plugins that ship with the program (plugins/ in the repository).
cp -r plugins "$runtime/plugins"
find "$runtime/sdk" -name __pycache__ -prune -exec rm -rf {} +
# Compile the package here, so its .pyc files are part of what is installed: Python would
# otherwise write them on first use, files the MSI does not know and so leaves behind on
# uninstall. Checked-hash files stay valid whatever the installer does to file times.
"$py" -m compileall -q --invalidation-mode checked-hash "$runtime/sdk"
cp -r "$runtime/python" "$runtime/sdk" "$runtime/plugins" "dist/${name}/"
# The Windows installer lists these files in a fragment of its own.
if [ "$os" = windows ]; then
  "$py" scripts/wix_runtime.py "$runtime" dist/plugin_runtime.wxi
fi
# Also left in dist/ for the Windows installer, which reads it from there.
bash scripts/third_party.sh "dist/THIRD-PARTY-LICENSES.txt"
cp dist/THIRD-PARTY-LICENSES.txt "dist/${name}/THIRD-PARTY-LICENSES.txt"

rm -f "dist/${name}.zip" "dist/${name}.tar.gz"
if [ "$os" = windows ]; then
  # Windows' own bsdtar writes a proper zip (Compress-Archive in PowerShell 5
  # writes backslashes in the names, which other systems unpack wrongly).
  "${SYSTEMROOT:-/c/Windows}/System32/tar.exe" -C dist -a -c -f "$PWD/dist/${name}.zip" "${name}"
  echo "dist/${name}.zip"
else
  tar -C dist -czf "dist/${name}.tar.gz" "${name}"
  echo "dist/${name}.tar.gz"
fi
