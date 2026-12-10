# Example plugin

Adds two commands:

- `RAYS`: asks for a centre, a length and a count, and draws that many lines out from the centre.
- `STAR`: asks for a centre, an outer radius and a count, and draws a star as one closed polyline.
- `TALLY`: opens a floating window (`set_panel(..., window=True)`) that RAYS keeps up to date; RAYS also keeps a status bar item, and TALLY shows a ribbon tab (`show_ribbon_tab`) that starts hidden. A "Circle tools" tab with Rays appears only while a circle is selected (`when` and `kinds` in `plugin.toml`).
- `TARGET`: opens a form (rings, gap, crosshairs) with `cmd.form`, then asks for a centre and draws concentric circles.

Switch it on in **Settings > Plugins**, then type the command name. It is the
smallest useful plugin: copy this folder, change `id` and `name` in
`plugin.toml`, and edit `main.py`. To share it, zip the folder's contents and
rename the zip `.lcplugin`.
