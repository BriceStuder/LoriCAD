# P&ID reference plugin

The reference plugin for plugin objects: a P&ID line and, in later stages, a valve symbol that sits
on it. It is built up stage by stage with plugin objects themselves (`docs/ROADMAP.md`, item 17), so
at any time it shows what a plugin can do with them, and each stage's exit test runs against it.

It is not yet a P&ID tool. Today it adds seven commands:

- `PIDLINE`: asks for a start and an end point, draws a polyline between them with a
  flow arrow in its middle, and makes it a P&ID line, numbered `L-1`, `L-2`... from a counter kept in
  the drawing, in one undo step.
- `PIDTAG`: asks for an existing line or polyline and makes it a P&ID line with the next number,
  then says how many the drawing has.
- `PIDLIST`: lists the drawing's P&ID lines by number.
- `PIDINFO`: asks for a line or an arrow and says which line it is and how many arrows it has. The
  line and its arrow refer to each other, and still do after both are copied.
- `PIDEDIT`: changes the tag, service and size of a line or a valve in a form. A double-click on one
  runs it, and so does **Edit P&ID data** on a right click with only lines and valves selected.
- `PIDCHECK`: puts right the lines that were edited while the plugin was not running.
- `PIDVALVE`: asks for a point and a size and places a gate valve, numbered `V-1`, `V-2`..., from
  the plugin's own block (`blocks/PID_VALVE.lcblock`) with its `TAG` and `SIZE` attributes filled in.
  The block comes into the drawing with the first valve; edit it in the Block Editor like any block.

A P&ID line is an ordinary LoriCAD object: move it, stretch it or edit it as any other. Its data
(`tag`, `service`, `size`, with the type `line`) goes with it and is saved in the drawing. A valve is
an ordinary block reference with the type `valve`.

While the plugin is running it follows your edits, in the same undo step: the arrow stays in the
middle of its line, a copied line gets a number (and an arrow) of its own, and erasing a line erases
its arrow. A copied valve gets the next number too.

The Properties panel shows what they are ("P&ID line", "Valve") and their tag, service and size,
which you can change there while the plugin is running: a valve's `TAG` and `SIZE` texts follow, and
editing those texts changes the data. **Power Select** finds them by type and field (every DN50
valve), and `LIST` writes them out. A tag another line or valve has is refused.

Switch it on in **Settings > Plugins**.
