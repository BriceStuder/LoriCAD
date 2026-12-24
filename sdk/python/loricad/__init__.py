"""The LoriCAD plugin package.

A plugin is a program LoriCAD starts. It finds the app through the
environment, says hello with a token that is good for that one run, and then
asks for things: ``loricad.call("documents.list")``. What it may do is what its
``plugin.toml`` asked for and the user switched on; a request outside that comes
back as a ``LoriCADError`` with the code ``scope_denied``.

Only the standard library is used.
"""

import collections
import itertools
import json
import os
import socket
import struct
import sys
import traceback

__all__ = [
    "API_VERSION",
    "Cancelled",
    "Command",
    "Connection",
    "Event",
    "Found",
    "LoriCADError",
    "Picked",
    "Point",
    "Ref",
    "Review",
    "Reviewed",
    "call",
    "command",
    "connect",
    "data_dir",
    "documents",
    "entities",
    "layers",
    "button",
    "checkbox",
    "dropdown",
    "heading",
    "number",
    "progress",
    "row",
    "slider",
    "text_input",
    "value",
    "on",
    "plugin_dir",
    "review",
    "run",
    "selection",
    "separator",
    "set_panel",
    "remove_panel",
    "text",
]

API_VERSION = 1

# The permission each operation needs (the app checks it again).
_READ = "drawing.read"
_WRITE = "drawing.write"
SCOPES = {
    "documents.list": _READ,
    "document.get": _READ,
    "entities.query": _READ,
    "entities.get": _READ,
    "layers.list": _READ,
    "selection.get": _READ,
    "geometry.measure": _READ,
    "geometry.intersections": _READ,
    "drawing.audit": _READ,
    "drawing.summary": _READ,
    "view.render": _READ,
    "calculate.evaluate": _READ,
    "commands.list": _READ,
    "events.poll": _READ,
    "operations.get": _READ,
    "operations.cancel": _READ,
    "entities.apply_batch": _WRITE,
    "layers.apply_batch": _WRITE,
    "entities.construct": _WRITE,
    "history.undo": _WRITE,
    "history.redo": _WRITE,
    # Answered by the plugin's own connection; every plugin may read.
    "plugin.register_command": _READ,
    "plugin.next_call": _READ,
    "plugin.prompt": _READ,
    "plugin.add": _READ,
    "plugin.edit": _READ,
    "plugin.say": _READ,
    "plugin.finish": _READ,
    "plugin.subscribe": _READ,
    "plugin.ext_get": _READ,
    "plugin.ext_set": _READ,
    "plugin.find": _READ,
    "plugin.reviews": _READ,
    "plugin.review_page": _READ,
    "plugin.refuse": _READ,
    "plugin.drawing_get": _READ,
    "plugin.drawing_set": _READ,
    "plugin.panel_set": _READ,
    "plugin.panel_remove": _READ,
    "plugin.panel_show": _READ,
    "plugin.ribbon_visible": _READ,
    "plugin.form": _READ,
    "plugin.status_set": _READ,
    "plugin.status_remove": _READ,
    "selection.set": "ui.selection",
    "selection.request": "ui.selection",
    "commands.invoke": "command.invoke",
    "commands.start_interactive": "command.invoke",
    "files.open": "file.read",
    "files.save": "file.write",
    "files.save_as": "file.write",
    "files.export": "file.write",
}

_FRAME_MAX = 8 * 1024 * 1024


class LoriCADError(Exception):
    """The app refused or could not do what was asked."""

    def __init__(self, code, message, retryable=False, details=None):
        super().__init__(f"{code}: {message}")
        self.code = code
        self.message = message
        self.retryable = retryable
        self.details = details or {}


def _open(endpoint):
    """The app's local socket: a named pipe on Windows, a Unix socket elsewhere."""
    if os.name == "nt":
        return open("\\\\.\\pipe\\" + endpoint, "r+b", buffering=0)
    sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    sock.connect(endpoint)
    return sock.makefile("rwb", buffering=0)


def _read_exactly(stream, count):
    data = b""
    while len(data) < count:
        chunk = stream.read(count - len(data))
        if not chunk:
            raise LoriCADError("instance_gone", "LoriCAD closed the connection")
        data += chunk
    return data


class Cancelled(LoriCADError):
    """The user cancelled the command (Esc), or it ended: stop what you were doing."""


class Connection:
    """One connection to the running app, one request at a time."""

    def __init__(self, endpoint=None, token=None, name=None):
        endpoint = endpoint or os.environ.get("LORICAD_ENDPOINT")
        token = token or os.environ.get("LORICAD_TOKEN")
        name = name or os.environ.get("LORICAD_PLUGIN_ID") or "plugin"
        if not endpoint or not token:
            raise LoriCADError(
                "instance_gone",
                "LORICAD_ENDPOINT and LORICAD_TOKEN are not set: "
                "this program must be started by LoriCAD",
            )
        self._stream = _open(endpoint)
        self._ids = itertools.count(1)
        self._send({"token": token, "api_versions": [API_VERSION], "client_name": name})
        reply = self._receive()
        if not reply.get("ok"):
            error = reply.get("error") or {}
            raise LoriCADError(
                error.get("code", "scope_denied"), error.get("message", "hello refused")
            )
        self.api_version = reply["api_version"]
        self.scopes = reply.get("scopes", [])

    def _send(self, message):
        payload = json.dumps(message).encode("utf-8")
        if len(payload) > _FRAME_MAX:
            raise LoriCADError("invalid_arguments", "the request is too large")
        self._stream.write(struct.pack(">I", len(payload)) + payload)

    def _receive(self):
        (length,) = struct.unpack(">I", _read_exactly(self._stream, 4))
        if length > _FRAME_MAX:
            raise LoriCADError("result_too_large", "the answer is too large")
        return json.loads(_read_exactly(self._stream, length).decode("utf-8"))

    def call(self, operation, arguments=None, deadline_ms=None):
        """Run one operation and return its result (the app's JSON, as Python)."""
        scope = SCOPES.get(operation)
        if scope is None:
            raise LoriCADError("invalid_arguments", f"unknown operation {operation!r}")
        request = {
            "api_version": str(API_VERSION),
            "request_id": f"p{next(self._ids)}",
            "scope": scope,
            "operation": operation,
            "arguments": arguments or {},
        }
        if deadline_ms is not None:
            request["deadline_ms"] = deadline_ms
        self._send(request)
        response = self._receive()
        if response.get("ok"):
            return response.get("result")
        error = response.get("error") or {}
        kind = Cancelled if error.get("code") == "cancelled" else LoriCADError
        raise kind(
            error.get("code", "internal_error"),
            error.get("message", "the request failed"),
            error.get("retryable", False),
            error.get("details"),
        )

    def close(self):
        try:
            self._stream.close()
        except OSError:
            pass


_connection = None


def connect():
    """The connection for this program, made on first use."""
    global _connection
    if _connection is None:
        _connection = Connection()
    return _connection


def call(operation, **arguments):
    """``call("entities.query", document_id=...)``: run one operation."""
    return connect().call(operation, arguments)


def documents():
    """The open drawings."""
    return call("documents.list")


def entities(document_id, **filters):
    """One page of a drawing's entities (``kinds``, ``layer_id``, ``cursor``...)."""
    return call("entities.query", document_id=document_id, **filters)


def layers(document_id):
    """A drawing's layers."""
    return call("layers.list", document_id=document_id)


def selection(document_id):
    """What is selected in a drawing."""
    return call("selection.get", document_id=document_id)


# ---------------------------------------------------------------------------
# Commands: what the user types in LoriCAD, answered by a function here.

Point = collections.namedtuple("Point", "x y")

_commands = {}


def _wire(point):
    """A point as the app reads it: ``(x, y)``, a ``Point`` or ``{"x":, "y":}``."""
    if isinstance(point, dict):
        return {"x": float(point["x"]), "y": float(point["y"])}
    x, y = point
    return {"x": float(x), "y": float(y)}


class _Run:
    """What a command and a review share: reading and keeping the plugin's
    data, and changing the drawing. Every change is held until the function
    returns, and then made at once. ``document_id`` is the drawing."""

    def __init__(self, connection, call):
        self._connection = connection
        self._id = call["call_id"]
        self.document_id = call.get("document_id")
        self._refs = 0

    def entities(self, ids):
        """The objects ``ids`` as they are now, before the changes
        this function makes: a dict of what ``entities()`` gives, by id. One that is not in
        the drawing is left out."""
        ids = [str(i) for i in ids]
        found = {}
        for start in range(0, len(ids), 1000):
            arguments = {"document_id": self.document_id, "ids": ids[start : start + 1000]}
            for entity in self._connection.call("entities.get", arguments)["entities"]:
                if entity is not None:
                    found[entity["id"]] = entity
        return found

    def say(self, text):
        """Print a line on the command line."""
        self._connection.call("plugin.say", {"call_id": self._id, "text": str(text)})

    def get_data(self, target):
        """What this plugin keeps on an object: ``target`` is an id from
        ``entities()``, or the ``Ref`` an ``add`` of this command returned. Any
        JSON value, or ``None`` when there is nothing. Data is the plugin's own,
        saved in the drawing's file, and goes with the object. A change made
        earlier in this command is seen."""
        arguments = {"call_id": self._id}
        arguments.update(_target(target))
        return self._connection.call("plugin.ext_get", arguments)["value"]

    def get_type(self, target):
        """The type this plugin gave an object with ``set_data``, or ``None``."""
        arguments = {"call_id": self._id}
        arguments.update(_target(target))
        return self._connection.call("plugin.ext_get", arguments)["type"]

    def get_refs(self, target):
        """The objects this plugin's data on ``target`` (an id or a ``Ref``)
        refers to: a dict of lists by the names ``set_data`` gave them, each
        object an id or a ``Ref``. An object that was erased is left out, and
        so is a list left empty (use ``refs.get("arrows", [])``)."""
        arguments = {"call_id": self._id}
        arguments.update(_target(target))
        return _refs(self._connection.call("plugin.ext_get", arguments)["refs"])

    def is_read_only(self, target):
        """Whether a newer version of this plugin wrote the data on ``target``
        (its type's ``data_version`` is above the one this ``plugin.toml``
        declares): it can be read, and ``set_data`` refuses to change it."""
        arguments = {"call_id": self._id}
        arguments.update(_target(target))
        return self._connection.call("plugin.ext_get", arguments)["read_only"]

    def set_data(self, target, value, type=None, refs=None):
        """Keep ``value`` (any JSON, up to 64 KiB; ``None`` forgets it) on an
        object: an id, or the ``Ref`` an ``add`` of this command returned, so
        an object can be tagged in the command that draws it. ``type`` is the
        plugin's name for what the object is (``"valve"``: letters, digits,
        ``_`` or ``-``), which ``find`` looks for; left out, the object keeps
        the type it has. ``refs`` names the objects this one refers to, in
        lists: ``refs={"arrows": [arrow1, arrow2], "tag": [label]}``, each an
        id or a ``Ref``. LoriCAD keeps them right when objects are copied
        together (the copies refer to each other) or pasted in another
        drawing, which it cannot do for ids inside ``value``; left out, the
        object keeps the references it has, and ``{}`` forgets them. It is
        saved with the drawing, with the rest of this
        command's changes as one undo step. The data gets the ``data_version``
        that ``plugin.toml`` declares for its type; data with a higher one is
        read-only (``is_read_only``). Needs write permission."""
        arguments = {"call_id": self._id, "value": value}
        if type is not None:
            arguments["type"] = type
        if refs is not None:
            arguments["refs"] = {name: [_target(t) for t in targets] for name, targets in refs.items()}
        arguments.update(_target(target))
        self._connection.call("plugin.ext_set", arguments)

    def find(self, type=None, unreviewed=False):
        """Every object carrying this plugin's data (of ``type``, if given),
        as the drawing will be when this command finishes: a list of
        ``Found`` (``target``: an id, or the ``Ref`` of an object this command
        added; ``type``; ``value``; ``refs``, as ``get_refs`` gives them;
        ``unreviewed``; ``data_version`` and ``read_only``). With ``unreviewed=True``, only those edited while this
        plugin was not there to review the edit, or was too late. The mark goes
        when ``set_data`` keeps something on the object, so set its data again
        once it is put right."""
        found = []
        offset = 0
        while offset is not None:
            arguments = {"call_id": self._id, "offset": offset}
            if type is not None:
                arguments["type"] = type
            if unreviewed:
                arguments["unreviewed"] = True
            page = self._connection.call("plugin.find", arguments)
            for item in page["objects"]:
                refs = _refs(item["refs"])
                one = Found(_named(item), item["type"], item["value"], refs, item["unreviewed"])
                one.data_version = item["data_version"]
                one.read_only = item["read_only"]
                found.append(one)
            offset = page["next"]
        return found

    def drawing_data(self):
        """What this plugin keeps on the drawing itself (a counter, a table),
        or ``None``. A change made earlier in this command is seen."""
        return self._connection.call("plugin.drawing_get", {"call_id": self._id})["value"]

    def set_drawing_data(self, value):
        """Keep ``value`` (any JSON, up to 64 KiB; ``None`` forgets it) on the
        drawing, saved with it and undone with this command's other changes.
        Needs write permission."""
        self._connection.call("plugin.drawing_set", {"call_id": self._id, "value": value})

    def _edit(self, operations):
        self._connection.call("plugin.edit", {"call_id": self._id, "operations": operations})

    def add(self, *entities):
        """Add entities, each a dict as ``entities.apply_batch`` takes:
        ``{"geometry": {"type": "line", ...}, "attributes": {...}}``. Returns a
        list with a ``Ref`` for each, to tag, change or delete it later in this
        command."""
        refs = []
        operations = []
        for entity in entities:
            self._refs += 1
            ref = Ref("r%d" % self._refs)
            refs.append(ref)
            operations.append({"op": "add", "client_ref": ref.name, "entity": entity})
        self._edit(operations)
        return refs

    def patch(self, target, geometry=None, **attributes):
        """Change some fields of an object (an id or a ``Ref``): ``geometry``
        is a dict of the fields to change with the object's ``type`` (as
        ``entities.apply_batch`` takes it, for example ``{"type": "line",
        "end": (5, 0)}``), and keyword arguments are attributes (``color``,
        ``layer_id``...). Of a block reference, ``insertion``, ``rotation``
        and attribute ``values`` can be changed: ``{"type": "insert",
        "values": {"SIZE": "DN80"}}``."""
        patch = {}
        if geometry is not None:
            patch["geometry"] = _points(geometry)
        if attributes:
            patch["attributes"] = attributes
        self._edit([{"op": "patch", "target": _target(target), "patch": patch}])

    def replace(self, target, entity):
        """Put a new entity (a dict as ``add`` takes) in place of an object
        (an id or a ``Ref``); its kind may change."""
        self._edit([{"op": "replace", "target": _target(target), "entity": entity}])

    def delete(self, target):
        """Erase an object (an id or a ``Ref``) when the command finishes."""
        self._edit([{"op": "delete", "target": _target(target)}])

    def add_line(self, start, end, **attributes):
        """Add a line; returns its ``Ref``."""
        return self.add(_entity({"type": "line", "start": _wire(start), "end": _wire(end)}, attributes))[0]

    def add_circle(self, center, radius, **attributes):
        """Add a circle; returns its ``Ref``."""
        geometry = {"type": "circle", "center": _wire(center), "radius": radius}
        return self.add(_entity(geometry, attributes))[0]

    def add_polyline(self, points, closed=False, **attributes):
        """Add a polyline; returns its ``Ref``."""
        geometry = {"type": "polyline", "points": [_wire(p) for p in points], "closed": closed}
        return self.add(_entity(geometry, attributes))[0]

    def add_block(self, name, at, scale=1.0, rotation=0.0, values=None, **attributes):
        """Insert block ``name`` at ``at``: one the drawing has or, if it has
        none of that name, one of this plugin's own (the ``.lcblock`` files in
        the folder ``[content] blocks`` names in ``plugin.toml``), brought
        into the drawing with this command. ``scale`` 1 is the block's true
        size: a block in millimetres is converted in a drawing in inches, as
        INSERT does (no units on either: no change). ``rotation`` is radians;
        ``values`` gives attribute values by tag (``{"TAG": "V-1"}``), the
        rest keeping their defaults. Returns its ``Ref``."""
        geometry = {"type": "insert", "block": name, "insertion": _wire(at), "scale": scale, "rotation": rotation}
        if values:
            geometry["values"] = {str(k): str(v) for k, v in values.items()}
        return self.add(_entity(geometry, attributes))[0]

    def add_rectangle(self, corner, opposite, **attributes):
        """Add a rectangle; returns its ``Ref``."""
        geometry = {"type": "rectangle", "min": _wire(corner), "max": _wire(opposite)}
        return self.add(_entity(geometry, attributes))[0]


class Command(_Run):
    """One run of a command: what the function receives. It asks the user
    through the ``get_*`` methods (each waits for the answer) and adds to the
    drawing with ``add``; everything added is put in the drawing as one undo
    step when the function returns, and nothing is kept if it is cancelled or
    raises.

    ``picked`` is the object the command was started on: a ``Picked`` when the
    user double-clicked one of a type whose ``double_click`` in ``plugin.toml``
    names this command, or picked it from the right-click menu with one object
    selected; otherwise ``None``."""

    def __init__(self, connection, call):
        super().__init__(connection, call)
        self.picked = None
        on = call.get("picked")
        if on is not None:
            self.picked = Picked(on["entity_id"], Point(on["point"]["x"], on["point"]["y"]), on["kind"])

    def _ask(self, kind, message, **extra):
        arguments = {"call_id": self._id, "kind": kind, "message": message}
        arguments.update({k: v for k, v in extra.items() if v is not None})
        return self._connection.call("plugin.prompt", arguments)

    def get_point(self, message, base=None, default=None):
        """Ask for a point; returns a ``Point``. ``base`` draws a rubber band."""
        answer = self._ask(
            "point",
            message,
            base=_wire(base) if base is not None else None,
            default=_wire(default) if default is not None else None,
        )
        return Point(answer["point"]["x"], answer["point"]["y"])

    def get_distance(self, message, base=None, default=None):
        """Ask for a length (typed, or two points); returns a float."""
        base = _wire(base) if base is not None else None
        return self._ask("distance", message, base=base, default=default)["value"]

    def get_angle(self, message, base=None, default=None):
        """Ask for an angle; returns radians, counter-clockwise."""
        base = _wire(base) if base is not None else None
        return self._ask("angle", message, base=base, default=default)["value"]

    def get_number(self, message, default=None):
        return self._ask("number", message, default=default)["value"]

    def get_string(self, message, default=None):
        return self._ask("string", message, default=default)["value"]

    def get_keyword(self, message, keywords, default=None):
        """Ask the user to pick one of ``keywords``; returns the chosen one."""
        return self._ask("keyword", message, keywords=list(keywords), default=default)["keyword"]

    def get_object(self, message, kinds=None, keywords=None):
        """Ask the user to click an object. ``kinds`` limits it to some kinds
        (``"line"``, ``"polyline"``, ``"block_reference"``...; any by
        default): a click on another kind says so and asks again. Returns a
        ``Picked`` (``entity_id``, ``point`` clicked, ``kind``), the keyword
        when one of ``keywords`` is answered, or ``None`` for Enter."""
        answer = self._ask(
            "object",
            message,
            kinds=list(kinds) if kinds else None,
            keywords=list(keywords) if keywords else None,
        )
        if "keyword" in answer:
            return answer["keyword"]
        if answer.get("entity_id") is None:
            return None
        point = Point(answer["point"]["x"], answer["point"]["y"])
        return Picked(answer["entity_id"], point, answer["kind"])

    def form(self, title, items, buttons=None):
        """Show a form and wait for the user to answer it. ``items`` are the
        panel items (``checkbox``, ``text_input``, ``number``, ``slider``,
        ``dropdown``, ``heading``, ``text``, ``value``, ``progress``, ``row``,
        ``separator``; not ``button``); ``buttons`` are the labels, left to
        right, the last one the default (Enter); the default is OK and Cancel.
        Returns ``(button, values)``: the label of the button pressed, or
        ``None`` when the form was closed with Esc, and a dict of every
        control's value by id."""
        reply = self._connection.call(
            "plugin.form",
            {"call_id": self._id, "title": title, "items": list(items), "buttons": buttons or []},
        )
        return reply["button"], reply["values"]


class Review(_Run):
    """An edit to objects carrying this plugin's data, for the function
    ``@loricad.review`` registers. The edit is in the drawing already;
    ``command`` is the name of its undo step (``"Stretch"``). What it did is in
    these lists of ``Reviewed``:

    ``changed``   objects whose geometry or properties are different now
    ``erased``    objects that are gone, with their last ``value`` and ``refs``
    ``copied``    copies, which have their original's data (``source``)
    ``replaced``  objects that took the place of ``source``, which is gone (the
                  items of an array that was laid out again)
    ``data_changed``  objects whose data the user changed in the Properties
                  panel (``[[object.field]]`` in ``plugin.toml``); ``value``
                  is the new data

    Change what has to follow with the same methods a command has (``patch``,
    ``set_data``, ``add_line``...): it becomes part of the same undo step. Or
    ``refuse`` the edit. A review cannot ask the user anything."""

    def __init__(self, connection, review):
        super().__init__(connection, review)
        self.command = review["command"]
        self.changed = []
        self.erased = []
        self.copied = []
        self.replaced = []
        self.data_changed = []
        lists = {
            "changed": self.changed,
            "erased": self.erased,
            "copied": self.copied,
            "replaced": self.replaced,
            "data_changed": self.data_changed,
        }
        offset = 0
        while offset is not None:
            page = connection.call("plugin.review_page", {"call_id": self._id, "offset": offset})
            for item in page["objects"]:
                # An effect a later LoriCAD adds is not one this knows.
                if item["effect"] in lists:
                    lists[item["effect"]].append(Reviewed(item))
            offset = page["next"]

    def refuse(self, message):
        """Take the edit back and tell the user why (up to 300 characters).
        The function ends here: this raises ``Cancelled``. Needs write
        permission."""
        self._connection.call("plugin.refuse", {"call_id": self._id, "message": str(message)})
        raise Cancelled("cancelled", "the edit was refused")


class Reviewed:
    """What an edit did to one object: its ``entity_id``, the ``type``,
    ``value`` and ``refs`` this plugin keeps on it, and the ``source`` it is a
    copy of or stands in for (``None`` when there is none in this drawing).
    ``data_version`` is the version the data is in, and ``read_only`` whether
    that is newer than this plugin's, which then must leave it alone."""

    __slots__ = ("entity_id", "source", "type", "value", "refs", "data_version", "read_only")

    def __init__(self, item):
        self.entity_id = item["entity_id"]
        self.source = item["from"]
        self.type = item["type"]
        self.value = item["value"]
        self.refs = _refs(item["refs"])
        self.data_version = item["data_version"]
        self.read_only = item["read_only"]

    def __repr__(self):
        return "Reviewed(%r, %r, %r)" % (self.entity_id, self.type, self.value)


class Picked:
    """An object the user clicked: its id, the point clicked and its kind."""

    __slots__ = ("entity_id", "point", "kind")

    def __init__(self, entity_id, point, kind):
        self.entity_id = entity_id
        self.point = point
        self.kind = kind

    def __repr__(self):
        return "Picked(%r, %r, %r)" % (self.entity_id, self.point, self.kind)


class Found:
    """An object ``find`` returned: ``target`` (an id, or a ``Ref``), the
    ``type`` the plugin gave it, the ``value`` it keeps on it, the ``refs`` of
    that value (lists of objects by name) and whether it is ``unreviewed``.
    ``data_version`` is the version the data is in, and ``read_only`` whether
    that is newer than this plugin's."""

    __slots__ = ("target", "type", "value", "refs", "unreviewed", "data_version", "read_only")

    def __init__(self, target, type, value, refs, unreviewed=False):
        self.target = target
        self.type = type
        self.value = value
        self.refs = refs
        self.unreviewed = unreviewed
        self.data_version = 1
        self.read_only = False

    def __repr__(self):
        return "Found(%r, %r, %r)" % (self.target, self.type, self.value)


class Ref:
    """An object a command added: it has no id until the command finishes, so
    the command names it with this to tag, change or delete it."""

    __slots__ = ("name",)

    def __init__(self, name):
        self.name = name

    def __repr__(self):
        return "Ref(%r)" % self.name

    def __eq__(self, other):
        return isinstance(other, Ref) and other.name == self.name

    def __hash__(self):
        return hash(("Ref", self.name))


def _target(target):
    """An object by id, or by the ``Ref`` an add of this command returned."""
    if isinstance(target, Ref):
        return {"client_ref": target.name}
    return {"entity_id": str(target)}


def _named(item):
    """The other way round: an id, or a ``Ref``."""
    return Ref(item["client_ref"]) if "client_ref" in item else item["entity_id"]


def _refs(lists):
    return {name: [_named(item) for item in items] for name, items in lists.items()}


def _is_pair(value):
    return (
        isinstance(value, (tuple, list))
        and len(value) == 2
        and all(isinstance(v, (int, float)) and not isinstance(v, bool) for v in value)
    )


def _points(geometry):
    """A geometry dict with each (x, y) pair, alone or in a list, written as
    the wire's point."""

    def convert(value):
        if _is_pair(value):
            return _wire(value)
        if isinstance(value, list) and value and all(_is_pair(v) for v in value):
            return [_wire(v) for v in value]
        return value

    return {key: convert(value) for key, value in geometry.items()}


def _entity(geometry, attributes):
    entity = {"geometry": geometry}
    if attributes:
        entity["attributes"] = attributes
    return entity


def plugin_dir():
    """The folder this plugin was installed in (read-only: an update replaces it)."""
    return os.environ.get("LORICAD_PLUGIN_DIR") or os.getcwd()


def data_dir():
    """A folder of this plugin's own to keep settings and files in.

    It is made before the plugin starts and kept when the plugin is updated or
    removed from the list; ``None`` when the app could not make one.
    """
    return os.environ.get("LORICAD_DATA_DIR")


Event = collections.namedtuple("Event", "name data")
Event.__doc__ = "Something that happened in LoriCAD: its ``name`` and a ``data`` dict."

# Handlers by event name, in the order they were registered.
_handlers = collections.defaultdict(list)


def on(name):
    """Call the function when the event ``name`` happens, with an ``Event``::

        @loricad.on("document.opened")
        def opened(event):
            print("opened", event.data["title"])

    The events are ``document.opened`` (title), ``document.closed``,
    ``document.activated``, ``document.saved`` (the drawing had unsaved
    changes and has none), ``selection.changed`` (count), ``command.started``
    and ``command.ended`` (name), and ``objects.undone`` (``ids``: undo or redo
    touched these objects carrying this plugin's data, which are not reviewed;
    ``more`` when there are others). Each carries ``document_id`` where it is
    about a drawing. The plugin must have read permission, but for
    ``objects.undone``. Handlers run one at
    a time, on the plugin's one thread, so an event that happens while a
    command is running is heard when the command's function returns.
    """

    def register(function):
        _handlers[name].append(function)
        return function

    return register


def heading(text):
    """A bold line for ``set_panel``."""
    return {"type": "heading", "text": str(text)}


def text(text):
    """A line of plain text for ``set_panel``."""
    return {"type": "text", "text": str(text)}


def button(button_id, label):
    """A button for ``set_panel``; pressing it sends ``panel.clicked``."""
    return {"type": "button", "id": str(button_id), "label": str(label)}


def separator():
    """A dividing line for ``set_panel``."""
    return {"type": "separator"}


def value(label, text):
    """A caption with a read-only value beside it, for ``set_panel``."""
    return {"type": "value", "label": str(label), "text": str(text)}


def progress(fraction, label=""):
    """A bar from 0 to 1, with an optional label, for ``set_panel``."""
    return {"type": "progress", "fraction": float(fraction), "label": str(label)}


def checkbox(item_id, label, value=False):
    """A checkbox; changing it sends ``panel.changed`` with True or False."""
    return {"type": "checkbox", "id": str(item_id), "label": str(label), "value": bool(value)}


def text_input(item_id, label, value=""):
    """A one-line text field; ``panel.changed`` is sent with the text when the
    user presses Enter or leaves the field."""
    return {"type": "text_input", "id": str(item_id), "label": str(label), "value": str(value)}


def number(item_id, label, value=0.0, min=None, max=None):
    """A number the user types or drags, kept within ``min`` and ``max`` when
    given; ``panel.changed`` is sent when the edit or the drag ends."""
    item = {"type": "number", "id": str(item_id), "label": str(label), "value": float(value)}
    if min is not None:
        item["min"] = float(min)
    if max is not None:
        item["max"] = float(max)
    return item


def slider(item_id, label, value, min, max):
    """A slider from ``min`` to ``max``; ``panel.changed`` is sent when the drag ends."""
    return {
        "type": "slider",
        "id": str(item_id),
        "label": str(label),
        "value": float(value),
        "min": float(min),
        "max": float(max),
    }


def dropdown(item_id, label, options, value=""):
    """A list of choices (strings); ``panel.changed`` is sent with the chosen
    text. With no ``value`` the first choice shows."""
    return {
        "type": "dropdown",
        "id": str(item_id),
        "label": str(label),
        "options": [str(o) for o in options],
        "value": str(value),
    }


def row(*items):
    """Up to 8 controls side by side. A row holds no other row."""
    return {"type": "row", "items": list(items)}


def set_panel(panel_id, title, items, tab=False, window=False):
    """Show (or replace) a panel of your own in LoriCAD's Plugin Panels tab::

        loricad.set_panel("tools", "Tools", [
            loricad.heading("Rays"),
            loricad.button("go", "Draw rays"),
        ])

        @loricad.on("panel.clicked")
        def clicked(event):
            print(event.data["panel"], event.data["button"])

    ``items`` come from ``heading``, ``text``, ``value``, ``progress``,
    ``separator``, ``button``, the controls ``checkbox``, ``text_input``,
    ``number``, ``slider`` and ``dropdown``, and ``row``. A control's ``id``
    must be unique in its panel. Controls report with ``panel.changed``
    (``event.data["panel"]``, ``["item"]`` and ``["value"]``)::

        loricad.set_panel("opts", "Options", [
            loricad.number("count", "Count", 8, min=1, max=100),
            loricad.checkbox("closed", "Closed", True),
        ])

        @loricad.on("panel.changed")
        def changed(event):
            print(event.data["item"], event.data["value"])

    With ``tab=True`` the panel gets a dock tab of its own (beside Layers the
    first time; the user can move or close it) instead of a section in the
    shared Plugin Panels tab, which then only lists it with a Show button. The
    tab goes when the plugin calls ``remove_panel`` or is switched off.

    With ``window=True`` the panel is a window of its own over the drawing that the
    user can move and close; it does not stop anything, so the drawing and the
    command line keep working while it is open. Closing it sends ``panel.closed``
    (``event.data["panel"]``); setting the panel again keeps it closed, and
    ``show_panel(panel_id)`` (or the Show button in Plugin Panels) opens it again.
    A panel is a tab or a window, not both.

    Call it again to change what is shown. A control keeps what the user did
    to it when you send the value you sent before; send a different value to
    change it. A plugin may have 8 panels of 100 items.
    """
    call(
        "plugin.panel_set",
        panel=panel_id,
        title=title,
        items=list(items),
        tab=bool(tab),
        window=bool(window),
    )


def show_ribbon_tab(tab, visible=True):
    """Show (or, with ``visible=False``, hide) the ribbon tab ``tab`` that your
    ``plugin.toml`` declares with ``[[ribbon]]`` records, or your panel on a usual
    tab of that title. A record with ``hidden = true`` starts hidden until you show
    it. Records with ``when`` or ``kinds`` also follow the selection."""
    call("plugin.ribbon_visible", tab=tab, visible=bool(visible))


def show_panel(panel_id):
    """Open the window of one of this plugin's panels again after the user closed it."""
    call("plugin.panel_show", panel=panel_id)


def set_status(item_id, text, tooltip="", command=None):
    """Keep ``text`` (up to 40 characters) in the status bar, at the right, under
    ``item_id``; set it again to change it. ``tooltip`` shows on hover. Clicking
    it runs your command named ``command``, or, without one, sends you
    ``status.clicked`` with ``{"item": item_id}``. Up to four items a plugin."""
    call("plugin.status_set", item=item_id, text=str(text), tooltip=tooltip, command=command)


def remove_status(item_id):
    """Take a status bar item away."""
    call("plugin.status_remove", item=item_id)


def remove_panel(panel_id):
    """Take one of this plugin's panels away."""
    call("plugin.panel_remove", panel=panel_id)


def command(name, label=None):
    """Register a function as the command ``name`` (what the user types)::

        @loricad.command("HELLO", "Say hello")
        def hello(cmd):
            cmd.say("Hello from a plugin")
    """

    def register(function):
        _commands[name.strip().upper()] = (label or name, function)
        return function

    return register


_reviewers = []


def review(function):
    """Call the function when an edit touches objects carrying this plugin's
    data, with a ``Review``::

        @loricad.review
        def check(review):
            for pipe in review.changed:
                ...

    It hears of every command, grip, palette and automation edit, but not of
    this plugin's own, nor of undo and redo. The user's command waits for the
    function to return, so do only what the edit needs. Edits made while the
    plugin is not running leave a mark: ``cmd.find(unreviewed=True)``."""
    _reviewers.append(function)
    return function


def _run_review(connection, raw):
    try:
        edit = Review(connection, raw)
        for reviewer in _reviewers:
            reviewer(edit)
    except Cancelled:
        return  # refused, or the edit was cancelled or overtaken by another
    except Exception as error:  # a plugin's bug must not stop the plugin
        traceback.print_exc(file=sys.stderr)
        _finish(connection, raw["call_id"], error=str(error) or type(error).__name__)
        return
    _finish(connection, raw["call_id"])


def _finish(connection, call_id, **arguments):
    """End a command or a review. LoriCAD has told the user of anything that went wrong."""
    try:
        connection.call("plugin.finish", {"call_id": call_id, **arguments})
    except LoriCADError as error:
        if error.code == "instance_gone":
            raise
        if error.code not in ("cancelled", "stale_revision"):
            print(error, file=sys.stderr)


def _run_call(connection, call):
    entry = _commands.get(call["command"].upper())
    if entry is None:
        connection.call("plugin.finish", {"call_id": call["call_id"], "error": "unknown command"})
        return
    cmd = Command(connection, call)
    try:
        entry[1](cmd)
    except Cancelled:
        return  # the app has already ended the command
    except Exception as error:  # a plugin's bug must not stop the plugin
        traceback.print_exc(file=sys.stderr)
        try:
            connection.call("plugin.finish", {"call_id": call["call_id"], "error": str(error)})
        except Cancelled:
            pass
        return
    _finish(connection, call["call_id"])


def _run_event(raw):
    event = Event(raw["name"], raw.get("data") or {})
    for handler in list(_handlers.get(event.name, ())):
        try:
            handler(event)
        except Exception:  # a plugin's bug must not stop the plugin
            traceback.print_exc(file=sys.stderr)


def run():
    """Register the commands and serve them until LoriCAD stops this program."""
    connection = connect()
    for name, (label, _) in _commands.items():
        connection.call("plugin.register_command", {"name": name, "label": label})
    if _handlers:
        connection.call("plugin.subscribe", {"events": sorted(_handlers)})
    if _reviewers:
        connection.call("plugin.reviews", {"on": True})
    while True:
        try:
            reply = connection.call("plugin.next_call", {"wait_ms": 20000})
        except LoriCADError as error:
            if error.code == "instance_gone":
                return
            raise
        if reply.get("call"):
            _run_call(connection, reply["call"])
        elif reply.get("review"):
            _run_review(connection, reply["review"])
        elif reply.get("event"):
            _run_event(reply["event"])
