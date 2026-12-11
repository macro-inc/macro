"""Ban redundant tooltips whose text is >70% similar to visible trigger text.

Tooltips should add genuinely useful context (extra description, keyboard
shortcut, or overflow reveal), not echo a label that is already visible on
screen. Evaluates static strings and localized `t('ns.key')` expressions across
all repository locales using Unicode NFKC + casefold normalization.

Dynamic text is compared too, with each expression the check cannot resolve
standing for itself: a tooltip whose expression is one its trigger renders
(`label={name()}` around `{name()}`), or whose template reads like the
trigger's text, repeats it. A `Tooltip` whose own trigger truncates its text
reveals that text, so it must pass `measureTarget` to open only when the text
is cut off. Existing violations are tracked in BASELINE so counts can only
shrink.
"""

from __future__ import annotations

import difflib
import html
import json
import os
import re
import subprocess
import sys
import unicodedata
from collections import ChainMap, Counter, defaultdict
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path

SIMILARITY_THRESHOLD = 0.70

# Components whose tooltip is internally gated on text overflow (measureTarget)
# or automatically disabled whenever the visible caption is shown.
SELF_GATING_TOOLTIP_COMPONENTS = frozenset(
    {
        "ViewBreadcrumbs.Button",
        "ViewBreadcrumbs.ReturnButton",
        "RibbonTextButton",
        "RibbonLargeButton",
        "RibbonSplitButton",
    }
)

# Components that render their `label` prop visibly unless `size="icon-*"`.
LABELED_TOOLTIP_COMPONENTS = frozenset(
    {
        "HeaderActionButton",
    }
)

TOOLTIP_WRAPPER_TAGS = frozenset({"Tooltip", "SimpleTooltip"})
TOOLTIP_ROOT_TAGS = frozenset({"Tooltip.Root", "KTooltip", "KobalteTooltip"})
TOOLTIP_TRIGGER_TAGS = frozenset(
    {"Tooltip.Trigger", "KTooltip.Trigger", "KobalteTooltip.Trigger"}
)
TOOLTIP_CONTENT_TAGS = frozenset(
    {"Tooltip.Content", "KTooltip.Content", "KobalteTooltip.Content"}
)
TOOLTIP_PORTAL_TAGS = frozenset(
    {"Tooltip.Portal", "KTooltip.Portal", "KobalteTooltip.Portal"}
)

# Files allowed to keep violations. Only lower or remove counts.
BASELINE: dict[str, int] = {}

JS_STRING_ESCAPE = {
    "n": "\n",
    "r": "\r",
    "t": "\t",
    "\\": "\\",
    "'": "'",
    '"': '"',
    "`": "`",
}

EXPR_PREFIX_KEYWORDS = frozenset(
    {
        "return",
        "else",
        "case",
        "default",
        "yield",
        "await",
        "throw",
        "do",
        "typeof",
        "void",
        "in",
        "of",
        "new",
        "delete",
    }
)

TAG_OPEN_RE = re.compile(r"<([A-Za-z][A-Za-z0-9_.-]*)(?=[\s/>])")
TOKEN_RE = re.compile(r"\u27e6[^\u27e7]*\u27e7")
TRUNCATE_CLASS_RE = re.compile(r"(?<![\w-])truncate(?![\w-])")
# Components that render a prop as their visible text.
TEXT_PROP_COMPONENTS = {"TruncatedText": "text", "TruncatedCellText": "text"}
# Variants that apply only where tooltips never open.
TOUCH_VARIANTS = frozenset({"touch", "mobile"})
CLASS_TOKEN_RE = re.compile(r"[^\s'\"`,{}()]+")
DISPLAY_UTILITY_RE = re.compile(
    r"^(?:block|inline|inline-block|flex|inline-flex|grid|inline-grid|table|"
    r"contents|flow-root|list-item|line-clamp-\d+)$"
)
HTML_LOWER_TAG_RE = re.compile(r"^[a-z][a-z0-9-]*$")
T_CALL_RE = re.compile(
    r"""^\s*t\(\s*(['"])([^'"]+)\1\s*(?:,\s*(\{.*\})\s*)?,?\s*\)\s*$""",
    re.DOTALL,
)
STATIC_STR_RE = re.compile(
    r"""^\s*(?:'((?:\\.|[^'\\])*)'|"((?:\\.|[^"\\])*)"|`((?:\\.|[^`$\\])*)`)\s*$""",
    re.DOTALL,
)
STATIC_NUM_RE = re.compile(r"^\s*-?\d+(?:\.\d+)?\s*$")
PLACEHOLDER_RE = re.compile(r"\{\{\s*(\w+)\s*\}\}")
STR_SINGLE_RE = re.compile(r"'(?:\\.|[^'\\])*'", re.DOTALL)
STR_DOUBLE_RE = re.compile(r'"(?:\\.|[^"\\])*"', re.DOTALL)
BALANCED_SCAN_RE = re.compile(r"""['"`/{}()\[\]<]""")
# `/>` must appear before `/` in the alternation so self-closing tags match first.
TAG_OPEN_SCAN_RE = re.compile(r"""/>|['"`/{}<>;]""")
JS_SCAN_RE = re.compile(r"""['"`/<]""")
JSX_CHILD_SCAN_RE = re.compile(r"""[{<]""")
ATTR_NAME_RE = re.compile(r"[A-Za-z_:$][A-Za-z0-9_.:$-]*")
IDENT_RE = re.compile(r"[A-Za-z_$][A-Za-z0-9_$]*")
COMMENT_STRIP_RE = re.compile(r"//[^\n]*|/\*.*?\*/", re.DOTALL)
LOCALE_STEM_RE = re.compile(r"^[a-z]{2,3}(?:-[A-Za-z0-9]{2,8})*$")

ICON_DEFAULT_IMPORT_RE = re.compile(
    r"""import\s+([A-Za-z_$][A-Za-z0-9_$]*)\s+from\s+['"][^'"]*(?:@icon/|\.svg|/icon/)[^'"]*['"]"""
)
ICON_NAMED_IMPORT_RE = re.compile(
    r"""import\s*\{([^}]*)\}\s*from\s+['"][^'"]*(?:@icon/|icon|lucide|phosphor|heroicons)[^'"]*['"]""",
    re.IGNORECASE,
)

LOCALE_IMPORT_RE = re.compile(
    r"""import\s+(\w+)\s+from\s+['"]\./en/([^'"]+)['"]"""
)
EXPORT_DEFAULT_BRACE_RE = re.compile(
    r"""(?://[^\n]*|/\*.*?\*/)|(?<![A-Za-z0-9_$])export\s+default\s*(\{)""",
    re.DOTALL,
)
LOCALE_KV_RE = re.compile(
    r"""(?://[^\n]*|/\*.*?\*/)"""
    r"""|(?:(?:(?<![A-Za-z0-9_$])([A-Za-z_$][A-Za-z0-9_$]*)|'((?:\\.|[^'\\])*)'|"((?:\\.|[^"\\])*)")\s*:\s*"""
    r"""(?:'((?:\\.|[^'\\])*)'|"((?:\\.|[^"\\])*)"|`((?:\\.|[^`$\\])*)`|\{))""",
    re.DOTALL,
)
LOCALE_NS_RE = re.compile(
    r"""(?://[^\n]*|/\*.*?\*/)"""
    r"""|(?:(?:(?<![A-Za-z0-9_$])([A-Za-z_$][A-Za-z0-9_$]*)|'((?:\\.|[^'\\])*)'|"((?:\\.|[^"\\])*)")\s*:\s*\{)""",
    re.DOTALL,
)

# Parenthesized keyboard shortcut suffixes added by a tooltip, e.g. "(⌘S)",
# "(Ctrl+K)", "(Shift+Enter)", "(⇧F5)", "(F7)", "(Esc)", "(G)", "（Esc）".
# Evaluated on NFKC-normalized text so fullwidth parentheses like "（Esc）" match.
# Modifier combos are case-insensitive for modifier names (Ctrl/Cmd/Shift/...),
# while standalone named keys and single-letter shortcuts are case-sensitive so
# lowercase prose like "Delete (delete)", "Open (tab)", or "Delete item(s)"
# is never mistaken for a keyboard shortcut.
MODIFIER_SHORTCUT_RE = re.compile(
    r"""\(\s*(?:[⌘⌃⌥⇧]+|(?:(?:Cmd|Command|Ctrl|Control|Strg|Alt|Opt|Option|Shift|Mod|Meta|Super)\s*[+-]\s*)+)[A-Za-z0-9\[\]\\;,./`\-=↑↓←→]+\s*\)\s*$""",
    re.IGNORECASE,
)
NAMED_KEY_SHORTCUT_RE = re.compile(
    r"""(?:"""
    r"""\(\s*F(?:[1-9]|1[0-2])\s*\)"""
    r"""|\(\s*(?:Esc|ESC|Escape|Échap|Enter|ENTER|Return|Tab|TAB|Space|SPACE|Backspace|Delete|Del|DEL|↑|↓|←|→)\s*\)"""
    r"""|\s\(\s*[A-Z]\s*\)"""
    r""")\s*$"""
)
FULLWIDTH_SINGLE_KEY_SHORTCUT_RE = re.compile(r"（\s*[A-Z]\s*）\s*$")

IGNORED_CHILD_TAGS = frozenset(
    {
        "svg",
        "path",
        "circle",
        "rect",
        "line",
        "polygon",
        "polyline",
        "g",
        "defs",
        "title",
        "Hotkey",
        "Kbd",
        "kbd",
        "Spinner",
        "Tooltip.Content",
        "Tooltip.Portal",
        "KTooltip.Content",
        "KTooltip.Portal",
        "KobalteTooltip.Content",
        "KobalteTooltip.Portal",
    }
)

DECORATIVE_SELF_CLOSING_KEYWORDS = (
    "icon",
    "avatar",
    "logo",
    "spinner",
    "dot",
    "chevron",
    "arrow",
    "caret",
    "check",
    "indicator",
    "graphic",
    "glyph",
)


@dataclass(frozen=True)
class Finding:
    path: str
    line: int
    kind: str
    visible: str
    tooltip: str
    ratio: float
    locale_matches: tuple[tuple[str, float], ...] = ()
    reason: str = ""


def decode_js_string(raw: str) -> str:
    """Decode JS/TS string escape sequences."""
    if "\\" not in raw:
        return raw
    out: list[str] = []
    i = 0
    n = len(raw)
    while i < n:
        ch = raw[i]
        if ch == "\\" and i + 1 < n:
            nxt = raw[i + 1]
            if nxt in JS_STRING_ESCAPE:
                out.append(JS_STRING_ESCAPE[nxt])
                i += 2
            elif nxt == "u" and i + 5 < n and raw[i + 2] != "{":
                try:
                    out.append(chr(int(raw[i + 2 : i + 6], 16)))
                    i += 6
                    continue
                except ValueError:
                    out.append(nxt)
                    i += 2
            elif nxt == "u" and i + 2 < n and raw[i + 2] == "{":
                end = raw.find("}", i + 3)
                if end != -1:
                    try:
                        out.append(chr(int(raw[i + 3 : end], 16)))
                        i = end + 1
                        continue
                    except ValueError:
                        pass
                out.append(nxt)
                i += 2
            elif nxt == "\n":
                i += 2
            else:
                out.append(nxt)
                i += 2
        else:
            out.append(ch)
            i += 1
    return "".join(out)


def skip_js_string(src: str, pos: int) -> int:
    """Return index just past the JS string literal starting at `pos`."""
    quote = src[pos]
    if quote == "'":
        m = STR_SINGLE_RE.match(src, pos)
        return m.end() if m else len(src)
    if quote == '"':
        m = STR_DOUBLE_RE.match(src, pos)
        return m.end() if m else len(src)
    # Template literal with possible `${...}` expressions
    i = pos + 1
    n = len(src)
    while i < n:
        ch = src[i]
        if ch == "\\":
            i += 2
            continue
        if ch == "$" and i + 1 < n and src[i + 1] == "{":
            i = skip_balanced(src, i + 1, "{", "}")
            continue
        if ch == "`":
            return i + 1
        i += 1
    return n


def skip_js_regex(src: str, pos: int) -> int | None:
    """If `src[pos] == '/'` begins a single-line regex literal, return end index."""
    i = pos + 1
    n = len(src)
    in_class = False
    while i < n:
        ch = src[i]
        if ch == "\n" or ch == "\r":
            return None
        if ch == "\\":
            i += 2
            continue
        if ch == "[":
            in_class = True
        elif ch == "]":
            in_class = False
        elif ch == "/" and not in_class:
            i += 1
            while i < n and src[i].isalpha():
                i += 1
            return i
        i += 1
    return None


def skip_comment(src: str, pos: int) -> int:
    if src.startswith("//", pos):
        nl = src.find("\n", pos + 2)
        return len(src) if nl == -1 else nl + 1
    if src.startswith("/*", pos):
        end = src.find("*/", pos + 2)
        return len(src) if end == -1 else end + 2
    return pos + 1


def _can_precede_expr(src: str, pos: int) -> bool:
    """Return True if the token immediately before `pos` can precede a JSX/regex expression."""
    i = pos - 1
    while i >= 0 and src[i].isspace():
        i -= 1
    if i < 0:
        return True
    ch = src[i]
    if ch in (")", "]", '"', "'", "`"):
        return False
    if ch.isalnum() or ch in ("_", "$"):
        end = i + 1
        while i >= 0 and (src[i].isalnum() or src[i] in ("_", "$")):
            i -= 1
        word = src[i + 1 : end]
        return word in EXPR_PREFIX_KEYWORDS
    return True


def find_matching_fragment_close(
    src: str, start: int, end: int | None = None
) -> int | None:
    """Find matching `</>` starting right after `<>`, respecting nested fragments and `{...}`."""
    depth = 1
    i = start
    limit = len(src) if end is None else end
    while i < limit:
        m = JSX_CHILD_SCAN_RE.search(src, i, limit)
        if not m:
            return None
        j = m.start()
        if src[j] == "{":
            i = skip_balanced(src, j, "{", "}")
            continue
        if src.startswith("</>", j):
            depth -= 1
            if depth == 0:
                return j
            i = j + 3
            continue
        if src.startswith("<>", j):
            depth += 1
            i = j + 2
            continue
        if src.startswith("</", j):
            gt = src.find(">", j + 2, limit)
            i = limit if gt == -1 else gt + 1
            continue
        tm = TAG_OPEN_RE.match(src, j)
        if tm:
            res = find_tag_open_end(src, tm.end())
            if res is not None and res[0] <= limit:
                i = res[0]
                continue
        i = j + 1
    return None


def skip_balanced(src: str, pos: int, open_ch: str, close_ch: str) -> int:
    """Given `src[pos] == open_ch`, return index just past matching `close_ch`."""
    depth = 1
    i = pos + 1
    n = len(src)
    while i < n:
        m = BALANCED_SCAN_RE.search(src, i)
        if not m:
            return n
        j = m.start()
        ch = src[j]
        if ch in ('"', "'", "`"):
            i = skip_js_string(src, j)
        elif ch == "/":
            if j + 1 < n and src[j + 1] in ("/", "*"):
                i = skip_comment(src, j)
            elif _can_precede_expr(src, j):
                end = skip_js_regex(src, j)
                i = end if end is not None else j + 1
            else:
                i = j + 1
        elif ch == "<":
            if _can_precede_expr(src, j):
                if src.startswith("<>", j):
                    close_frag = find_matching_fragment_close(src, j + 2)
                    if close_frag is not None:
                        i = close_frag + 3
                        continue
                tm = TAG_OPEN_RE.match(src, j)
                if tm:
                    res = find_tag_open_end(src, tm.end())
                    if res is not None:
                        open_end, sc = res
                        if sc:
                            i = open_end
                            continue
                        close = find_matching_close(src, tm.group(1), open_end)
                        if close is not None:
                            i = close[1]
                            continue
            i = j + 1
        elif ch == open_ch:
            depth += 1
            i = j + 1
        elif ch == close_ch:
            depth -= 1
            i = j + 1
            if depth == 0:
                return i
        else:
            i = j + 1
    return n


def _is_only_comments_and_ws(expr: str) -> bool:
    i = 0
    n = len(expr)
    while i < n:
        if expr[i].isspace():
            i += 1
        elif expr.startswith("//", i) or expr.startswith("/*", i):
            i = skip_comment(expr, i)
        else:
            return False
    return True


def _flatten_json_locale(data: object, prefix: str, out: dict[str, str]) -> None:
    if isinstance(data, dict):
        for k, v in data.items():
            key = f"{prefix}.{k}" if prefix else str(k)
            if isinstance(v, str):
                out[key] = v
            elif isinstance(v, dict):
                _flatten_json_locale(v, key, out)


def _parse_namespace_entries(
    src: str, start: int, end: int, ns: str, out: dict[str, str]
) -> None:
    """Parse `{ key: 'value', plural: { ... } }` entries for namespace `ns`."""
    pos = start
    while pos < end:
        m = LOCALE_KV_RE.search(src, pos, end)
        if not m:
            break
        key = (
            m.group(1)
            if m.group(1) is not None
            else (
                decode_js_string(m.group(2))
                if m.group(2) is not None
                else (
                    decode_js_string(m.group(3))
                    if m.group(3) is not None
                    else None
                )
            )
        )
        if key is None:
            pos = m.end()
            continue
        if m.group(0).endswith("{"):
            # Plural message object: skip balanced block.
            pos = skip_balanced(src, m.end() - 1, "{", "}")
            continue
        raw = (
            m.group(4)
            if m.group(4) is not None
            else (m.group(5) if m.group(5) is not None else m.group(6))
        )
        if raw is not None:
            out[f"{ns}.{key}"] = decode_js_string(raw)
        pos = m.end()


def _find_export_default_brace(src: str) -> int:
    """Return index of `{` in `export default {`, skipping comments."""
    for m in EXPORT_DEFAULT_BRACE_RE.finditer(src):
        if m.group(1) is not None:
            return m.start(1)
    return -1


def _parse_nested_ts_locale(src: str) -> dict[str, str]:
    """Parse a translated locale `.ts` file (`export default { ns: { key: 'val' } }`)."""
    out: dict[str, str] = {}
    brace = _find_export_default_brace(src)
    if brace == -1:
        return out
    end_root = skip_balanced(src, brace, "{", "}") - 1
    pos = brace + 1
    while pos < end_root:
        m = LOCALE_NS_RE.search(src, pos, end_root)
        if not m:
            break
        ns = (
            m.group(1)
            if m.group(1) is not None
            else (
                decode_js_string(m.group(2))
                if m.group(2) is not None
                else (
                    decode_js_string(m.group(3))
                    if m.group(3) is not None
                    else None
                )
            )
        )
        if ns is None:
            pos = m.end()
            continue
        ns_brace = m.end() - 1
        ns_end = skip_balanced(src, ns_brace, "{", "}")
        _parse_namespace_entries(src, ns_brace + 1, min(ns_end - 1, end_root), ns, out)
        pos = ns_end
    return out


def _load_en_ts_catalog(locales_dir: Path) -> dict[str, str]:
    """Load English source catalog from `locales/en.ts` + `locales/en/*.ts`."""
    catalog: dict[str, str] = {}
    en_index = locales_dir / "en.ts"
    if not en_index.is_file():
        return catalog

    index_text = en_index.read_text(encoding="utf-8", errors="ignore")
    imports: dict[str, str] = {
        m.group(1): m.group(2) for m in LOCALE_IMPORT_RE.finditer(index_text)
    }
    index_brace = _find_export_default_brace(index_text)
    if index_brace == -1:
        return catalog
    index_end = skip_balanced(index_text, index_brace, "{", "}") - 1

    export_body = COMMENT_STRIP_RE.sub("", index_text[index_brace + 1 : index_end])
    ns_map: dict[str, str] = {}
    for entry in export_body.split(","):
        entry = entry.strip()
        if not entry:
            continue
        if ":" in entry:
            key_name, var_name = (part.strip() for part in entry.split(":", 1))
        else:
            key_name = var_name = entry
        if var_name in imports:
            ns_map[key_name] = imports[var_name]

    en_dir = locales_dir / "en"
    for ns, mod in ns_map.items():
        path = en_dir / f"{mod}.ts"
        if not path.is_file():
            continue
        src = path.read_text(encoding="utf-8", errors="ignore")
        brace = _find_export_default_brace(src)
        if brace == -1:
            continue
        end_brace = skip_balanced(src, brace, "{", "}") - 1
        _parse_namespace_entries(src, brace + 1, end_brace, ns, catalog)

    return catalog


def load_locales(root: Path) -> dict[str, dict[str, str]]:
    """Load all i18n locale catalogs (English + all translated `.ts`/`.json` locales)."""
    locales_dir = root / "apps/web/src/lib/i18n/locales"
    if not locales_dir.is_dir():
        return {}

    locales: dict[str, dict[str, str]] = {}

    # 1. Load any `<lang>.json` locale files (skipping metadata like translated-from.json).
    for json_path in sorted(locales_dir.glob("*.json")):
        lang = json_path.stem
        if not LOCALE_STEM_RE.match(lang):
            continue
        try:
            data = json.loads(json_path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        cat: dict[str, str] = {}
        _flatten_json_locale(data, "", cat)
        if cat:
            locales[lang] = cat

    # 2. Load English `.ts` catalog (`en.ts` + `en/*.ts`).
    en_ts = _load_en_ts_catalog(locales_dir)
    if en_ts:
        locales.setdefault("en", {}).update(en_ts)

    # 3. Load all other `<lang>.ts` translated catalogs (`fr.ts`, `de.ts`, `ja.ts`, ...).
    for ts_path in sorted(locales_dir.glob("*.ts")):
        lang = ts_path.stem
        if lang == "en" or not LOCALE_STEM_RE.match(lang):
            continue
        try:
            src = ts_path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        cat = _parse_nested_ts_locale(src)
        if cat:
            locales.setdefault(lang, {}).update(cat)

    return locales


def load_en_locale(root: Path) -> dict[str, str]:
    """Load English translation strings from Macro's i18n catalog."""
    return load_locales(root).get("en", {})


def extract_icon_imports(src: str) -> set[str]:
    icons: set[str] = set()
    for m in ICON_DEFAULT_IMPORT_RE.finditer(src):
        icons.add(m.group(1))
    for m in ICON_NAMED_IMPORT_RE.finditer(src):
        for part in m.group(1).split(","):
            part = part.strip()
            if not part or part.startswith("type "):
                continue
            if " as " in part:
                icons.add(part.split(" as ", 1)[1].strip())
            else:
                icons.add(part)
    return icons


def _skip_obj_value(s: str, i: int, limit: int) -> int:
    while i < limit and s[i] != ",":
        if s[i] in ('"', "'", "`"):
            i = skip_js_string(s, i)
        elif s[i] == "/" and i + 1 < limit and s[i + 1] in ("/", "*"):
            i = skip_comment(s, i)
        elif s[i] == "{":
            i = skip_balanced(s, i, "{", "}")
        elif s[i] == "(":
            i = skip_balanced(s, i, "(", ")")
        elif s[i] == "[":
            i = skip_balanced(s, i, "[", "]")
        else:
            i += 1
    return i


def parse_js_object_fields(expr: str) -> dict[str, str] | None:
    """If `expr` is an object literal `{ k: v, ... }`, extract top-level fields."""
    s = expr.strip()
    if not (
        s.startswith("{")
        and s.endswith("}")
        and skip_balanced(s, 0, "{", "}") == len(s)
    ):
        return None
    fields: dict[str, str] = {}
    i = 1
    limit = len(s) - 1
    while i < limit:
        while i < limit and (s[i].isspace() or s[i] == ","):
            i += 1
        if i < limit and s[i] == "/" and s[i + 1 : i + 2] in ("/", "*"):
            i = skip_comment(s, i)
            continue
        if i >= limit:
            break
        if s.startswith("...", i):
            i = _skip_obj_value(s, i + 3, limit)
            continue
        key: str | None = None
        if s[i] in ('"', "'"):
            k_end = skip_js_string(s, i)
            key = decode_js_string(s[i + 1 : k_end - 1])
            i = k_end
        elif s[i] == "[":
            # Computed key: skip key and its value without breaking subsequent fields.
            i = skip_balanced(s, i, "[", "]")
        else:
            m = IDENT_RE.match(s, i)
            if not m:
                i = _skip_obj_value(s, i + 1, limit)
                continue
            key = m.group(0)
            i = m.end()
        while i < limit and s[i].isspace():
            i += 1
        if i < limit and s[i] == ":":
            i += 1
            v_start = i
            i = _skip_obj_value(s, i, limit)
            if key is not None:
                fields[key] = s[v_start:i].strip()
        elif key is not None:
            fields[key] = key
    return fields


def resolve_static_expr(expr: str, catalog: Mapping[str, str]) -> str | None:
    """Resolve a string/template literal or `t('ns.key')` call to static text."""
    s = expr.strip()
    if not s:
        return None
    while (
        s.startswith("(")
        and s.endswith(")")
        and skip_balanced(s, 0, "(", ")") == len(s)
    ):
        s = s[1:-1].strip()
    m = STATIC_STR_RE.match(s)
    if m:
        raw = (
            m.group(1)
            if m.group(1) is not None
            else (m.group(2) if m.group(2) is not None else m.group(3))
        )
        return decode_js_string(raw)

    m = T_CALL_RE.match(s)
    if m:
        params_raw = m.group(3)
        fields: dict[str, str] | None = None
        if params_raw is not None:
            # Verify the optional second argument is a single balanced object literal
            # so expressions like `t('a', { x: 1 }) || other({ y: 2 })` are rejected.
            fields = parse_js_object_fields(params_raw)
            if fields is None:
                return None
        template = catalog.get(m.group(2))
        if template is None:
            return None
        placeholders = PLACEHOLDER_RE.findall(template)
        if not placeholders:
            return template
        if not fields:
            return None
        resolved_params: dict[str, str] = {}
        for name in placeholders:
            if name not in fields:
                return None
            val_expr = fields[name]
            val = resolve_static_expr(val_expr, catalog)
            if val is None and STATIC_NUM_RE.match(val_expr):
                val = val_expr.strip()
            if val is None:
                return None
            resolved_params[name] = val
        return PLACEHOLDER_RE.sub(lambda pm: resolved_params[pm.group(1)], template)

    return None


def find_tag_open_end(src: str, pos: int) -> tuple[int, bool] | None:
    """Find closing `>` or `/>` of a JSX opening tag starting after `<TagName`."""
    i = pos
    n = len(src)
    while i < n:
        m = TAG_OPEN_SCAN_RE.search(src, i)
        if not m:
            return None
        j = m.start()
        tok = m.group(0)
        if tok == "/>":
            return j + 2, True
        if tok == ">":
            return j + 1, False
        if tok in ("<", ";"):
            return None
        if tok in ('"', "'", "`"):
            i = skip_js_string(src, j)
        elif tok == "{":
            i = skip_balanced(src, j, "{", "}")
        elif tok == "/":
            if j + 1 < n and src[j + 1] in ("/", "*"):
                i = skip_comment(src, j)
            else:
                i = j + 1
        else:
            i = j + 1
    return None


def find_matching_close(src: str, tag: str, start: int) -> tuple[int, int] | None:
    """Find matching `</tag>` starting right after `<tag ...>`."""
    depth = 1
    i = start
    n = len(src)
    close_re = re.compile(rf"</{re.escape(tag)}\s*>")
    while i < n:
        m = JSX_CHILD_SCAN_RE.search(src, i)
        if not m:
            return None
        j = m.start()
        ch = src[j]
        if ch == "{":
            i = skip_balanced(src, j, "{", "}")
            continue
        # ch == '<'
        cm = close_re.match(src, j)
        if cm:
            depth -= 1
            if depth == 0:
                return j, cm.end()
            i = cm.end()
            continue
        if src.startswith("</", j):
            gt = src.find(">", j + 2)
            i = n if gt == -1 else gt + 1
            continue
        if src.startswith("<>", j):
            i = j + 2
            continue
        tm = TAG_OPEN_RE.match(src, j)
        if tm:
            res = find_tag_open_end(src, tm.end())
            if res is not None:
                end_idx, sc = res
                if tm.group(1) == tag and not sc:
                    depth += 1
                i = end_idx
                continue
        i = j + 1
    return None


def parse_attrs(tag_inner: str) -> dict[str, tuple[str, str]]:
    """Parse JSX opening-tag attributes into `{name: (kind, value)}`."""
    attrs: dict[str, tuple[str, str]] = {}
    i = 0
    n = len(tag_inner)
    while i < n:
        while i < n and tag_inner[i].isspace():
            i += 1
        if i >= n:
            break
        if tag_inner[i] == "/" and i + 1 < n and tag_inner[i + 1] in ("/", "*"):
            i = skip_comment(tag_inner, i)
            continue
        if tag_inner[i] == "{":
            i = skip_balanced(tag_inner, i, "{", "}")
            continue
        m = ATTR_NAME_RE.match(tag_inner, i)
        if not m:
            i += 1
            continue
        name = m.group(0)
        i = m.end()
        while i < n and tag_inner[i].isspace():
            i += 1
        if i < n and tag_inner[i] == "=":
            i += 1
            while i < n and tag_inner[i].isspace():
                i += 1
            if i >= n:
                break
            if tag_inner[i] in ('"', "'"):
                end = skip_js_string(tag_inner, i)
                val = html.unescape(tag_inner[i + 1 : end - 1])
                attrs[name] = ("str", val)
                i = end
            elif tag_inner[i] == "{":
                end = skip_balanced(tag_inner, i, "{", "}")
                attrs[name] = ("expr", tag_inner[i + 1 : end - 1].strip())
                i = end
            else:
                j = i
                while j < n and not tag_inner[j].isspace():
                    j += 1
                attrs[name] = ("str", tag_inner[i:j])
                i = j
        else:
            attrs[name] = ("bool", "true")
    return attrs


def _class_hides(classes: str) -> bool:
    """An unprefixed `sr-only`, or an unprefixed `hidden` that no breakpoint
    shows again where tooltips open: `hidden touch:block` hides, `hidden sm:inline` doesn't."""
    tokens = [token.strip("!") for token in CLASS_TOKEN_RE.findall(classes)]
    if "sr-only" in tokens:
        return True
    if "hidden" not in tokens:
        return False
    for token in tokens:
        variants, _, utility = token.rpartition(":")
        touch_only = TOUCH_VARIANTS.intersection(variants.split(":"))
        if variants and not touch_only and DISPLAY_UTILITY_RE.match(utility):
            return False
    return True


def is_hidden_text(attrs: dict[str, tuple[str, str]]) -> bool:
    """Text a reader never sees on the layout where tooltips open: `sr-only`,
    the `hidden` attribute, or a `hidden` class only touch layouts undo."""
    for key in ("class", "className"):
        if key in attrs:
            _, val = attrs[key]
            if _class_hides(val):
                return True
    if "hidden" in attrs:
        kind, val = attrs["hidden"]
        if kind == "bool" or val.strip() == "true":
            return True
    return False


def is_ignored_child_tag(tag: str, icon_names: set[str]) -> bool:
    if tag in IGNORED_CHILD_TAGS or tag in icon_names:
        return True
    if tag.endswith("Icon") or tag == "Icon":
        return True
    return False


def is_decorative_self_closing(tag: str, icon_names: set[str]) -> bool:
    if is_ignored_child_tag(tag, icon_names) or HTML_LOWER_TAG_RE.match(tag):
        return True
    low = tag.lower()
    return any(word in low for word in DECORATIVE_SELF_CLOSING_KEYWORDS)


def extract_visible_text(
    jsx_body: str, catalog: Mapping[str, str], icon_names: set[str]
) -> tuple[str, bool]:
    """Return `(visible_text, has_dynamic)` for JSX children."""
    parts: list[str] = []
    has_dynamic = False
    i = 0
    n = len(jsx_body)
    while i < n:
        ch = jsx_body[i]
        if ch == "{":
            end = skip_balanced(jsx_body, i, "{", "}")
            inner = jsx_body[i + 1 : end - 1].strip()
            i = end
            if _is_only_comments_and_ws(inner):
                continue
            resolved = resolve_static_expr(inner, catalog)
            if resolved is not None:
                parts.append(resolved)
                continue
            if inner in ("null", "undefined", "false", "true"):
                continue
            has_dynamic = True
            continue
        if ch == "<":
            if jsx_body.startswith("<>", i):
                i += 2
                continue
            if jsx_body.startswith("</>", i):
                i += 3
                continue
            if jsx_body.startswith("</", i):
                gt = jsx_body.find(">", i)
                i = n if gt == -1 else gt + 1
                continue
            m = TAG_OPEN_RE.match(jsx_body, i)
            if m:
                tag = m.group(1)
                res = find_tag_open_end(jsx_body, m.end())
                if res is not None:
                    open_end, sc = res
                    attr_str = jsx_body[m.end() : open_end - (2 if sc else 1)]
                    attrs = parse_attrs(attr_str)
                    if sc:
                        text_prop = TEXT_PROP_COMPONENTS.get(tag)
                        if text_prop and text_prop in attrs:
                            kind, val = attrs[text_prop]
                            resolved = (
                                val if kind == "str" else resolve_static_expr(val, catalog)
                            )
                            if resolved is None:
                                has_dynamic = True
                            else:
                                parts.append(resolved)
                        elif not is_decorative_self_closing(tag, icon_names):
                            has_dynamic = True
                        i = open_end
                        continue
                    close = find_matching_close(jsx_body, tag, open_end)
                    if close is None:
                        i = open_end
                        continue
                    c_start, c_end = close
                    child_body = jsx_body[open_end:c_start]
                    i = c_end
                    if is_hidden_text(attrs) or is_ignored_child_tag(tag, icon_names):
                        continue
                    if tag in ("Show", "Match", "Switch", "For", "Index"):
                        has_dynamic = True
                        continue
                    sub_text, sub_dyn = extract_visible_text(
                        child_body, catalog, icon_names
                    )
                    if sub_text:
                        parts.append(sub_text)
                    if sub_dyn:
                        has_dynamic = True
                    continue
            parts.append("<")
            i += 1
            continue
        j = i + 1
        while j < n and jsx_body[j] not in ("<", "{"):
            j += 1
        raw_txt = html.unescape(jsx_body[i:j])
        if raw_txt.strip():
            parts.append(raw_txt)
        i = j
    return " ".join(p.strip() for p in parts if p.strip()), has_dynamic


def _strip_outer_parens(expr: str) -> str:
    s = expr.strip()
    while (
        s.startswith("(")
        and s.endswith(")")
        and skip_balanced(s, 0, "(", ")") == len(s)
    ):
        s = s[1:-1].strip()
    return s


def _expr_key(expr: str) -> str:
    return re.sub(r"\s+", "", _strip_outer_parens(expr))


def _expr_token(expr: str) -> str:
    """An unresolvable expression as an opaque token that matches only itself."""
    return "\u27e6" + _expr_key(expr) + "\u27e7"


def _template_text(s: str, catalog: Mapping[str, str]) -> str | None:
    """Text of a template literal, its `${...}` parts resolved or tokenized."""
    if not (s.startswith("`") and skip_js_string(s, 0) == len(s)):
        return None
    parts: list[str] = []
    raw: list[str] = []
    i = 1
    end = len(s) - 1
    while i < end:
        ch = s[i]
        if ch == "\\" and i + 1 < end:
            raw.append(s[i : i + 2])
            i += 2
            continue
        if s.startswith("${", i):
            close = skip_balanced(s, i + 1, "{", "}")
            parts.append(decode_js_string("".join(raw)))
            raw = []
            parts.append(expression_text(s[i + 2 : close - 1], catalog))
            i = close
            continue
        raw.append(ch)
        i += 1
    parts.append(decode_js_string("".join(raw)))
    return "".join(parts)


def expression_text(expr: str, catalog: Mapping[str, str]) -> str:
    """Text an expression shows, with each unresolvable part as an opaque token."""
    s = _strip_outer_parens(expr)
    static = resolve_static_expr(s, catalog)
    if static is not None:
        return static
    template = _template_text(s, catalog)
    if template is not None:
        return template
    m = T_CALL_RE.match(s)
    if m:
        message = catalog.get(m.group(2))
        fields = parse_js_object_fields(m.group(3)) if m.group(3) else {}
        if message is not None and fields is not None:
            return PLACEHOLDER_RE.sub(
                lambda pm: (
                    expression_text(fields[pm.group(1)], catalog)
                    if pm.group(1) in fields
                    else pm.group(0)
                ),
                message,
            )
    return _expr_token(s)


def extract_text_with_tokens(
    jsx_body: str, catalog: Mapping[str, str], icon_names: set[str]
) -> tuple[str, set[str]]:
    """Return `(text, rendered)` for JSX children, conditional ones included.

    `text` shows each unresolvable expression or component as a token, and
    `rendered` holds the whitespace-free source of every unresolved expression
    child, so a tooltip reusing one is caught whatever surrounds it.
    """
    parts: list[str] = []
    rendered: set[str] = set()
    i = 0
    n = len(jsx_body)
    while i < n:
        ch = jsx_body[i]
        if ch == "{":
            end = skip_balanced(jsx_body, i, "{", "}")
            inner = jsx_body[i + 1 : end - 1].strip()
            i = end
            if _is_only_comments_and_ws(inner) or inner in (
                "null",
                "undefined",
                "false",
                "true",
            ):
                continue
            text = expression_text(inner, catalog)
            if TOKEN_RE.search(text):
                rendered.add(_expr_key(inner))
            parts.append(text)
            continue
        if ch == "<":
            if jsx_body.startswith("<>", i):
                i += 2
                continue
            if jsx_body.startswith("</", i):
                gt = jsx_body.find(">", i)
                i = n if gt == -1 else gt + 1
                continue
            m = TAG_OPEN_RE.match(jsx_body, i)
            if m:
                tag = m.group(1)
                res = find_tag_open_end(jsx_body, m.end())
                if res is not None:
                    open_end, sc = res
                    attrs = parse_attrs(jsx_body[m.end() : open_end - (2 if sc else 1)])
                    if sc:
                        text_prop = TEXT_PROP_COMPONENTS.get(tag)
                        if text_prop and text_prop in attrs:
                            kind, val = attrs[text_prop]
                            text = val if kind == "str" else expression_text(val, catalog)
                            if kind == "expr" and TOKEN_RE.search(text):
                                rendered.add(_expr_key(val))
                            parts.append(text)
                        elif not is_decorative_self_closing(tag, icon_names):
                            parts.append(_expr_token(f"<{tag}/>"))
                        i = open_end
                        continue
                    close = find_matching_close(jsx_body, tag, open_end)
                    if close is None:
                        i = open_end
                        continue
                    c_start, c_end = close
                    i = c_end
                    if is_hidden_text(attrs) or is_ignored_child_tag(tag, icon_names):
                        continue
                    sub_text, sub_rendered = extract_text_with_tokens(
                        jsx_body[open_end:c_start], catalog, icon_names
                    )
                    if sub_text:
                        parts.append(sub_text)
                    rendered |= sub_rendered
                    continue
            parts.append("<")
            i += 1
            continue
        j = i + 1
        while j < n and jsx_body[j] not in ("<", "{"):
            j += 1
        raw_txt = html.unescape(jsx_body[i:j])
        if raw_txt.strip():
            parts.append(raw_txt)
        i = j
    return " ".join(p.strip() for p in parts if p.strip()), rendered


def _single_expression(jsx_body: str) -> str | None:
    """The expression of a body that is exactly one `{expr}` child."""
    s = jsx_body.strip()
    if s.startswith("{") and skip_balanced(s, 0, "{", "}") == len(s):
        inner = s[1:-1].strip()
        if not _is_only_comments_and_ws(inner):
            return inner
    return None


def _find_tooltip_root_parts(body: str) -> tuple[str | None, str | None, str]:
    """Walk JSX children of `<Tooltip.Root>` (skipping comments/nested roots) to find Trigger and Content bodies and the Trigger's attributes."""
    trigger_body: str | None = None
    content_body: str | None = None
    trigger_attrs = ""

    def walk(fragment: str) -> None:
        nonlocal trigger_body, content_body, trigger_attrs
        i = 0
        n = len(fragment)
        while i < n and (trigger_body is None or content_body is None):
            m = JSX_CHILD_SCAN_RE.search(fragment, i)
            if not m:
                return
            j = m.start()
            if fragment[j] == "{":
                i = skip_balanced(fragment, j, "{", "}")
                continue
            if fragment.startswith("</", j):
                gt = fragment.find(">", j + 2)
                i = n if gt == -1 else gt + 1
                continue
            if fragment.startswith("<>", j):
                i = j + 2
                continue
            tm = TAG_OPEN_RE.match(fragment, j)
            if not tm:
                i = j + 1
                continue
            tag = tm.group(1)
            res = find_tag_open_end(fragment, tm.end())
            if res is None:
                i = tm.end()
                continue
            open_end, sc = res
            if sc:
                i = open_end
                continue
            close = find_matching_close(fragment, tag, open_end)
            if close is None:
                i = open_end
                continue
            c_start, c_end = close
            inner = fragment[open_end:c_start]
            i = c_end
            if tag in TOOLTIP_ROOT_TAGS:
                continue
            if tag in TOOLTIP_TRIGGER_TAGS and trigger_body is None:
                trigger_body = inner
                trigger_attrs = fragment[tm.end() : open_end - 1]
            elif tag in TOOLTIP_CONTENT_TAGS and content_body is None:
                content_body = inner
            elif tag in TOOLTIP_PORTAL_TAGS:
                walk(inner)
            else:
                walk(inner)

    walk(body)
    return trigger_body, content_body, trigger_attrs


def _is_trivial_edge_char(ch: str) -> bool:
    if ch.isspace():
        return True
    cat = unicodedata.category(ch)
    return cat[0] in ("P", "Z")


def normalize_text(text: str) -> str:
    """NFKC-normalize, collapse Unicode whitespace, casefold, and strip Unicode edge punctuation."""
    text = unicodedata.normalize("NFKC", text)
    text = re.sub(r"\s+", " ", text).strip().casefold()
    start = 0
    end = len(text)
    while start < end and _is_trivial_edge_char(text[start]):
        start += 1
    while end > start and _is_trivial_edge_char(text[end - 1]):
        end -= 1
    return text[start:end]


def text_similarity(visible: str, tooltip: str) -> float:
    return difflib.SequenceMatcher(None, visible, tooltip).ratio()


def _has_inline_shortcut(text: str) -> bool:
    if FULLWIDTH_SINGLE_KEY_SHORTCUT_RE.search(text):
        return True
    norm = unicodedata.normalize("NFKC", text)
    return bool(
        MODIFIER_SHORTCUT_RE.search(norm) or NAMED_KEY_SHORTCUT_RE.search(norm)
    )


def tooltip_adds_inline_shortcut(visible: str, tooltip: str) -> bool:
    """Return True if tooltip appends a keyboard shortcut not shown in visible text."""
    return _has_inline_shortcut(tooltip) and not _has_inline_shortcut(visible)


def _is_present_shortcut_value(val: str) -> bool:
    s = val.strip()
    return s not in ("", "undefined", "null", "false", "''", '""', "``", "[]")


def _attr_is_literal_true(attrs: dict[str, tuple[str, str]], name: str) -> bool:
    if name not in attrs:
        return False
    kind, val = attrs[name]
    return kind == "bool" or val.strip() == "true"


def _has_shortcut_attr(attrs: dict[str, tuple[str, str]]) -> bool:
    for key in ("hotkey", "shortcut"):
        if key in attrs:
            kind, val = attrs[key]
            if kind == "str" and val.strip():
                return True
            if kind == "expr" and _is_present_shortcut_value(val):
                return True
    return False


def _has_hotkey_markup(jsx: str) -> bool:
    return "<Hotkey" in jsx or "<kbd" in jsx or "<Kbd" in jsx


def _options_gated(fields: Mapping[str, str]) -> bool:
    """Tooltip options that never open (`disabled: true`) or open only on overflow."""
    return fields.get("disabled", "").strip() == "true" or "measureTarget" in fields


def resolve_tooltip_expr(
    expr: str, catalog: Mapping[str, str], icon_names: set[str]
) -> tuple[str | None, bool, bool]:
    """Resolve `tooltip={expr}` into `(text, has_shortcut, is_disabled_true)`."""
    s = expr.strip()
    fields = parse_js_object_fields(s)
    if fields is not None:
        has_shortcut = any(
            key in fields and _is_present_shortcut_value(fields[key])
            for key in ("hotkey", "shortcut")
        )
        is_disabled = _options_gated(fields)
        tip_text: str | None = None
        if "content" in fields:
            c_expr = fields["content"]
            tip_text = resolve_static_expr(c_expr, catalog)
            if tip_text is None and c_expr.lstrip().startswith("<"):
                t, dyn = extract_visible_text(c_expr, catalog, icon_names)
                if t and not dyn:
                    tip_text = t
                if _has_hotkey_markup(c_expr):
                    has_shortcut = True
        return tip_text, has_shortcut, is_disabled
    return resolve_static_expr(s, catalog), False, False


def _score_pair(
    visible: str | None, tooltip: str | None, *, has_shortcut: bool = False
) -> float | None:
    if not visible or not tooltip:
        return None
    if has_shortcut or tooltip_adds_inline_shortcut(visible, tooltip):
        return None
    vis_norm = normalize_text(visible)
    tip_norm = normalize_text(tooltip)
    if not vis_norm or not tip_norm:
        return None
    ratio = text_similarity(vis_norm, tip_norm)
    return ratio if ratio > SIMILARITY_THRESHOLD else None


def _dynamic_finding(
    path: str,
    line: int,
    kind: str,
    tooltip: str | None,
    visible: str,
    rendered: set[str],
    tooltip_expr: str | None,
    has_shortcut: bool,
) -> Finding | None:
    """Flag a tooltip that repeats its trigger's text where either holds an expression.

    Fully static pairs are left to the locale-aware comparison.
    """
    if not tooltip or has_shortcut:
        return None
    if not (TOKEN_RE.search(tooltip) or TOKEN_RE.search(visible)):
        return None
    if tooltip_expr is not None and _expr_key(tooltip_expr) in rendered:
        return Finding(
            path=path,
            line=line,
            kind=kind,
            visible=visible,
            tooltip=tooltip,
            ratio=1.0,
            reason=(
                f"tooltip {{{_expr_key(tooltip_expr)}}} repeats text its trigger "
                "already renders; remove it, or pass measureTarget if it reveals "
                "truncated text"
            ),
        )
    if tooltip_adds_inline_shortcut(visible, tooltip):
        return None
    # An expression the trigger never renders is information it doesn't show.
    if set(TOKEN_RE.findall(tooltip)) - set(TOKEN_RE.findall(visible)):
        return None
    # Each distinct expression becomes one private-use character, so two
    # different expressions never look alike however similar their source.
    symbols: dict[str, str] = {}

    def symbol(m: re.Match[str]) -> str:
        return symbols.setdefault(m.group(0), chr(0xE000 + len(symbols)))

    ratio = _score_pair(TOKEN_RE.sub(symbol, visible), TOKEN_RE.sub(symbol, tooltip))
    if ratio is None:
        return None
    return Finding(
        path=path,
        line=line,
        kind=kind,
        visible=visible,
        tooltip=tooltip,
        ratio=ratio,
    )


def _truncating_trigger_finding(
    path: str, line: int, tag: str, trigger_attrs: str, tooltip_text: str
) -> Finding | None:
    """Flag a tooltip whose own trigger truncates its text but never measures it.

    Static tooltip text is left to the similarity score; an expression may be
    the cut-off text built another way (`label={line()}` over its parts)."""
    if not TOKEN_RE.search(tooltip_text):
        return None
    for key in ("class", "className"):
        value = parse_attrs(trigger_attrs).get(key)
        if value is not None and TRUNCATE_CLASS_RE.search(value[1]):
            return Finding(
                path=path,
                line=line,
                kind=f"<{tag}> truncate",
                visible="",
                tooltip="",
                ratio=1.0,
                reason=(
                    f"<{tag}> truncates its trigger's text without measureTarget; "
                    "pass measureTarget if it shows the cut-off text, or put "
                    "truncate on the text element if it says something the "
                    "trigger never shows"
                ),
            )
    return None


class _TrackingCatalog(Mapping[str, str]):
    """Read-only catalog wrapper that records the exact i18n keys queried during resolution."""

    def __init__(self, base: Mapping[str, str]) -> None:
        self._base = base
        self.accessed: set[str] = set()

    def __getitem__(self, key: str) -> str:
        self.accessed.add(key)
        return self._base[key]

    def get(self, key: str, default: str | None = None) -> str | None:  # type: ignore[override]
        self.accessed.add(key)
        return self._base.get(key, default)

    def __iter__(self):
        return iter(self._base)

    def __len__(self) -> int:
        return len(self._base)


def _evaluate_across_locales(
    path: str,
    line: int,
    kind: str,
    locales: Mapping[str, Mapping[str, str]],
    resolver,
) -> Finding | None:
    """Evaluate a JSX site across all relevant locales and emit at most one deduplicated Finding.

    `resolver(catalog)` returns `(visible, tooltip, has_shortcut)` or `None` if unresolvable/skipped.
    Uses a tracking probe on the first pass so only real `t('ns.key')` lookups trigger multi-locale
    evaluation (unrelated `t(...)` in comments, `sr-only`, child attrs, or prose never interfere).
    """
    en_catalog = locales.get("en", {})
    probe = _TrackingCatalog(en_catalog)
    en_resolved = resolver(probe)

    if not probe.accessed:
        # Pure static strings (no `t()` actually resolved in visible or tooltip).
        if en_resolved is None:
            return None
        vis, tip, has_shortcut = en_resolved
        ratio = _score_pair(vis, tip, has_shortcut=has_shortcut)
        if ratio is None:
            return None
        return Finding(
            path=path,
            line=line,
            kind=kind,
            visible=vis,
            tooltip=tip,
            ratio=ratio,
        )

    if not locales:
        return None

    hits: list[tuple[str, str, str, float]] = []
    if "en" in locales and en_resolved is not None and any(
        k in en_catalog for k in probe.accessed
    ):
        vis, tip, has_shortcut = en_resolved
        ratio = _score_pair(vis, tip, has_shortcut=has_shortcut)
        if ratio is not None:
            hits.append(("en", vis, tip, ratio))

    for lang in sorted(locales):
        if lang == "en":
            continue
        lang_cat = locales[lang]
        if not any(k in lang_cat for k in probe.accessed):
            continue
        effective: Mapping[str, str] = (
            ChainMap(lang_cat, en_catalog) if en_catalog else lang_cat
        )
        resolved = resolver(effective)
        if resolved is None:
            continue
        vis, tip, has_shortcut = resolved
        ratio = _score_pair(vis, tip, has_shortcut=has_shortcut)
        if ratio is not None:
            hits.append((lang, vis, tip, ratio))

    if not hits:
        return None

    # Sort by highest similarity descending, preferring 'en' on exact ties, then locale code.
    hits.sort(key=lambda item: (-item[3], item[0] != "en", item[0]))
    _, top_vis, top_tip, top_ratio = hits[0]
    locale_matches = tuple((lang, ratio) for lang, _, _, ratio in hits)
    return Finding(
        path=path,
        line=line,
        kind=kind,
        visible=top_vis,
        tooltip=top_tip,
        ratio=top_ratio,
        locale_matches=locale_matches,
    )


def _tooltip_prop_text(
    kind: str, value: str, catalog: Mapping[str, str], icon_names: set[str]
) -> tuple[str | None, str | None, bool, bool]:
    """Resolve a `tooltip=` prop to `(text, expression, has_shortcut, is_disabled)` with tokens."""
    if kind == "str":
        return value, None, False, False
    fields = parse_js_object_fields(value)
    if fields is None:
        return expression_text(value, catalog), value, False, False
    has_shortcut = any(
        key in fields and _is_present_shortcut_value(fields[key])
        for key in ("hotkey", "shortcut")
    )
    is_disabled = _options_gated(fields)
    content = fields.get("content")
    if content is None:
        return None, None, has_shortcut, is_disabled
    if content.lstrip().startswith("<"):
        text, _ = extract_text_with_tokens(content, catalog, icon_names)
        return text, None, has_shortcut or _has_hotkey_markup(content), is_disabled
    return expression_text(content, catalog), content, has_shortcut, is_disabled


def _check_jsx_element(
    rel: str,
    src: str,
    pos: int,
    tag: str,
    attr_str: str,
    body: str | None,
    locales: Mapping[str, Mapping[str, str]],
    icon_names: set[str],
    findings: list[Finding],
) -> None:
    """Evaluate a single parsed JSX element for redundant tooltip violations."""
    is_wrapper = tag in TOOLTIP_WRAPPER_TAGS
    is_root = tag in TOOLTIP_ROOT_TAGS
    is_lower = bool(HTML_LOWER_TAG_RE.match(tag))
    is_labeled_cmp = tag in LABELED_TOOLTIP_COMPONENTS

    has_tooltip_word = "tooltip" in attr_str
    has_title_word = is_lower and "title" in attr_str
    if not (is_wrapper or is_root or has_tooltip_word or has_title_word):
        return

    attrs = parse_attrs(attr_str)
    if is_hidden_text(attrs):
        return
    has_tooltip_prop = "tooltip" in attrs
    has_title_attr = is_lower and "title" in attrs
    if not (is_wrapper or is_root or has_tooltip_prop or has_title_attr):
        return

    tag_line = src.count("\n", 0, pos) + 1
    en_catalog = locales.get("en", {})

    # Self-closing labeled components like <HeaderActionButton label="..." tooltip="..." />
    if body is None:
        if (
            is_labeled_cmp
            and has_tooltip_prop
            and "label" in attrs
            and tag not in SELF_GATING_TOOLTIP_COMPONENTS
        ):
            if "size" in attrs:
                sk, sv = attrs["size"]
                if sk == "expr" or sv.startswith("icon-"):
                    return
            lk, lv = attrs["label"]
            tk, tv = attrs["tooltip"]
            sibling_shortcut = _has_shortcut_attr(attrs)
            sibling_disabled = _attr_is_literal_true(attrs, "tooltipDisabled")
            if sibling_disabled:
                return

            def resolve_labeled(cat: Mapping[str, str]):
                vis_text = lv if lk == "str" else resolve_static_expr(lv, cat)
                if tk == "str":
                    tip_text, has_shortcut, is_disabled = tv, False, False
                else:
                    tip_text, has_shortcut, is_disabled = resolve_tooltip_expr(
                        tv, cat, icon_names
                    )
                if is_disabled:
                    return None
                return vis_text, tip_text, has_shortcut or sibling_shortcut

            f = _evaluate_across_locales(
                rel, tag_line, f"<{tag} tooltip=...>", locales, resolve_labeled
            )
            if f is None:
                tip_text, tip_expr, has_shortcut, is_disabled = _tooltip_prop_text(
                    tk, tv, en_catalog, icon_names
                )
                vis_text = lv if lk == "str" else expression_text(lv, en_catalog)
                rendered = {_expr_key(lv)} if lk == "expr" else set()
                if not is_disabled:
                    f = _dynamic_finding(
                        rel,
                        tag_line,
                        f"<{tag} tooltip=...>",
                        tip_text,
                        vis_text,
                        rendered,
                        tip_expr,
                        has_shortcut or sibling_shortcut,
                    )
            if f is not None:
                findings.append(f)
        return

    # 1. <Tooltip label|content|text=...>...</Tooltip>
    if is_wrapper:
        if "measureTarget" not in attrs and not _attr_is_literal_true(
            attrs, "disabled"
        ):
            has_shortcut = _has_shortcut_attr(attrs)
            tip_attr = (
                attrs.get("label") or attrs.get("content") or attrs.get("text")
            )
            f: Finding | None = None
            if tip_attr is not None:
                tk, tv = tip_attr

                def resolve_wrapper(cat: Mapping[str, str]):
                    tip_text = (
                        tv if tk == "str" else resolve_static_expr(tv, cat)
                    )
                    vis_text, vis_dyn = extract_visible_text(
                        body, cat, icon_names
                    )
                    if vis_dyn:
                        return None
                    return vis_text, tip_text, has_shortcut

                f = _evaluate_across_locales(
                    rel, tag_line, f"<{tag}>", locales, resolve_wrapper
                )
                if f is None:
                    vis_text, rendered = extract_text_with_tokens(
                        body, en_catalog, icon_names
                    )
                    f = _dynamic_finding(
                        rel,
                        tag_line,
                        f"<{tag}>",
                        tv if tk == "str" else expression_text(tv, en_catalog),
                        vis_text,
                        rendered,
                        tv if tk == "expr" else None,
                        has_shortcut,
                    )
            if f is None:
                tooltip_text = _expr_token("?")
                if tip_attr is not None:
                    tk, tv = tip_attr
                    tooltip_text = (
                        tv if tk == "str" else expression_text(tv, en_catalog)
                    )
                f = _truncating_trigger_finding(
                    rel, tag_line, tag, attr_str, tooltip_text
                )
            if f is not None:
                findings.append(f)

    # 2. <Tooltip.Root> ... <Tooltip.Trigger> ... <Tooltip.Content> ... </Tooltip.Root>
    if is_root:
        if "measureTarget" not in attrs and not _attr_is_literal_true(
            attrs, "disabled"
        ):
            t_body, c_body, t_attrs = _find_tooltip_root_parts(body)
            f = None
            if t_body is not None and c_body is not None:
                has_shortcut = _has_hotkey_markup(c_body)

                def resolve_root(cat: Mapping[str, str]):
                    vis_text, vis_dyn = extract_visible_text(
                        t_body, cat, icon_names
                    )
                    tip_text, tip_dyn = extract_visible_text(
                        c_body, cat, icon_names
                    )
                    if vis_dyn or tip_dyn:
                        return None
                    return vis_text, tip_text, has_shortcut

                f = _evaluate_across_locales(
                    rel, tag_line, f"<{tag}>", locales, resolve_root
                )
                if f is None:
                    vis_text, rendered = extract_text_with_tokens(
                        t_body, en_catalog, icon_names
                    )
                    tip_text, _ = extract_text_with_tokens(
                        c_body, en_catalog, icon_names
                    )
                    f = _dynamic_finding(
                        rel,
                        tag_line,
                        f"<{tag}>",
                        tip_text,
                        vis_text,
                        rendered,
                        _single_expression(c_body),
                        has_shortcut,
                    )
            if f is None and t_body is not None:
                f = _truncating_trigger_finding(
                    rel,
                    tag_line,
                    tag,
                    t_attrs,
                    extract_text_with_tokens(c_body or "", en_catalog, icon_names)[0],
                )
            if f is not None:
                findings.append(f)

    # 3. <Button tooltip=...>...</Button> and other components with tooltip prop
    if has_tooltip_prop and tag not in SELF_GATING_TOOLTIP_COMPONENTS:
        tk, tv = attrs["tooltip"]
        sibling_shortcut = _has_shortcut_attr(attrs)
        sibling_disabled = _attr_is_literal_true(attrs, "tooltipDisabled")
        if not sibling_disabled:

            def resolve_prop(cat: Mapping[str, str]):
                if tk == "str":
                    tip_text, has_shortcut, is_disabled = tv, False, False
                else:
                    tip_text, has_shortcut, is_disabled = resolve_tooltip_expr(
                        tv, cat, icon_names
                    )
                if is_disabled:
                    return None
                vis_text, vis_dyn = extract_visible_text(body, cat, icon_names)
                if vis_dyn:
                    return None
                return vis_text, tip_text, has_shortcut or sibling_shortcut

            f = _evaluate_across_locales(
                rel, tag_line, f"<{tag} tooltip=...>", locales, resolve_prop
            )
            if f is None:
                tip_text, tip_expr, has_shortcut, is_disabled = _tooltip_prop_text(
                    tk, tv, en_catalog, icon_names
                )
                vis_text, rendered = extract_text_with_tokens(
                    body, en_catalog, icon_names
                )
                if not is_disabled:
                    f = _dynamic_finding(
                        rel,
                        tag_line,
                        f"<{tag} tooltip=...>",
                        tip_text,
                        vis_text,
                        rendered,
                        tip_expr,
                        has_shortcut or sibling_shortcut,
                    )
            if f is not None:
                findings.append(f)

    # 4. Native HTML <button title=...>...</button>, <span title=...>...</span>
    if has_title_attr:
        tk, tv = attrs["title"]

        def resolve_title(cat: Mapping[str, str]):
            tip_text = tv if tk == "str" else resolve_static_expr(tv, cat)
            vis_text, vis_dyn = extract_visible_text(body, cat, icon_names)
            if vis_dyn:
                return None
            return vis_text, tip_text, False

        f = _evaluate_across_locales(
            rel, tag_line, f"<{tag} title=...>", locales, resolve_title
        )
        if f is None:
            vis_text, rendered = extract_text_with_tokens(
                body, en_catalog, icon_names
            )
            f = _dynamic_finding(
                rel,
                tag_line,
                f"<{tag} title=...>",
                tv if tk == "str" else expression_text(tv, en_catalog),
                vis_text,
                rendered,
                tv if tk == "expr" else None,
                False,
            )
        if f is not None:
            findings.append(f)


def scan_source(
    rel: str,
    src: str,
    locales_or_en: Mapping[str, Mapping[str, str]] | Mapping[str, str],
) -> list[Finding]:
    """Return all redundant-tooltip findings in a single TSX/JSX source file.

    Accepts either a multi-locale mapping `{lang: {key: value}}` or a flat
    single-locale `{key: value}` catalog (treated as `{'en': catalog}`).
    """
    if "Tooltip" not in src and "tooltip" not in src and "title" not in src:
        return []

    if locales_or_en and isinstance(next(iter(locales_or_en.values())), str):
        locales: Mapping[str, Mapping[str, str]] = {"en": locales_or_en}  # type: ignore[dict-item]
    else:
        locales = locales_or_en  # type: ignore[assignment]

    findings: list[Finding] = []
    icon_names = extract_icon_imports(src)

    def scan_attr_expressions(attr_start: int, attr_end: int) -> None:
        """Scan any `{...}` JSX expression values inside an opening tag's attributes."""
        i = attr_start
        while i < attr_end:
            m = TAG_OPEN_SCAN_RE.search(src, i, attr_end)
            if not m:
                return
            j = m.start()
            tok = m.group(0)
            if tok in ('"', "'", "`"):
                i = skip_js_string(src, j)
            elif tok == "{":
                end = skip_balanced(src, j, "{", "}")
                scan_js_region(j + 1, min(end - 1, attr_end))
                i = end
            elif tok == "/" and j + 1 < attr_end and src[j + 1] in ("/", "*"):
                i = skip_comment(src, j)
            else:
                i = m.end()

    def scan_jsx_children(start: int, end: int) -> None:
        """Walk JSX children without treating prose apostrophes/quotes as JS strings."""
        i = start
        while i < end:
            m = JSX_CHILD_SCAN_RE.search(src, i, end)
            if not m:
                return
            j = m.start()
            ch = src[j]
            if ch == "{":
                close_brace = skip_balanced(src, j, "{", "}")
                scan_js_region(j + 1, min(close_brace - 1, end))
                i = close_brace
                continue
            # ch == '<'
            if src.startswith("<>", j):
                i = j + 2
                continue
            if src.startswith("</", j):
                gt = src.find(">", j + 2, end)
                i = end if gt == -1 else gt + 1
                continue
            tm = TAG_OPEN_RE.match(src, j)
            if tm:
                tag = tm.group(1)
                res = find_tag_open_end(src, tm.end())
                if res is not None and res[0] <= end:
                    open_end, sc = res
                    attr_end = open_end - (2 if sc else 1)
                    attr_str = src[tm.end() : attr_end]
                    if sc:
                        _check_jsx_element(
                            rel, src, j, tag, attr_str, None, locales, icon_names, findings
                        )
                        scan_attr_expressions(tm.end(), attr_end)
                        i = open_end
                        continue
                    close = find_matching_close(src, tag, open_end)
                    if close is not None and close[1] <= end:
                        c_start, c_end = close
                        _check_jsx_element(
                            rel,
                            src,
                            j,
                            tag,
                            attr_str,
                            src[open_end:c_start],
                            locales,
                            icon_names,
                            findings,
                        )
                        scan_attr_expressions(tm.end(), attr_end)
                        scan_jsx_children(open_end, c_start)
                        i = c_end
                        continue
            i = j + 1

    def scan_js_region(start: int, end: int) -> None:
        """Scan JS/TS code, skipping comments/strings/template literals/regexes and entering JSX."""
        i = start
        while i < end:
            m = JS_SCAN_RE.search(src, i, end)
            if not m:
                return
            j = m.start()
            ch = src[j]
            if ch in ('"', "'", "`"):
                i = skip_js_string(src, j)
                continue
            if ch == "/":
                if j + 1 < end and src[j + 1] in ("/", "*"):
                    i = skip_comment(src, j)
                    continue
                if _can_precede_expr(src, j):
                    re_end = skip_js_regex(src, j)
                    if re_end is not None and re_end <= end:
                        i = re_end
                        continue
                i = j + 1
                continue
            # ch == '<'
            if src.startswith("<>", j) and _can_precede_expr(src, j):
                # Fragment: scan until matching `</>`
                close_frag = find_matching_fragment_close(src, j + 2, end)
                if close_frag is not None:
                    scan_jsx_children(j + 2, close_frag)
                    i = close_frag + 3
                    continue
            tm = TAG_OPEN_RE.match(src, j)
            if tm and _can_precede_expr(src, j):
                tag = tm.group(1)
                res = find_tag_open_end(src, tm.end())
                if res is not None and res[0] <= end:
                    open_end, sc = res
                    attr_end = open_end - (2 if sc else 1)
                    attr_str = src[tm.end() : attr_end]
                    if sc:
                        _check_jsx_element(
                            rel, src, j, tag, attr_str, None, locales, icon_names, findings
                        )
                        scan_attr_expressions(tm.end(), attr_end)
                        i = open_end
                        continue
                    close = find_matching_close(src, tag, open_end)
                    if close is not None and close[1] <= end:
                        c_start, c_end = close
                        _check_jsx_element(
                            rel,
                            src,
                            j,
                            tag,
                            attr_str,
                            src[open_end:c_start],
                            locales,
                            icon_names,
                            findings,
                        )
                        scan_attr_expressions(tm.end(), attr_end)
                        scan_jsx_children(open_end, c_start)
                        i = c_end
                        continue
            i = j + 1

    scan_js_region(0, len(src))
    return findings


def candidate_files() -> list[str]:
    result = subprocess.run(
        [
            "git",
            "grep",
            "--threads=8",
            "--null",
            "-l",
            "-I",
            "-E",
            # Portable POSIX ERE (works identically on GNU libc and macOS/BSD libc).
            r"Tooltip|(^|[^[:alnum:]_])(tooltip|title)[[:space:]]*=",
            "--",
            "*.tsx",
            "*.jsx",
        ],
        stdout=subprocess.PIPE,
    )
    if result.returncode not in (0, 1):
        result.check_returncode()
    if not result.stdout:
        return []
    return [os.fsdecode(p) for p in result.stdout.split(b"\0") if p]


def collect_findings(root: Path | None = None) -> dict[str, list[Finding]]:
    base = root if root is not None else Path.cwd()
    files = candidate_files()
    if not files:
        return {}
    locales = load_locales(base)
    by_path: dict[str, list[Finding]] = defaultdict(list)
    for rel in files:
        path = base / rel
        try:
            src = path.read_text(encoding="utf-8", errors="ignore")
        except OSError:
            continue
        hits = scan_source(rel, src, locales)
        if hits:
            by_path[rel].extend(hits)
    return dict(by_path)


def format_pct(ratio: float) -> str:
    pct = ratio * 100
    if ratio > SIMILARITY_THRESHOLD and round(pct, 1) <= 70.0:
        return f"{pct:.2f}".rstrip("0").rstrip(".") + "%"
    return f"{pct:.1f}".rstrip("0").rstrip(".") + "%"


def format_locale_summary(locale_matches: tuple[tuple[str, float], ...]) -> str:
    if not locale_matches:
        return ""
    limit = 6
    shown = ", ".join(
        f"{lang}: {format_pct(ratio)}" for lang, ratio in locale_matches[:limit]
    )
    extra = len(locale_matches) - limit
    if extra > 0:
        return f"; locales: {shown} (+{extra} more)"
    return f"; locales: {shown}"


def format_finding(f: Finding) -> str:
    if f.reason:
        return f"{f.path}:{f.line}: {f.reason}"
    loc_info = format_locale_summary(f.locale_matches)
    return (
        f"{f.path}:{f.line}: tooltip {f.tooltip!r} is {format_pct(f.ratio)} "
        f"similar to visible text {f.visible!r} (> 70%{loc_info}); remove the "
        f"redundant tooltip or make it genuinely informative beyond the visible label"
    )


def main(argv: list[str] | None = None) -> int:
    args = sys.argv[1:] if argv is None else argv
    list_all = "--list" in args

    findings_by_path = collect_findings()
    if list_all:
        for path in sorted(findings_by_path):
            for f in findings_by_path[path]:
                print(format_finding(f))
        return 0

    counts = Counter({path: len(items) for path, items in findings_by_path.items()})
    failed = False
    for path in sorted(counts.keys() | BASELINE.keys()):
        count = counts[path]
        allowed = BASELINE.get(path, 0)
        if count > allowed:
            print(
                f"{path}: redundant tooltip count is {count} "
                f"({count - allowed:+d} vs baseline of {allowed}); "
                f"remove the redundant tooltip or make it genuinely informative beyond the visible label"
            )
            for f in findings_by_path[path]:
                print(f"  {format_finding(f)}")
            failed = True
        elif count < allowed:
            action = f"lower it to {count}" if count else "remove it"
            print(f"{path}: stale redundant tooltip baseline of {allowed}; {action}")
            failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
