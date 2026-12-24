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

Stage 3: PIDVALVE places a valve, a block reference, from the plugin's own
block (`blocks/PID_VALVE.lcblock`, named in plugin.toml's `[content]`), with
its TAG and SIZE attributes filled in, and keeps the valve's data on it.

Stage 4: PIDLINE also draws a flow arrow, and the line and its arrow refer to
each other (`set_data(..., refs=...)`). LoriCAD keeps references right when
objects are copied: a line copied with its arrow gives a pair that refer to
each other, which an id written inside the data could not do. PIDINFO follows
them, from a line to its arrows or from an arrow to its line.

Stage 5: LoriCAD tells the plugin what each edit did to its objects, and waits
(`@loricad.review`). When a line is stretched its arrow goes to the middle
again; a copied line gets the next number and, if it was copied without its
arrow, one of its own; an erased line takes its arrow with it. All of it is
part of the user's own undo step. Edits made while the plugin is off leave a
mark on the objects, and PIDCHECK puts those right.
"""

import math

import loricad

LINE = "line"
ARROW = "arrow"
VALVE = "valve"
VALVE_BLOCK = "PID_VALVE"
SIZES = ["DN25", "DN50", "DN80"]
ARROW_LENGTH = 5.0


def next_number(cmd, key="next_line"):
    """Take the next number from one of the drawing's counters."""
    counter = cmd.drawing_data() or {}
    number = counter.get(key, 1)
    counter[key] = number + 1
    cmd.set_drawing_data(counter)
    return number


def tag(cmd, target, arrows=()):
    """Make `target` a P&ID line with the next number, and no other data;
    returns its tag."""
    name = "L-%d" % next_number(cmd)
    data = {"tag": name, "service": "", "size": ""}
    cmd.set_data(target, data, type=LINE, refs={"arrows": arrows})
    return name


def arrow_shape(start, end):
    """The corners of a flow arrow (a triangle) in the middle of the run from
    `start` to `end`; None when they are the same point. Short runs get a
    smaller one."""
    dx, dy = end[0] - start[0], end[1] - start[1]
    run = math.hypot(dx, dy)
    if run == 0:
        return None
    ux, uy = dx / run, dy / run
    length = min(ARROW_LENGTH, run / 4)
    half = length / 4
    x, y = (start[0] + end[0]) / 2, (start[1] + end[1]) / 2
    tip = (x + ux * length / 2, y + uy * length / 2)
    tail = (x - ux * length / 2, y - uy * length / 2)
    left = (tail[0] - uy * half, tail[1] + ux * half)
    right = (tail[0] + uy * half, tail[1] - ux * half)
    return [tip, left, right]


def add_arrow(cmd, start, end):
    shape = arrow_shape(start, end)
    return cmd.add_polyline(shape, closed=True) if shape else None


def lines(cmd):
    return cmd.find(type=LINE)


@loricad.command("PIDLINE", "P&ID line")
def pid_line(cmd):
    start = cmd.get_point("Specify start point")
    end = cmd.get_point("Specify end point", base=start)
    line = cmd.add_polyline([start, end])
    arrow = add_arrow(cmd, start, end)
    tag(cmd, line, [arrow] if arrow else [])
    if arrow:
        cmd.set_data(arrow, {}, type=ARROW, refs={"line": [line]})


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


@loricad.command("PIDINFO", "P&ID information")
def pid_info(cmd):
    picked = cmd.get_object("Select a P&ID line or arrow", kinds=["line", "polyline"])
    if picked is None:
        return
    target = picked.entity_id
    kind = cmd.get_type(target)
    if kind == ARROW:
        on = cmd.get_refs(target).get("line", [])
        if on:
            cmd.say("A flow arrow of line %s." % cmd.get_data(on[0])["tag"])
        else:
            cmd.say("A flow arrow whose line is gone.")
    elif kind == LINE:
        count = len(cmd.get_refs(target).get("arrows", []))
        name = cmd.get_data(target)["tag"]
        cmd.say("Line %s with %d flow arrow%s." % (name, count, "" if count == 1 else "s"))
    else:
        cmd.say("That is not part of the P&ID.")


@loricad.command("PIDVALVE", "P&ID valve")
def pid_valve(cmd):
    at = cmd.get_point("Specify insertion point")
    size = cmd.get_keyword("Enter valve size", SIZES, default="DN50")
    name = "V-%d" % next_number(cmd, "next_valve")
    valve = cmd.add_block(VALVE_BLOCK, at, values={"TAG": name, "SIZE": size})
    cmd.set_data(valve, {"tag": name, "size": size}, type=VALVE)


def longest_run(entity):
    """The ends of the longest straight run of a line or polyline."""
    geometry = entity["geometry"]
    if geometry["type"] == "line":
        ends = [geometry["start"], geometry["end"]]
        bulges = []
    elif geometry["type"] == "polyline":
        ends = geometry["points"] + (geometry["points"][:1] if geometry["closed"] else [])
        bulges = geometry["bulges"]
    else:
        return None
    points = [(p["x"], p["y"]) for p in ends]
    runs = [
        (a, b)
        for i, (a, b) in enumerate(zip(points, points[1:]))
        if not (i < len(bulges) and bulges[i])
    ]
    return max(runs, key=lambda run: math.dist(*run), default=None)


def same_shape(entity, shape):
    points = entity["geometry"].get("points", [])
    return len(points) == len(shape) and all(
        math.dist((p["x"], p["y"]), q) < 1e-9 for p, q in zip(points, shape)
    )


def put_right(run, lines, copies=()):
    """Put the arrow of each of `lines` (ids) in the middle of its longest
    run, and give each of those in `copies` the next number. `run` is a command
    or a review: both read and change the drawing the same way."""
    own, wants_arrow = {}, set()
    for line in lines:
        arrows = run.get_refs(line).get("arrows", [])
        if arrows:
            wants_arrow.add(line)
        # A line copied without its arrow still refers to the original's.
        own[line] = [a for a in arrows if run.get_refs(a).get("line") == [line]]
    drawn = run.entities(list(own) + [a for arrows in own.values() for a in arrows])
    for line, arrows in own.items():
        if line not in drawn:
            continue
        ends = longest_run(drawn[line])
        shape = arrow_shape(*ends) if ends else None
        if arrows and shape:
            if not same_shape(drawn[arrows[0]], shape):
                run.patch(arrows[0], {"type": "polyline", "points": shape})
        elif shape and line in wants_arrow:
            arrows = [run.add_polyline(shape, closed=True)]
            run.set_data(arrows[0], {}, type=ARROW, refs={"line": [line]})
        if line in copies:
            tag(run, line, arrows)
        else:
            # Setting the data says this line has been seen to.
            run.set_data(line, run.get_data(line), refs={"arrows": arrows})
        for arrow in arrows[:1]:
            if arrow in drawn:
                run.set_data(arrow, {})


@loricad.review
def follow(review):
    """Keep lines and arrows together after the user's edits."""
    here = review.changed + review.copied + review.replaced
    lines = [o.entity_id for o in here if o.type == LINE]
    copies = {o.entity_id for o in review.copied if o.type == LINE}
    for arrow in (o for o in here if o.type == ARROW):
        for line in arrow.refs.get("line", []):
            if line in lines:
                continue
            if arrow in review.copied:
                # Copied without its line: an ordinary triangle from now on.
                review.set_data(arrow.entity_id, None)
            else:
                lines.append(line)
    put_right(review, lines, copies)
    for line in (o for o in review.erased if o.type == LINE):
        for arrow in line.refs.get("arrows", []):
            if review.get_refs(arrow).get("line", []) == []:
                review.delete(arrow)


@loricad.command("PIDCHECK", "Check the P&ID")
def pid_check(cmd):
    """See to what was edited while the plugin was not running."""
    marked = cmd.find(unreviewed=True)
    lines = [f.target for f in marked if f.type == LINE]
    for arrow in (f for f in marked if f.type == ARROW):
        on = arrow.refs.get("line", [])
        if not on:
            cmd.delete(arrow.target)
        elif on[0] not in lines:
            lines.append(on[0])
    for valve in (f for f in marked if f.type == VALVE):
        cmd.set_data(valve.target, valve.value)  # nothing of it has to follow
    # Two lines with one number: the later was copied.
    seen = {f.value["tag"] for f in cmd.find(type=LINE) if f.target not in lines}
    copies = set()
    for line in lines:
        name = cmd.get_data(line)["tag"]
        if name in seen:
            copies.add(line)
        seen.add(name)
    put_right(cmd, lines, copies)
    count = len(lines)
    cmd.say("Checked %d P&ID line%s." % (count, "" if count == 1 else "s"))


loricad.run()
