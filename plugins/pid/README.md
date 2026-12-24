# P&ID reference plugin

The reference plugin for plugin objects: a P&ID line and, in later stages, a valve symbol that sits
on it. It is built up stage by stage with plugin objects themselves (`docs/ROADMAP.md`, item 17), so
at any time it shows what a plugin can do with them, and each stage's exit test runs against it.

It is not yet a P&ID tool. Today it adds three commands:

- `PIDLINE`: asks for a start and an end point, draws a polyline between them and makes it a P&ID
  line, numbered `L-1`, `L-2`... from a counter kept in the drawing, in one undo step.
- `PIDTAG`: asks for an existing line or polyline and makes it a P&ID line with the next number,
  then says how many the drawing has.
- `PIDLIST`: lists the drawing's P&ID lines by number.

A P&ID line is an ordinary LoriCAD object: move it, stretch it or edit it as any other. Its data
(`tag`, `service`, `size`, with the type `line`) goes with it and is saved in the drawing.

Switch it on in **Settings > Plugins**.
