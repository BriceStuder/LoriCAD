# Example plugin

Adds two commands:

- `RAYS`: asks for a centre, a length and a count, and draws that many lines out from the centre.
- `STAR`: asks for a centre, an outer radius and a count, and draws a star as one closed polyline.

Switch it on in **Settings > Plugins**, then type the command name. It is the
smallest useful plugin: copy this folder, change `id` and `name` in
`plugin.toml`, and edit `main.py`. To share it, zip the folder's contents and
rename the zip `.lcplugin`.
