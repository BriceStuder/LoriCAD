# Writing a LoriCAD plugin

A plugin is a Python program that LoriCAD starts when the user switches it on. It adds commands the
user can type or click, asks for points and values, and draws. It runs as its own process with no
sandbox, so a crash in a plugin cannot take the drawing down.

This page is the author's guide. How plugins are built into the app (the wire protocol, the runner,
limits) is in `docs/ARCHITECTURE.md`, "Plugins"; what is not built yet is in `docs/parking_lot.md`.

## Start from a working plugin

Two plugins ship with the program, in `plugins/` in the repository. Copy the folder, change `id` and
`name` in `plugin.toml`, and edit `main.py`.

| Plugin | Read it to learn |
|---|---|
| `plugins/gears/` | The smallest complete plugin: one command, a form, a point prompt, drawing with attributes, remembered settings, maths kept apart and tested. Start here. |
| `plugins/example/` | Everything else: panels, a floating window, status bar items, events, contextual and hidden ribbon tabs, aliases, shortcuts and right-click items. |

## The package

A plugin is a folder (or a zip of its contents renamed `.lcplugin`):

```
plugin.toml     the manifest (required)
main.py         the entry script named by `entry`
icon.png        optional, shown on the Plugins page
README.md       optional
any other files your code needs (more .py files, data, images)
```

Switch it on in **Settings > Plugins**. Install a package or a folder from the same page, or put the
folder in the `plugins/` folder of your profile. Installing never switches a plugin on.

`plugin.toml` holds the id, name, version, `api = 1`, the entry script and the permissions it asks
for (`write` to draw, `read` to read the drawing, `commands`, `files`). It also declares the ribbon
buttons, command-line aliases, shortcuts and right-click items, so they exist before the plugin
starts, and what your objects are (below). Every field is commented in `plugins/gears/plugin.toml`.

Ribbon buttons go on a `tab`. A tab that is one of the usual tabs puts your panel on it; any other
name makes a tab shared by every plugin that names it alike. The built-in plugins use **Plugins**.

## What a command looks like

```python
import loricad

@loricad.command("HELLO", "Say hello")
def hello(cmd):
    p = cmd.get_point("Where?")      # waits for the user; Esc ends the command, nothing is drawn
    cmd.add_circle(p, 5)             # queued, not drawn yet
    cmd.say("Done.")                 # a line on the command line

loricad.run()                        # always the last line
```

- The function runs each time the user starts the command, and may wait as long as it likes.
- Everything added with `cmd.add_*` goes into the drawing as one undo step when the function returns.
  An exception, or Esc at a prompt, leaves the drawing as it was.
- Ask with `get_point`, `get_distance`, `get_angle` (radians), `get_number`, `get_string`,
  `get_keyword`, `get_object` (a click on an object, optionally of some `kinds` such as
  `["line", "polyline"]`), or several answers at once with `cmd.form`.
- Draw with `add_line`, `add_circle`, `add_polyline`, `add_rectangle`, or `add` for a ready-made entity.
  Extra keyword arguments (`color`, `layer_id`, `linetype`, `lineweight`) are the object's attributes.
- Place a block with `add_block(name, at, scale=1.0, rotation=0.0, values={"TAG": "V-1"})`, the
  values being its attributes by tag. The block can be one the drawing has, or your own: put
  `[content] blocks = "blocks/"` in `plugin.toml` and a `<name>.lcblock` file (saved with WBLOCK,
  named after its block) in that folder, and it is brought into the drawing the first time it is
  used. A block the drawing already has of that name is always used instead. Give your block its
  units: at scale 1 it then keeps its true size in a drawing in other units, as with INSERT.
- Each `add_*` returns a `Ref`: a name for the new object until the command ends (it has no id
  before then). Change objects with `patch`, `replace` and `delete`, and keep your own data on one
  with `set_data` (read it with `get_data`); each takes an id or a `Ref`, so you can draw an object
  and tag it in the same command:

  ```python
  line = cmd.add_polyline([start, end])
  cmd.set_data(line, {"service": "cooling water"}, type="line")
  ```

  `type` is your name for what the object is (letters, digits, `_` or `-`); left out, the object
  keeps the type it has. `cmd.find(type="line")` lists every object carrying your data (of that
  type), with this command's own changes, and `cmd.drawing_data()` and `set_drawing_data(value)`
  keep one entry of your own on the drawing itself, such as a numbering counter. The `pid` plugin
  (`plugins/pid/`) uses all of these.
- To link objects, name them in `refs`, not inside the value:
  `cmd.set_data(line, {...}, refs={"arrows": [arrow1, arrow2]})`, each an id or a `Ref`, and read
  them with `cmd.get_refs(line)`. A copy gets all of the original's data, and LoriCAD keeps its
  references right: objects copied together refer to each other's copies, and a paste in another
  drawing drops a reference to anything that was not pasted with it. An id inside the value would
  still name the original, or in another drawing some other object. An erased object is left out of
  what you read, so use `refs.get("arrows", [])`.
- To keep your objects right when the user edits them, review the edits:

  ```python
  @loricad.review
  def follow(review):
      for pipe in review.changed + review.copied + review.replaced:
          ...                        # pipe.entity_id, .type, .value, .refs, .source
      for pipe in review.erased:     # their last value and refs
          ...
      for pipe in review.data_changed:   # the user changed a field in Properties
          ...
  ```

  LoriCAD calls it after any edit (a command, a grip, Properties, an MCP client) to objects
  carrying your data, with the edit already in the drawing. `review.entities(ids)` gives them as
  they are now. What you change, with the methods a command has, joins the user's undo step;
  `review.refuse("Why")` takes the edit back. The user's command waits for you, so do only what the
  edit needs; you cannot ask the user anything. Your own edits are not reviewed, nor are undo and
  redo (`@loricad.on("objects.undone")` tells you, for state you keep outside the drawing).
- A copy has the original's data, number included: give it another in `review.copied`. An item of an
  array that was laid out again is in `review.replaced`: it is the same thing with a new id.
- An edit you could not review (your plugin was off, failed, or the user edited again first) leaves a
  mark. `cmd.find(unreviewed=True)` lists those objects; put them right and call `set_data` on each,
  which clears the mark. `PIDCHECK` in `plugins/pid/` shows this. An edit made in another program
  leaves none.
- To show your objects in the Properties panel, say what they are in `plugin.toml`:

  ```toml
  [[object]]
  type = "valve"                     # the `type` you give set_data
  name = "Valve"                     # what the user sees
  carriers = ["block_reference"]     # the kinds of object it may go on; left out: any
  data_version = 1
  double_click = "VALVEEDIT"         # optional: your command that a double-click on one runs

  [[object.field]]
  key = "size"                       # a key of the data, which must be a JSON object
  label = "Size"
  kind = "choice"                    # text, number, choice or checkbox
  choices = ["DN25", "DN50", "DN80"] # a number may have min and max, a text max_length
  ```

  The panel then lists "Valve (3)" and shows the fields. They can be changed only while your plugin
  is running and the data has a value of that kind under the key, so always write every key. A
  change is in the data already when your review gets it in `review.data_changed`: redraw what shows
  it (`review.patch(valve.entity_id, {"type": "insert", "values": {"SIZE": valve.value["size"]}})`),
  or refuse it.
- The declared types work elsewhere in the app too. **Power Select** finds objects by type and field
  (every DN50 valve), and `LIST` writes the fields out. In `[[menu]]` and `[[ribbon]]`, `kinds` takes
  `"<plugin id>:<type>"` beside the built-in kinds, so a button or menu item shows only when valves
  are selected: `kinds = ["pid:valve"]`. A command started by a double-click, or from the
  right-click menu with one object selected, has the object in `cmd.picked` (otherwise `None`, and it
  may be of any kind the menu item allows), so start it with
  `picked = cmd.picked or cmd.get_object("Select a valve")`. When the user repeats the command with
  Enter or Repeat, `cmd.picked` is `None`, so it asks for the next object.
- Raise `data_version` when the shape of your data changes. An older version of your plugin can then
  read the newer data and not change it: skip what is `read_only` in a review or `find` (or ask
  `cmd.is_read_only(id)`), since `set_data` on it fails. Older data is yours to bring up to date: its
  `data_version` says what it is.
- `loricad.data_dir()` is a folder you may write to, kept across updates. `loricad.plugin_dir()` is
  your own read-only package.

The SDK's docstrings (`sdk/python/loricad/__init__.py`) document every call.

## Worked example: the gears plugin

`GEAR` opens a form, asks for a centre and draws an involute spur gear, and optionally a second gear
meshing with it. Each file shows one habit worth copying.

**`gear_math.py`: keep the maths out of the plugin.** It imports nothing from LoriCAD and takes
plain numbers, so it is tested alone (`python -m unittest` in the folder) and reusable. Put your own
geometry in a module like this and keep `main.py` thin.

**`main.py`, step by step:**

1. `ask(cmd)` calls `cmd.form(...)` with a heading, number fields (with `min` and `max`), a dropdown,
   a checkbox and a separator. It returns `(button, values)`: the label of the button pressed, or
   `None` when the window was closed, and every control's value by id. Only "Draw" goes on.
2. The last values are saved as JSON in `loricad.data_dir()` and fed back into the form next time. A
   missing or damaged file falls back to defaults, and a failed save never fails the command.
3. The input is checked *before* the point is asked for, so the user is not made to click and then
   told it was wrong. A problem is reported with `cmd.say(...)` and `return`.
4. `cmd.get_point("Centre of the gear")` waits for a click or typed coordinates. Esc raises
   `loricad.Cancelled`, which the SDK handles, so the plugin has no cancel code.
5. `draw_gear` queues one closed polyline for the teeth, a circle for the bore and a grey circle for the
   pitch circle (a colour attribute). A mating gear is queued the same way, placed and phased so its
   teeth fall in the first gear's spaces. The whole pair is one undo step named "Draw a spur gear".
6. `cmd.say(...)` reports the sizes, and falling off the end of the function sends the drawing changes.

**`plugin.toml`:** one `[[ribbon]]` button on the shared **Plugins** tab, an `[[alias]]`
(`SPURGEAR`), and `[permissions] write = true`, because it draws and reads nothing.

**Limits of the gear itself:** the tooth is an involute sampled into straight segments with a plain
root arc, so there is no root fillet, profile shift or undercut correction, and it needs at least 8
teeth.

## Before you share it

- Run it with the plugin switched on and try the command, Esc at each prompt, and a bad value.
- Zip the folder's contents, rename the zip `.lcplugin`, and install it from the Plugins page.
- Plugins run as the user with no sandbox. List only the permissions you need.
