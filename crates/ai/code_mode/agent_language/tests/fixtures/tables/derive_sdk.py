"""Derive sdk.json, the fixture table for the spec's examples and attacks,
from a full generated kind table (packages/sdk-mcp's kinds.json).

It keeps the receivers in KEEP with every member they have, except members
whose kinds name a receiver outside KEEP (those are dropped, so they read as
absent), and the shapes those members use. Summaries are dropped; each
receiver keeps its permission entity, and `entities` keeps those used.

    python3 derive_sdk.py <path to kinds.json> > sdk.json
"""

import json
import sys

KEEP = [
    "macro",
    "tasks", "Task", "Task.access", "Task.canvas",
    "documents", "Document", "Document.access", "Document.canvas",
    "Spreadsheet", "Spreadsheet.access", "Spreadsheet.canvas",
    "channels", "Channel", "Message", "Comment",
    "email", "EmailThread", "EmailMessage",
    "users", "User",
    "search", "routines", "Routine",
    "agentSessions", "AgentSession",
    "CodeExecution", "CodeExecution.reviews", "CodeExecution.views", "SessionReview",
    "PropertyDefinition",
    "StaticImage", "GeneratedImage", "CanvasRenderImage",
    # The classes a search hit's `entity` can be (example 10).
    "CalendarEvent", "CallRecord", "Chat", "Company", "Project",
]


def names(kind, types, seen_shapes):
    """Every receiver a kind names, following shapes."""
    if isinstance(kind, str):
        return set()
    (tag, value), = kind.items()
    if tag == "object":
        return set(value)
    if tag == "shape":
        if value in seen_shapes:
            return set()
        return names(types[value], types, seen_shapes | {value})
    if tag in ("list", "promise", "stream"):
        return names(value, types, seen_shapes)
    if tag in ("tuple", "oneOf"):
        return set().union(*(names(k, types, seen_shapes) for k in value))
    if tag == "record":
        return set().union(*(names(k, types, seen_shapes) for k in value.values()))
    raise ValueError(tag)


def shapes(kind, types, out):
    if isinstance(kind, str):
        return
    (tag, value), = kind.items()
    if tag == "shape":
        if value not in out:
            out.add(value)
            shapes(types[value], types, out)
    elif tag in ("list", "promise", "stream"):
        shapes(value, types, out)
    elif tag in ("tuple", "oneOf"):
        for k in value:
            shapes(k, types, out)
    elif tag == "record":
        for k in value.values():
            shapes(k, types, out)


def main():
    full = json.load(open(sys.argv[1]))
    types = full["types"]
    keep = set(KEEP)
    used_shapes = set()
    receivers = {}

    for name in KEEP:
        source = full["receivers"][name]
        members = {}
        for member, entry in source["members"].items():
            if entry != "hidden":
                (form, body), = entry.items()
                kind = body["kind"] if form == "prop" else body["returns"]
                if not names(kind, types, frozenset()) <= keep:
                    continue
                shapes(kind, types, used_shapes)
                body = {k: v for k, v in body.items() if k != "summary"}
                entry = {form: body}
            members[member] = entry
        receiver = {k: v for k, v in source.items() if k in ("class", "extends", "entity")}
        receiver["members"] = members
        receivers[name] = receiver

    kept_types = {}
    for name, kind in types.items():
        if (name in keep or name in used_shapes or name == "Macro") and names(kind, types, frozenset()) <= keep:
            shapes(kind, types, used_shapes)
    for name, kind in types.items():
        if (name in keep or name in used_shapes or name == "Macro") and names(kind, types, frozenset()) <= keep:
            kept_types[name] = kind

    table = {
        "version": 1,
        "sdk": "fixture:" + full["sdk"],
        "context": full["context"],
        "receivers": receivers,
        "types": kept_types,
        "images": [i for i in full["images"] if i in keep],
        "errorFields": full["errorFields"],
        "entities": [
            e for e in full["entities"]
            if any(r["entity"] == e["entity"] for r in receivers.values())
        ],
    }
    json.dump(table, sys.stdout, indent=1, sort_keys=True)
    sys.stdout.write("\n")


main()
