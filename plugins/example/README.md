# Example plugin

Adds two commands:

- `RAYS`: asks for a centre, a length and a count, and draws that many lines out from the centre.
- `STAR`: asks for a centre, an outer radius and a count, and draws a star as one closed polyline.
- `TARGET`: opens a form (rings, gap, crosshairs) with `cmd.form`, then asks for a centre and draws concentric circles.

Switch it on in **Settings > Plugins**, then type the command name. It is the
smallest useful plugin: copy this folder, change `id` and `name` in
`plugin.toml`, and edit `main.py`. To share it, zip the folder's contents and
rename the zip `.lcplugin`.
