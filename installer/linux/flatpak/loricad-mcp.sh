#!/bin/sh
# The MCP program of the Flatpak: run it with
#   flatpak run --command=loricad-mcp uk.openengineering.loricad
# It looks for the running program in the folder loricad.sh made for it.
export LORICAD_AUTOMATION_DIR="${XDG_RUNTIME_DIR}/app/${FLATPAK_ID}/automation"
exec /app/libexec/loricad-mcp "$@"
