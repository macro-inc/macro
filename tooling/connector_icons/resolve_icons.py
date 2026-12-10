#!/usr/bin/env python3
"""Pick the icon for every vendor MCP server Macro lists itself.

Run once when the catalog changes, not per request: the web shows the chosen
`icon_url` through the image proxy, so nothing here runs in production.

For each app in the shipped metadata (`native_apps.json`), candidates are,
in order of trust:

1. an override in `overrides.json` (a reviewed URL, or a domain to search);
2. the icons the server publishes in its MCP `initialize` result
   (`serverInfo.icons`, and `serverInfo.websiteUrl` as a domain to search);
3. the vendor site's own icons: `<link rel=icon|apple-touch-icon>`, its web
   app manifest, `/apple-touch-icon.png`, `/favicon.svg`, `/favicon.ico`,
   on the registrable domain of the server URL and of the current icon;
4. the icon already in the metadata.

Every candidate is downloaded and measured (format, pixel size, aspect
ratio). The best square-ish one wins; wide wordmarks and 16 px favicons lose
to anything better. Fetches are cached per URL, so several servers of one
vendor cost one search. Writes `icon_url` back into the metadata, the
provenance into `icons.json` and what failed into `report.md`.

Stdlib only. Usage:

    python3 -I tooling/connector_icons/resolve_icons.py [--metadata PATH] [--only slug,slug]
"""

from __future__ import annotations

import argparse
import concurrent.futures
import html.parser
import json
import re
import ssl
import struct
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent.parent
# Where the shipped metadata lives, newest layout first.
METADATA_PATHS = [
    REPO / "crates/integrations/integrations/outbound/src/app_metadata/native_apps.json",
    REPO / "crates/integrations/integrations/outbound/src/app_directory/native_apps.json",
    REPO / "crates/integrations/connectors/outbound/src/app_directory/native_apps.json",
]
MIGRATIONS = REPO / "crates/macro_db/macro_db_client/migrations"

# Some vendor sites refuse non-browser agents; the image proxy sends a
# browser-like agent for the same reason.
USER_AGENT = (
    "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0 Safari/537.36"
)
TIMEOUT = 12
MAX_BYTES = 2 * 1024 * 1024
# What the image proxy serves (services/image_proxy_service ALLOWED_MEDIA_TYPES).
RASTER_KINDS = {"png", "jpeg", "gif", "webp", "ico", "bmp", "avif"}
# An icon this many pixels across or more looks sharp at the sizes the app
# draws (20-40 CSS px at 2x).
GOOD_SIZE = 64
MIN_SIZE = 32
# Second-level labels under which the registrable domain has three labels.
TWO_LEVEL_SUFFIXES = {"co", "com", "org", "net", "ac", "gov", "edu"}


@dataclass
class Image:
    kind: str  # png, jpeg, gif, webp, ico, svg, ...
    width: int
    height: int

    @property
    def size(self) -> int:
        """Pixels across the short side; an SVG scales to anything."""
        return 1024 if self.kind == "svg" else min(self.width, self.height)

    @property
    def aspect(self) -> float:
        if not self.width or not self.height:
            return 1.0
        return max(self.width, self.height) / min(self.width, self.height)


@dataclass
class Candidate:
    url: str
    source: str  # override, mcp, manifest, link, apple-touch-icon, favicon, existing
    image: Image | None = None
    error: str | None = None

    def score(self) -> float:
        """Sharp enough beats sharper: past 128 px nothing shows, so trust,
        stability and an opaque tile decide. The current icon wins ties, so a
        rerun doesn't churn URLs; cache-busted URLs break on the vendor's next
        deploy."""
        if self.image is None:
            return -1
        score = float(min(self.image.size, 128)) if self.image.kind != "svg" else 120.0
        # A wordmark squeezed into a square tile is unreadable.
        if self.image.aspect > 1.25:
            score /= self.image.aspect**2
        score += {
            "override": 10_000,
            "mcp": 40,
            "existing": 30,
            # Drawn as an opaque square, so it reads on light and dark rows.
            "apple-touch-icon": 20,
            "manifest": 15,
        }.get(self.source, 0)
        if "?" not in self.url:
            score += 10
        return score

    def usable(self) -> bool:
        return self.image is not None and self.image.size >= MIN_SIZE and self.image.aspect <= 1.6


@dataclass
class Result:
    slug: str
    name: str
    chosen: Candidate | None
    tried: list[Candidate] = field(default_factory=list)
    domains: list[str] = field(default_factory=list)


_ctx = ssl.create_default_context()
_cache: dict[str, tuple[bytes, str, str] | Exception] = {}
_cache_lock = threading.Lock()
_url_locks: dict[str, threading.Lock] = {}


def fetch(url: str, *, data: bytes | None = None, headers: dict[str, str] | None = None) -> tuple[bytes, str, str]:
    """GET (or POST `data`) once per URL; returns body, content type, final URL."""
    key = url if data is None else f"POST {url}"
    with _cache_lock:
        lock = _url_locks.setdefault(key, threading.Lock())
    with lock:
        if key in _cache:
            hit = _cache[key]
            if isinstance(hit, Exception):
                raise hit
            return hit
        url = urllib.parse.quote(url, safe=":/?#[]@!$&'()*+,;=%~")
        request = urllib.request.Request(url, data=data, headers={"User-Agent": USER_AGENT, **(headers or {})})
        try:
            response = _open(request)
            with response:
                body = response.read(MAX_BYTES + 1)
                if len(body) > MAX_BYTES:
                    raise ValueError("too large")
                value = (body, response.headers.get("content-type", ""), response.geturl())
        except Exception as error:  # noqa: BLE001 - every failure is a report line
            _cache[key] = error
            raise
        _cache[key] = value
        return value


def _open(request: urllib.request.Request):
    """Open once, waiting out one rate limit."""
    try:
        return urllib.request.urlopen(request, timeout=TIMEOUT, context=_ctx)
    except urllib.error.HTTPError as error:
        if error.code != 429:
            raise
        time.sleep(3)
        return urllib.request.urlopen(request, timeout=TIMEOUT, context=_ctx)


def measure(body: bytes, content_type: str) -> Image | None:
    """Format and pixel size from the file's own header."""
    head = body[:64]
    if head.startswith(b"\x89PNG\r\n\x1a\n") and len(body) >= 24:
        width, height = struct.unpack(">II", body[16:24])
        return Image("png", width, height)
    if head[:6] in (b"GIF87a", b"GIF89a"):
        width, height = struct.unpack("<HH", body[6:10])
        return Image("gif", width, height)
    if head.startswith(b"\xff\xd8"):
        return _jpeg(body)
    if head[:4] == b"RIFF" and head[8:12] == b"WEBP":
        return _webp(body)
    if head[:4] == b"\x00\x00\x01\x00":
        return _ico(body)
    if head[:2] == b"BM" and len(body) >= 26:
        width, height = struct.unpack("<ii", body[18:26])
        return Image("bmp", width, abs(height))
    text = body[:4096].decode("utf-8", "ignore").lower()
    if "<svg" in text or "image/svg" in content_type:
        return _svg(body.decode("utf-8", "ignore"))
    if b"ftypavif" in body[:32]:
        return Image("avif", 0, 0)
    return None


def _jpeg(body: bytes) -> Image | None:
    i = 2
    while i + 9 < len(body):
        if body[i] != 0xFF:
            i += 1
            continue
        marker = body[i + 1]
        if marker in (0xC0, 0xC1, 0xC2, 0xC3, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCD, 0xCE, 0xCF):
            height, width = struct.unpack(">HH", body[i + 5 : i + 9])
            return Image("jpeg", width, height)
        length = struct.unpack(">H", body[i + 2 : i + 4])[0]
        i += 2 + length
    return None


def _webp(body: bytes) -> Image | None:
    chunk = body[12:16]
    if chunk == b"VP8 " and len(body) >= 30:
        width, height = struct.unpack("<HH", body[26:30])
        return Image("webp", width & 0x3FFF, height & 0x3FFF)
    if chunk == b"VP8L" and len(body) >= 25:
        bits = int.from_bytes(body[21:25], "little")
        return Image("webp", (bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1)
    if chunk == b"VP8X" and len(body) >= 30:
        width = int.from_bytes(body[24:27], "little") + 1
        height = int.from_bytes(body[27:30], "little") + 1
        return Image("webp", width, height)
    return None


def _ico(body: bytes) -> Image | None:
    count = struct.unpack("<H", body[4:6])[0]
    best = (0, 0)
    for n in range(min(count, 32)):
        entry = body[6 + 16 * n : 22 + 16 * n]
        if len(entry) < 16:
            break
        width = entry[0] or 256
        height = entry[1] or 256
        if width * height > best[0] * best[1]:
            best = (width, height)
    return Image("ico", *best) if best[0] else None


def _svg(text: str) -> Image | None:
    match = re.search(r"<svg\b[^>]*>", text, re.I | re.S)
    if not match:
        return None
    tag = match.group(0)
    view_box = re.search(r'viewBox\s*=\s*["\']\s*[-\d.]+[\s,]+[-\d.]+[\s,]+([\d.]+)[\s,]+([\d.]+)', tag, re.I)
    if view_box:
        return Image("svg", round(float(view_box.group(1))), round(float(view_box.group(2))))
    width = re.search(r'\swidth\s*=\s*["\']([\d.]+)', tag)
    height = re.search(r'\sheight\s*=\s*["\']([\d.]+)', tag)
    if width and height:
        return Image("svg", round(float(width.group(1))), round(float(height.group(1))))
    return Image("svg", 1, 1)


def probe(candidate: Candidate) -> Candidate:
    try:
        body, content_type, _ = fetch(candidate.url)
    except Exception as error:  # noqa: BLE001
        candidate.error = _describe(error)
        return candidate
    candidate.image = measure(body, content_type)
    if candidate.image is None:
        candidate.error = f"not an image ({content_type or 'no content type'})"
    return candidate


def _describe(error: Exception) -> str:
    if isinstance(error, urllib.error.HTTPError):
        return f"HTTP {error.code}"
    if isinstance(error, urllib.error.URLError):
        return f"unreachable ({error.reason})"
    return type(error).__name__ + (f": {error}" if str(error) else "")


class _HeadLinks(html.parser.HTMLParser):
    def __init__(self) -> None:
        super().__init__()
        self.links: list[dict[str, str]] = []

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag == "link":
            self.links.append({k.lower(): (v or "") for k, v in attrs})


def site_candidates(domain: str) -> list[Candidate]:
    """The icons a vendor's home page and manifest name, then the usual paths."""
    found: list[Candidate] = []
    base = f"https://{domain}/"
    try:
        try:
            body, _, final = fetch(base)
        except Exception:  # noqa: BLE001 - some vendors answer only on www
            base = f"https://www.{domain}/"
            body, _, final = fetch(base)
        base = final
        parser = _HeadLinks()
        parser.feed(body[:500_000].decode("utf-8", "ignore"))
        for link in parser.links:
            rel = link.get("rel", "").lower().split()
            href = link.get("href", "").strip()
            if not href or href.startswith("data:"):
                continue
            url = urllib.parse.urljoin(base, href)
            if "manifest" in rel:
                found.extend(_manifest_icons(url))
            elif "apple-touch-icon" in rel or "apple-touch-icon-precomposed" in rel:
                found.append(Candidate(url, "apple-touch-icon"))
            elif "icon" in rel:
                found.append(Candidate(url, "link"))
    except Exception:  # noqa: BLE001 - the fixed paths below still apply
        pass
    root = urllib.parse.urljoin(base, "/")
    for path, source in (("apple-touch-icon.png", "apple-touch-icon"), ("favicon.svg", "favicon"), ("favicon.ico", "favicon")):
        found.append(Candidate(urllib.parse.urljoin(root, path), source))
    return found


def _manifest_icons(url: str) -> list[Candidate]:
    try:
        body, _, final = fetch(url)
        manifest = json.loads(body)
    except Exception:  # noqa: BLE001
        return []
    icons = manifest.get("icons") if isinstance(manifest, dict) else None
    out = []
    for icon in icons if isinstance(icons, list) else []:
        if not isinstance(icon, dict) or not icon.get("src"):
            continue
        # Maskable icons are drawn for a crop and look padded in a tile.
        if "maskable" in str(icon.get("purpose", "")) and "any" not in str(icon.get("purpose", "")):
            continue
        out.append(Candidate(urllib.parse.urljoin(final, icon["src"]), "manifest"))
    return out


def mcp_info(server_url: str) -> tuple[list[Candidate], str | None]:
    """The icons and website a server publishes in `initialize`, if it answers unauthenticated."""
    payload = json.dumps(
        {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "macro-catalog-icons", "version": "1"},
            },
        }
    ).encode()
    try:
        body, content_type, _ = fetch(
            server_url,
            data=payload,
            headers={"Content-Type": "application/json", "Accept": "application/json, text/event-stream"},
        )
    except Exception:  # noqa: BLE001 - most servers want sign-in first
        return [], None
    text = body.decode("utf-8", "ignore")
    if "event-stream" in content_type:
        text = "\n".join(line[5:].strip() for line in text.splitlines() if line.startswith("data:"))
    try:
        message = json.loads(text.splitlines()[0] if "event-stream" in content_type else text)
    except Exception:  # noqa: BLE001
        return [], None
    info = (message.get("result") or {}).get("serverInfo") or {}
    icons = [
        Candidate(urllib.parse.urljoin(server_url, icon["src"]), "mcp")
        for icon in info.get("icons") or []
        if isinstance(icon, dict) and str(icon.get("src", "")).startswith(("https://", "/"))
    ]
    website = info.get("websiteUrl")
    return icons, registrable(website) if isinstance(website, str) else None


def registrable(url: str) -> str | None:
    """`mcp.eu.vendor.co.uk` -> `vendor.co.uk`, without a public suffix list."""
    host = urllib.parse.urlsplit(url if "//" in url else f"//{url}").hostname
    if not host or re.fullmatch(r"[\d.]+", host):
        return None
    labels = host.lower().split(".")
    if len(labels) >= 3 and labels[-2] in TWO_LEVEL_SUFFIXES and len(labels[-1]) == 2:
        return ".".join(labels[-3:])
    return ".".join(labels[-2:])


# Hosts that serve many vendors' files; their domain says nothing about the vendor.
SHARED_HOSTS = {
    "website-files.com", "framerusercontent.com", "cloudfront.net", "amazonaws.com", "googleusercontent.com",
    "githubusercontent.com", "github.io", "vercel.app", "netlify.app", "wixstatic.com", "squarespace-cdn.com",
    "hubspotusercontent-na1.net", "ctfassets.net", "imgix.net", "cdn-website.com", "webflow.io", "notion.site",
    "sanity.io", "storyblok.com", "prismic.io", "gstatic.com", "zendesk.com", "cdninstagram.com",
}  # fmt: skip


def overlay_servers() -> dict[str, str]:
    """Slug -> MCP server URL, replayed from the overlay migrations."""
    servers: dict[str, str] = {}
    files = sorted(p for p in MIGRATIONS.glob("*.sql") if "mcp_overlays" in p.read_text())
    for path in files:
        sql = path.read_text()
        for statement in sql.split(";"):
            if re.search(r"INSERT\s+INTO\s+mcp_overlays", statement, re.I):
                for slug, url in re.findall(r"\(\s*'([^']+)'\s*,\s*'(https?://[^']+)'\s*\)", statement):
                    servers[slug] = url
            elif re.search(r"DELETE\s+FROM\s+mcp_overlays", statement, re.I):
                for slug in re.findall(r"'([^']+)'", statement):
                    servers.pop(slug, None)
    return servers


def resolve(slug: str, app: dict, server_url: str | None, override: dict | None) -> Result:
    result = Result(slug, app.get("name", slug), None)
    candidates: list[Candidate] = []
    domains: list[str] = []
    if override:
        if override.get("url"):
            candidates.append(Candidate(override["url"], "override"))
        if override.get("domain"):
            domains.append(override["domain"])
    if server_url:
        icons, website = mcp_info(server_url)
        candidates.extend(icons)
        if website:
            domains.append(website)
        if domain := registrable(server_url):
            domains.append(domain)
    existing = app.get("icon_url")
    if existing:
        candidates.append(Candidate(existing, "existing"))
        domain = registrable(existing)
        if domain and domain not in SHARED_HOSTS:
            domains.append(domain)
    for domain in dict.fromkeys(d for d in domains if d not in SHARED_HOSTS):
        result.domains.append(domain)
        candidates.extend(site_candidates(domain))
    seen: dict[str, Candidate] = {}
    for candidate in candidates:
        # The repository's PII scan reads a retina suffix (`icon` at `2x.png`) as an email.
        if "@" not in candidate.url:
            seen.setdefault(candidate.url, candidate)
    result.tried = [probe(c) for c in seen.values()]
    usable = [c for c in result.tried if c.image is not None and c.image.kind in RASTER_KINDS | {"svg"}]
    if usable:
        best = max(usable, key=Candidate.score)
        if best.usable() or best.source in ("override", "existing") or best.image.size >= 16:
            result.chosen = best
    # A site that refuses scripts (403, 429, a dropped connection) may still
    # serve its icon to the image proxy: keep the reviewed icon rather than
    # drop it. A 404 or a non-image means it is gone.
    if result.chosen is None and existing:
        kept = seen.get(existing)
        if kept and kept.error and not kept.error.startswith(("HTTP 404", "HTTP 410", "not an image")):
            result.chosen = kept
    return result


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--metadata", type=Path, help="native_apps.json to read and rewrite")
    parser.add_argument("--only", help="comma-separated slugs to resolve (others keep their icon)")
    parser.add_argument("--dry-run", action="store_true", help="report only; write nothing")
    parser.add_argument("--jobs", type=int, default=24)
    args = parser.parse_args()

    metadata_path = args.metadata or next((p for p in METADATA_PATHS if p.exists()), METADATA_PATHS[0])
    apps: dict[str, dict] = json.loads(metadata_path.read_text())
    overrides: dict[str, dict] = json.loads((HERE / "overrides.json").read_text())
    servers = overlay_servers()
    only = set(args.only.split(",")) if args.only else None
    slugs = [s for s in apps if only is None or s in only]

    with concurrent.futures.ThreadPoolExecutor(args.jobs) as pool:
        futures = {
            pool.submit(resolve, slug, apps[slug], servers.get(slug), overrides.get(slug)): slug for slug in slugs
        }
        results: dict[str, Result] = {}
        for done, future in enumerate(concurrent.futures.as_completed(futures), 1):
            result = future.result()
            results[result.slug] = result
            print(f"[{done}/{len(slugs)}] {result.slug}: {result.chosen.url if result.chosen else '-'}", file=sys.stderr)

    provenance_path = HERE / "icons.json"
    provenance = json.loads(provenance_path.read_text()) if provenance_path.exists() else {}
    for slug, result in sorted(results.items()):
        chosen = result.chosen
        if chosen and chosen.image is None:
            apps[slug]["icon_url"] = chosen.url
            provenance[slug] = {"icon_url": chosen.url, "source": chosen.source, "quality": "unverified"}
        elif chosen:
            apps[slug]["icon_url"] = chosen.url
            provenance[slug] = {
                "icon_url": chosen.url,
                "source": chosen.source,
                "format": chosen.image.kind,
                "size": chosen.image.size if chosen.image.kind != "svg" else "svg",
                "aspect": round(chosen.image.aspect, 2),
                "quality": "good" if chosen.usable() and chosen.image.size >= GOOD_SIZE else ("ok" if chosen.usable() else "low"),
            }
        else:
            apps[slug]["icon_url"] = None
            provenance[slug] = {"icon_url": None, "source": None, "quality": "none"}
    provenance = {slug: provenance[slug] for slug in sorted(provenance) if slug in apps}

    report = render_report(apps, provenance, results, servers)
    if args.dry_run:
        print(report)
        return 0
    metadata_path.write_text(json.dumps(apps, indent=2, ensure_ascii=False) + "\n")
    provenance_path.write_text(json.dumps(provenance, indent=2, ensure_ascii=False) + "\n")
    (HERE / "report.md").write_text(report)
    print(report.split("\n\n", 2)[1], file=sys.stderr)
    return 0


def render_report(apps: dict, provenance: dict, results: dict[str, Result], servers: dict[str, str]) -> str:
    counts: dict[str, int] = {}
    for entry in provenance.values():
        counts[entry["quality"]] = counts.get(entry["quality"], 0) + 1
    real = counts.get("good", 0) + counts.get("ok", 0)
    lines = [
        "# Connector icon report",
        "",
        f"{real} of {len(provenance)} apps have a real icon ({counts.get('good', 0)} at {GOOD_SIZE}px or more or SVG, "
        f"{counts.get('ok', 0)} at {MIN_SIZE}-{GOOD_SIZE - 1}px); {counts.get('low', 0)} only a small or odd-shaped one; "
        f"{counts.get('unverified', 0)} kept unverified (the site refused the resolver); "
        f"{counts.get('none', 0)} none (the app draws a monogram).",
        "",
        "Generated by `resolve_icons.py`; fix a row by pinning it in `overrides.json` and rerunning.",
        "",
    ]
    by_source: dict[str, int] = {}
    for entry in provenance.values():
        if entry["source"]:
            by_source[entry["source"]] = by_source.get(entry["source"], 0) + 1
    lines += ["## Where icons came from", ""] + [f"- {s}: {n}" for s, n in sorted(by_source.items(), key=lambda x: -x[1])] + [""]

    shared: dict[str, list[str]] = {}
    for slug, entry in provenance.items():
        if entry["icon_url"]:
            shared.setdefault(entry["icon_url"], []).append(slug)
    groups = {url: slugs for url, slugs in shared.items() if len(slugs) > 1}
    if groups:
        lines += ["## One vendor, several servers (one icon)", ""]
        lines += [f"- {', '.join(slugs)}" for slugs in groups.values()] + [""]

    attention = [slug for slug, entry in provenance.items() if entry["quality"] in ("low", "none", "unverified")]
    if attention:
        lines += ["## Needs a look", "", "| app | server | result | tried |", "| --- | --- | --- | --- |"]
        for slug in attention:
            result = results.get(slug)
            tried = "; ".join(
                f"{c.source}: {c.error or f'{c.image.kind} {c.image.width}x{c.image.height}'}"
                for c in (result.tried if result else [])
            )[:300]
            entry = provenance[slug]
            what = f"{entry['format']} {entry['size']}" if entry.get("format") else entry["quality"]
            lines.append(f"| {slug} | {servers.get(slug, '')} | {what} | {tried} |")
        lines.append("")
    return "\n".join(lines)


if __name__ == "__main__":
    sys.exit(main())
