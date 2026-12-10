"""Macro's tailnet policy as code (README "Tailnet").

usage: policy.py <check|diff|apply> <policy.hujson>

- check: parse the file offline (HuJSON: JSON with comments and trailing
  commas) and check its groups are declared empty (members stay out of the
  repository). `nix flake check` runs it.
- diff: fill each group's members from the live policy, have Tailscale
  validate the result, and print the diff against the live policy.
- apply: as diff, then replace the live policy, only if nobody changed it
  since it was read (If-Match on its ETag).

The API is reached with an OAuth client (scope Policy File: write) from the
JSON file $TAILSCALE_POLICY_OAUTH (default
~/.config/tailscale-macro/policy.json): {"client_id": ..., "client_secret": ...}.
Nothing secret is printed. The diff shows group members (email addresses):
don't paste it anywhere public.
"""

import difflib
import json
import os
import re
import sys
import urllib.error
import urllib.parse
import urllib.request

API = "https://api.tailscale.com/api/v2"
ACL = f"{API}/tailnet/-/acl"


def strip_hujson(text: str) -> str:
    """HuJSON -> JSON: drop comments and trailing commas outside strings."""
    out = []
    i, n = 0, len(text)
    while i < n:
        c = text[i]
        if c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            out.append(text[i : j + 1])
            i = j + 1
        elif text.startswith("//", i):
            i = text.find("\n", i)
            i = n if i < 0 else i
        elif text.startswith("/*", i):
            i = text.index("*/", i) + 2
        else:
            out.append(c)
            i += 1
    return re.sub(r",(\s*[\]}])", r"\1", "".join(out))


def parse(text: str) -> dict:
    return json.loads(strip_hujson(text))


# A group line in the file: `"group:name": [],` (members filled in later).
GROUP_LINE = re.compile(r'^(\s*"(group:[a-z0-9-]+)"\s*:\s*)\[\](,?)', re.M)


def check(text: str) -> dict:
    policy = parse(text)
    groups = policy.get("groups", {})
    declared = {m.group(2) for m in GROUP_LINE.finditer(text)}
    for name, members in groups.items():
        if members:
            sys.exit(f"{name}: list no members here; they live in the tailnet")
        if name not in declared:
            sys.exit(f'{name}: write it on one line as "{name}": [],')
    return policy


def token() -> str:
    path = os.environ.get(
        "TAILSCALE_POLICY_OAUTH",
        os.path.expanduser("~/.config/tailscale-macro/policy.json"),
    )
    with open(path) as f:
        creds = json.load(f)
    body = urllib.parse.urlencode(
        {
            "client_id": creds["client_id"],
            "client_secret": creds["client_secret"],
            "grant_type": "client_credentials",
        }
    ).encode()
    with urllib.request.urlopen(f"{API}/oauth/token", body) as r:
        return json.load(r)["access_token"]


def call(tok: str, method: str, url: str, accept: str, body=None, headers=None):
    req = urllib.request.Request(url, data=body, method=method)
    req.add_header("Authorization", f"Bearer {tok}")
    req.add_header("Accept", accept)
    for k, v in (headers or {}).items():
        req.add_header(k, v)
    try:
        with urllib.request.urlopen(req) as r:
            return r.read().decode(), r.headers
    except urllib.error.HTTPError as e:
        sys.exit(f"{method} {url}: {e.code} {e.read().decode()}")


def main() -> None:
    if len(sys.argv) != 3 or sys.argv[1] not in ("check", "diff", "apply"):
        sys.exit(__doc__)
    mode, path = sys.argv[1:]
    with open(path) as f:
        text = f.read()
    check(text)
    if mode == "check":
        return

    tok = token()
    live_text, headers = call(tok, "GET", ACL, "application/hujson")
    etag = headers["ETag"]
    live_groups = parse(live_text).get("groups", {})

    def fill(m: re.Match) -> str:
        members = live_groups.get(m.group(2), [])
        return f"{m.group(1)}{json.dumps(members)}{m.group(3)}"

    new_text = GROUP_LINE.sub(fill, text)
    hujson = {"Content-Type": "application/hujson"}
    result, _ = call(
        tok, "POST", f"{ACL}/validate", "application/json", new_text.encode(), hujson
    )
    if json.loads(result or "{}").get("message"):
        sys.exit(f"Tailscale refuses the policy: {result}")

    diff = list(
        difflib.unified_diff(
            live_text.splitlines(keepends=True),
            new_text.splitlines(keepends=True),
            "live",
            path,
        )
    )
    sys.stdout.writelines(diff)
    if not diff:
        print("The live policy is this file.")
        return
    if mode == "apply":
        call(
            tok,
            "POST",
            ACL,
            "application/json",
            new_text.encode(),
            {**hujson, "If-Match": etag},
        )
        print("Applied.")


if __name__ == "__main__":
    main()
