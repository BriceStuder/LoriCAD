"""The P&ID reference plugin: what plugin objects can do, one stage at a time.

A plugin object is an ordinary LoriCAD object (here a polyline, the *carrier*)
that carries the plugin's own data, with the plugin's name for what it is (its
*type*, here "line"). LoriCAD edits the polyline like any other; the data says
what it is to this plugin.

Stage 1: PIDLINE draws a process line and tags it in the same command. `add_*`
returns a Ref, a name for the new object that stands until the command ends
(it has no id before then), and `set_data` takes that Ref, so drawing and
tagging are one undo step.

Stage 2: each line gets the next number from a counter the plugin keeps on the
drawing itself (`drawing_data`). PIDTAG asks for an existing line or polyline
(`get_object` with kinds) and makes it a P&ID line; PIDLIST finds every line
(`find`).
"""

import loricad

LINE = "line"


def next_number(cmd):
    """Take the next line number from the drawing's counter."""
    counter = cmd.drawing_data() or {}
    number = counter.get("next_line", 1)
    counter["next_line"] = number + 1
    cmd.set_drawing_data(counter)
    return number


def tag(cmd, target):
    """Make `target` a P&ID line with the next number; returns its tag."""
    name = "L-%d" % next_number(cmd)
    cmd.set_data(target, {"tag": name, "service": "", "size": ""}, type=LINE)
    return name


def lines(cmd):
    return cmd.find(type=LINE)


@loricad.command("PIDLINE", "P&ID line")
def pid_line(cmd):
    start = cmd.get_point("Specify start point")
    end = cmd.get_point("Specify end point", base=start)
    line = cmd.add_polyline([start, end])
    tag(cmd, line)


@loricad.command("PIDTAG", "Tag a P&ID line")
def pid_tag(cmd):
    picked = cmd.get_object("Select a line or polyline", kinds=["line", "polyline"])
    if picked is None:
        return
    if cmd.get_type(picked.entity_id) == LINE:
        cmd.say("That is already line %s." % cmd.get_data(picked.entity_id)["tag"])
        return
    name = tag(cmd, picked.entity_id)
    count = len(lines(cmd))
    cmd.say("Tagged %s; the drawing has %d P&ID line%s." % (name, count, "" if count == 1 else "s"))


@loricad.command("PIDLIST", "List P&ID lines")
def pid_list(cmd):
    found = lines(cmd)
    if not found:
        cmd.say("The drawing has no P&ID lines.")
        return
    tags = sorted((f.value.get("tag", "?") for f in found), key=lambda t: (len(t), t))
    cmd.say("%d P&ID line%s: %s" % (len(found), "" if len(found) == 1 else "s", ", ".join(tags)))


loricad.run()
