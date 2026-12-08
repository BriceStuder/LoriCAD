"""The LoriCAD plugin package.

A plugin is a program LoriCAD starts. It finds the app through the
environment, says hello with a token that is good for that one run, and then
asks for things: ``loricad.call("documents.list")``. What it may do is what its
``plugin.toml`` asked for and the user switched on; a request outside that comes
back as a ``LoriCADError`` with the code ``scope_denied``.

Only the standard library is used.
"""

import itertools
import json
import os
import socket
import struct

__all__ = [
    "API_VERSION",
    "Connection",
    "LoriCADError",
    "call",
    "connect",
    "documents",
    "entities",
    "layers",
    "selection",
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
        raise LoriCADError(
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
