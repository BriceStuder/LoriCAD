#!/usr/bin/env bash
# Put a trimmed, relocatable CPython (python-build-standalone) into the folder
# given as the first argument, so plugins have an interpreter that needs no
# install. The release is pinned and its SHA-256 checked. Works in Git Bash on
# Windows and on Linux. To move to a new Python, change the three lines below
# from the release's SHA256SUMS file.
set -euo pipefail
cd "$(dirname "$0")/.."

tag=20261201
version=3.12.16
# SHA-256 of cpython-<version>+<tag>-<target>-install_only_stripped.tar.gz.
sum_windows=952f83b16f7e8023bac5e1c48dba9e4c1b9a14d63341eb5433c05869093acb97
sum_linux_x86_64=9c494efad4224aa6f6ed2e0083ff26abd2a743c6698451fd99758974b453a617
sum_linux_aarch64=75e8448caee1ad84d8ed3b923e7f48046da746b5f944acc9ff0834b5d27d4f67

dest=${1:?usage: fetch_python.sh <destination folder>}
case "$(uname -s)-$(uname -m)" in
  MINGW*-x86_64 | MSYS*-x86_64 | CYGWIN*-x86_64) target=x86_64-pc-windows-msvc; sum=$sum_windows ;;
  Linux-x86_64) target=x86_64-unknown-linux-gnu; sum=$sum_linux_x86_64 ;;
  Linux-aarch64 | Linux-arm64) target=aarch64-unknown-linux-gnu; sum=$sum_linux_aarch64 ;;
  *) echo "no Python build for $(uname -s) $(uname -m)" >&2; exit 1 ;;
esac

file="cpython-${version}+${tag}-${target}-install_only_stripped.tar.gz"
cache=target/python-cache
mkdir -p "$cache"
if [ ! -f "$cache/$file" ]; then
  curl -fL --retry 3 -o "$cache/$file.part" \
    "https://github.com/astral-sh/python-build-standalone/releases/download/${tag}/${file//+/%2B}"
  mv "$cache/$file.part" "$cache/$file"
fi
echo "$sum  $cache/$file" | sha256sum -c - >&2

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tar -C "$work" -xzf "$cache/$file"
rm -rf "$dest"
mv "$work/python" "$dest"

# What plugins never need: tests, the IDE and Tk (the program has its own
# windows), demos, docs, headers and the bundled setuptools. ensurepip stays,
# so a plugin's venv gets its own pip; compiled .pyc files stay for start-up.
for name in test tests idlelib tkinter turtledemo lib2to3 pydoc_data include share site-packages "tcl*" "tk*"; do
  find "$dest" -type d -name "$name" -prune -exec rm -rf {} + 2>/dev/null || true
done
rm -f "$dest"/DLLs/_tkinter.pyd "$dest"/DLLs/tcl*.dll "$dest"/DLLs/tk*.dll   "$dest"/lib/python3.12/lib-dynload/_tkinter*.so 2>/dev/null || true
find "$dest" -name "turtle*" -prune -exec rm -rf {} + 2>/dev/null || true
echo "Python ${version} in $dest ($(du -sm "$dest" | cut -f1) MB)" >&2
