"""Build the marketing app for a CDN subdirectory without changing production routing."""
from pathlib import Path
import re
import sys

if sys.argv[1] == "prepare":
    app = Path("src/app/main/App.tsx")
    text = app.read_text()
    original = "import { Navigate, Route, Router, useLocation }"
    if original not in text:
        raise RuntimeError("Website router import changed")
    app.write_text(text.replace(original, "import { Navigate, Route, MemoryRouter as Router, useLocation }", 1))
else:
    # The deployed website owns its public images, videos and fonts. Reuse those
    # URLs so the preview branch only stores assets compiled from this checkout.
    import shutil
    dist = Path("dist")
    for bundle in (dist / "assets").iterdir():
        if bundle.suffix not in (".js", ".css"):
            continue
        text = bundle.read_text()
        text = re.sub(r"""(?<=[\"'`(])/(video/|fonts/|og/|macro-favicon\.svg|logo\.png)""", r"https://macro.com/\1", text)
        bundle.write_text(text)
    for item in dist.iterdir():
        if item.name in ("assets", "fonts", "index.html"):
            continue
        shutil.rmtree(item) if item.is_dir() else item.unlink()
    page = dist / "index.html"
    html = page.read_text().replace("<head>", '<head><meta name="robots" content="noindex,nofollow">', 1)
    html = html.replace('href="/macro-favicon.svg"', 'href="https://macro.com/macro-favicon.svg"')
    page.write_text(html)
