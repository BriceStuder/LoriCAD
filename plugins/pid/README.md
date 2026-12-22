# P&ID reference plugin

The reference plugin for plugin objects: a P&ID line and, in later stages, a valve symbol that sits
on it. It is built up stage by stage with plugin objects themselves (`docs/ROADMAP.md`, item 17), so
at any time it shows what a plugin can do with them, and each stage's exit test runs against it.

It is not yet a P&ID tool. Today it adds one command:

- `PIDLINE`: asks for a start and an end point, draws a polyline between them and keeps the line's
  data on it (`kind`, `service`, `size`), in one undo step.

The polyline is an ordinary LoriCAD object: move it, stretch it or edit it as any other. The data
goes with it and is saved in the drawing.

Switch it on in **Settings > Plugins**.
