"""The example plugin: three commands that draw from a few answers.

A plugin is a Python program the app starts. It registers commands with
@loricad.command, and each one is a function that gets a `cmd` to ask the user
with (get_point, get_distance, get_number, ...) and to draw with (add_line,
add_polyline, ...). Everything a command adds goes into the drawing as one undo
step when the function returns. Pressing Esc at a prompt cancels it and nothing
is drawn.
"""

import math

import loricad


@loricad.command("RAYS", "Draw rays from a point")
def rays(cmd):
    centre = cmd.get_point("Centre of the rays")
    # `base` makes the app draw a rubber band from the centre while it waits.
    length = cmd.get_distance("Length of a ray", base=centre)
    count = int(cmd.get_number("Number of rays", default=12))
    if count < 1 or count > 360:
        cmd.say("Give a number of rays from 1 to 360.")
        return
    for i in range(count):
        angle = 2 * math.pi * i / count
        end = (centre.x + length * math.cos(angle), centre.y + length * math.sin(angle))
        cmd.add_line(centre, end)
    cmd.say(f"{count} rays drawn.")
    drawn["rays"] += count
    if drawn["shown"]:
        show_tally()
    # A status bar item the plugin keeps up to date; clicking it runs TARGET.
    loricad.set_status("last", f"Example: {count} rays", "Click to draw a target", command="TARGET")


@loricad.command("STAR", "Draw a star")
def star(cmd):
    centre = cmd.get_point("Centre of the star")
    outer = cmd.get_distance("Outer radius", base=centre)
    points = int(cmd.get_number("Number of points", default=5))
    if points < 3 or points > 100:
        cmd.say("Give a number of points from 3 to 100.")
        return
    inner = outer * 0.4
    corners = []
    for i in range(points * 2):
        radius = outer if i % 2 == 0 else inner
        angle = math.pi / 2 + math.pi * i / points
        corners.append((centre.x + radius * math.cos(angle), centre.y + radius * math.sin(angle)))
    cmd.add_polyline(corners, closed=True)


@loricad.command("TARGET", "Draw a target")
def target(cmd):
    # A form asks for several answers at once; it waits until a button is pressed.
    button, values = cmd.form(
        "Target",
        [
            loricad.number("rings", "Rings", 4, min=1, max=50),
            loricad.number("gap", "Gap between rings", 5.0, min=0.1),
            loricad.checkbox("cross", "Add crosshairs", True),
        ],
        buttons=["Cancel", "Draw"],
    )
    if button != "Draw":
        return
    centre = cmd.get_point("Centre of the target")
    gap = values["gap"]
    rings = int(values["rings"])
    for i in range(1, rings + 1):
        cmd.add_circle(centre, gap * i)
    if values["cross"]:
        reach = gap * rings * 1.2
        cmd.add_line((centre.x - reach, centre.y), (centre.x + reach, centre.y))
        cmd.add_line((centre.x, centre.y - reach), (centre.x, centre.y + reach))


drawn = {"rays": 0, "shown": False}


def show_tally():
    # A panel with window=True is a floating window that does not stop anything: the
    # drawing and the command line keep working while it is open. Setting it again
    # changes what it shows (a window the user closed stays closed).
    loricad.set_panel(
        "tally",
        "Tally",
        [loricad.value("Rays drawn", str(drawn["rays"])), loricad.text("Draw more with RAYS.")],
        window=True,
    )


@loricad.command("TALLY", "Show the tally window")
def tally(cmd):
    drawn["shown"] = True
    show_tally()
    # Show the ribbon tab this plugin declares hidden.
    loricad.show_ribbon_tab("Tally")
    loricad.show_panel("tally")  # open it again if it was closed


# Hand over to the app: this serves the commands until the app stops the plugin.
loricad.run()
