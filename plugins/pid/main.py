"""The P&ID reference plugin: what plugin objects can do, one stage at a time.

A plugin object is an ordinary LoriCAD object (here a polyline, the *carrier*)
that carries the plugin's own data. LoriCAD edits the polyline like any other;
the data says what it is to this plugin.

Stage 1: PIDLINE draws a process line and tags it in the same command. `add_*`
returns a Ref, a name for the new object that stands until the command ends
(it has no id before then), and `set_data` takes that Ref, so drawing and
tagging are one undo step.
"""

import loricad

# What a new line carries until later stages ask for it.
NEW_LINE = {"kind": "process_line", "service": "", "size": ""}


@loricad.command("PIDLINE", "P&ID line")
def pid_line(cmd):
    start = cmd.get_point("Specify start point")
    end = cmd.get_point("Specify end point", base=start)
    line = cmd.add_polyline([start, end])
    cmd.set_data(line, dict(NEW_LINE))


loricad.run()
