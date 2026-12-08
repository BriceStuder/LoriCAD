"""The example plugin: two commands that draw from a few answers.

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
    count = int(cmd.get_number("Number of rays <12>", default=12))
    if count < 1 or count > 360:
        cmd.say("Give a number of rays from 1 to 360.")
        return
    for i in range(count):
        angle = 2 * math.pi * i / count
        end = (centre.x + length * math.cos(angle), centre.y + length * math.sin(angle))
        cmd.add_line(centre, end)
    cmd.say(f"{count} rays drawn.")


@loricad.command("STAR", "Draw a star")
def star(cmd):
    centre = cmd.get_point("Centre of the star")
    outer = cmd.get_distance("Outer radius", base=centre)
    points = int(cmd.get_number("Number of points <5>", default=5))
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


# Hand over to the app: this serves the commands until the app stops the plugin.
loricad.run()
