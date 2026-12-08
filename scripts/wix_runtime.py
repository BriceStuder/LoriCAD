#!/usr/bin/env python3
"""Write the WiX fragment that installs the plugin runtime (python/ and sdk/).

usage: wix_runtime.py <runtime folder> <output .wxi>

The MSI is per user, so every folder gets one component keyed on a registry
value of its own (ICE38) and removed on uninstall (ICE64), as the rest of
installer/windows/main.wxs does. Folders and files are named by counter, and a
component's GUID comes from its folder's path, so one build matches the next
and an upgrade replaces the files in place. main.wxs includes the result
through the CARGO_PACKAGER_LORICAD_RUNTIME environment variable.
"""
import sys
import uuid
from pathlib import Path
from xml.sax.saxutils import quoteattr

NAMESPACE = uuid.UUID("5b0c6f0e-6d7a-4c1d-9f43-2c8e1a7d9b10")
# The same registry key main.wxs writes its own markers under.
KEY = r"Software\LoriCAD project\LoriCAD"


def main(root: Path, out: Path) -> None:
    root = root.resolve()
    dirs = []  # (id, parent id or None, relative path)
    for path in sorted(p for p in root.rglob("*") if p.is_dir()):
        dirs.append(path)
    ids = {root: None}
    for n, path in enumerate(dirs):
        ids[path] = f"RtD{n}"

    lines = ['<?xml version="1.0" encoding="utf-8"?>', "<Include>"]
    lines.append('<Fragment><DirectoryRef Id="INSTALLDIR">')

    def directory(path: Path) -> None:
        lines.append(f'<Directory Id="{ids[path]}" Name={quoteattr(path.name)}>')
        for child in sorted(p for p in path.iterdir() if p.is_dir()):
            directory(child)
        lines.append("</Directory>")

    for top in sorted(p for p in root.iterdir() if p.is_dir()):
        directory(top)
    lines.append("</DirectoryRef></Fragment>")

    lines.append('<Fragment><ComponentGroup Id="PluginRuntime">')
    count = 0
    for path in dirs:
        rel = path.relative_to(root).as_posix()
        cid = f"RtC{ids[path][3:]}"
        guid = uuid.uuid5(NAMESPACE, rel)
        lines.append(
            f'<Component Id="{cid}" Directory="{ids[path]}" Guid="{{{str(guid).upper()}}}" Win64="$(var.Win64)">'
        )
        for file in sorted(p for p in path.iterdir() if p.is_file()):
            count += 1
            lines.append(
                f'<File Id="RtF{count}" Name={quoteattr(file.name)} Source={quoteattr(str(file))}/>'
            )
        lines.append(f'<RemoveFolder Id="RtR{ids[path][3:]}" On="uninstall"/>')
        lines.append(
            f'<RegistryValue Root="HKCU" Key={quoteattr(KEY)} Name="{cid}" Type="integer" Value="1" KeyPath="yes"/>'
        )
        lines.append("</Component>")
    lines.append("</ComponentGroup></Fragment></Include>")
    out.write_text("\n".join(lines) + "\n", encoding="utf-8")
    print(f"{out}: {count} files in {len(dirs)} folders", file=sys.stderr)


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    main(Path(sys.argv[1]), Path(sys.argv[2]))
