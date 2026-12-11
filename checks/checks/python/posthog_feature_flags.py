"""Every key declared in feature-flags.json is a flag in PostHog.

A declared key that PostHog has no flag for (active or not, but not deleted)
fails the check: create it (off) in PostHog, or remove the declaration.
PostHog may have more flags than the file declares; those are listed as a
note and never fail the check.

One read-only request: `GET /flags/definitions` with the feature flags secure
API key (`phs_`). It lists every flag that is not deleted, whatever its
evaluation runtime (server, client or all), so browser-only flags are
compared too.

The key comes from, in order:

1. `POSTHOG_FEATURE_FLAGS_SECURE_API_KEY` in the environment;
2. Doppler (`email-service`/`dev`, read only), with `DOPPLER_TOKEN` from the
   environment (CI) or the logged-in Doppler CLI's token.

Without a key, or when Doppler can't be read, the check is skipped locally,
with one line saying how to run it, and fails in CI (`CI` set), except on
Dependabot pull requests, which get no repository secrets. A Doppler failure
says Doppler; a PostHog failure says PostHog.

Run: `python3 checks/checks/python/posthog_feature_flags.py`.
"""

import json
import os
import shutil
import subprocess
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

DECLARATIONS = Path("feature-flags.json")
KEY_VAR = "POSTHOG_FEATURE_FLAGS_SECURE_API_KEY"
POSTHOG_HOST = "https://us.i.posthog.com"
DOPPLER_PROJECT = "email-service"
DOPPLER_CONFIG = "dev"
TIMEOUT_SECONDS = 10
ENABLE = (
    f"set {KEY_VAR}, DOPPLER_TOKEN, or log in with `doppler login` "
    f"(reads {DOPPLER_PROJECT}/{DOPPLER_CONFIG})"
)


def compare(declared: set[str], definitions: list[dict]) -> tuple[list[str], list[str]]:
    """(declared keys PostHog lacks, PostHog flags not declared), each sorted.

    A deleted definition doesn't count as a flag PostHog has.
    """
    existing = {d["key"] for d in definitions if not d.get("deleted")}
    return sorted(declared - existing), sorted(existing - declared)


class DopplerError(Exception):
    """The PostHog key could not be read from Doppler."""


def doppler_token(env: dict[str, str]) -> str | None:
    token = env.get("DOPPLER_TOKEN", "").strip()
    if token or not shutil.which("doppler"):
        return token or None
    result = subprocess.run(
        ["doppler", "configure", "get", "token", "--plain"],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        return None
    return result.stdout.strip() or None


def get_json(url: str, token: str) -> dict:
    request = urllib.request.Request(url, headers={"Authorization": f"Bearer {token}"})
    with urllib.request.urlopen(request, timeout=TIMEOUT_SECONDS) as response:
        return json.load(response)


def secure_key(env: dict[str, str]) -> str | None:
    key = env.get(KEY_VAR, "").strip()
    if key:
        return key
    token = doppler_token(env)
    if not token:
        return None
    query = urllib.parse.urlencode(
        {"project": DOPPLER_PROJECT, "config": DOPPLER_CONFIG, "name": KEY_VAR}
    )
    url = f"https://api.doppler.com/v3/configs/config/secret?{query}"
    try:
        return get_json(url, token)["value"]["raw"].strip() or None
    except (OSError, urllib.error.URLError, ValueError, KeyError, TypeError) as error:
        raise DopplerError(
            f"could not read {KEY_VAR} from Doppler ({DOPPLER_PROJECT}/{DOPPLER_CONFIG}): {error}"
        ) from error


def fetch_definitions(key: str) -> list[dict]:
    flags = get_json(f"{POSTHOG_HOST}/flags/definitions", key).get("flags")
    if not isinstance(flags, list):
        raise ValueError("PostHog sent no flags list")
    return flags


def report(missing: list[str]) -> list[str]:
    """The failure lines: declared keys PostHog lacks."""
    if not missing:
        return []
    return [
        f"{DECLARATIONS}: {len(missing)} declared flag(s) missing in PostHog "
        "(create each in PostHog, off, or remove the declaration):",
        *(f"  {key}" for key in missing),
    ]


def note(undeclared: list[str]) -> list[str]:
    """Informational lines: PostHog flags the file doesn't declare (allowed)."""
    if not undeclared:
        return []
    return [
        f"note: {len(undeclared)} PostHog flag(s) not in {DECLARATIONS} "
        "(allowed; declare one when code reads it):",
        *(f"  {key}" for key in undeclared),
    ]


def main(
    env: dict[str, str] | None = None,
    read_key=secure_key,
    read_flags=fetch_definitions,
) -> int:
    """`read_key` and `read_flags` are the two network reads, swapped in tests."""
    env = dict(os.environ if env is None else env)
    try:
        declared = set(json.loads(DECLARATIONS.read_text()))
    except (OSError, json.JSONDecodeError, TypeError) as error:
        print(f"{DECLARATIONS}: {error}")
        return 1
    in_ci = bool(env.get("CI")) and env.get("PR_AUTHOR") != "dependabot[bot]"
    try:
        key = read_key(env)
    except DopplerError as error:
        if in_ci:
            print(f"{DECLARATIONS}: {error}")
            return 1
        key = None
    if key is None:
        if in_ci:
            print(f"{DECLARATIONS}: no PostHog key in CI to compare flags; {ENABLE}")
            return 1
        print(f"skipped: PostHog flags not compared with {DECLARATIONS}; to run it, {ENABLE}")
        return 0
    try:
        definitions = read_flags(key)
    except (OSError, urllib.error.URLError, ValueError, KeyError, TypeError) as error:
        print(f"{DECLARATIONS}: could not read PostHog's flags: {error}")
        return 1
    missing, undeclared = compare(declared, definitions)
    failures = report(missing)
    for line in failures + note(undeclared):
        print(line)
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
