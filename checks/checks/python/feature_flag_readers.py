"""Which declared feature flags code reads is derived here, never written by hand.

`feature-flags.json` lists every PostHog flag (`posthog_feature_flags.py`
keeps the two equal). A key is read when code names it the only ways the
flag interfaces accept:

- Rust: `feature_flags_core::flags::<CONST>`, the const `build.rs` generates
  for the key;
- web (`apps/web/src`, `packages`): `key: '<key>'` (`defineFlag`) or a
  `FlagKey`-typed `'<key>'` handed to the flag source.

Test files don't count. Three rules:

1. Every declared key has a reader, or is in `UNREAD`: PostHog flags no code
   reads, waiting to be deleted in PostHog and in the file. The list only
   shrinks; a new flag gets a reader in the change that declares it.
2. A key in `UNREAD` that code now reads, or that the file no longer declares,
   fails too: take it off the list.
3. Descriptions say what a flag controls, never whether code reads it: no
   "read by code", "not read", "no reader", "unused" or "declared from".
   Reader status lives only here, where it can't drift.

Run: `python3 checks/checks/python/feature_flag_readers.py`.
"""

import json
import re
import subprocess
import sys
from pathlib import Path

DECLARATIONS = Path("feature-flags.json")

UNREAD = frozenset(
    {
        "ai-code-mode",
        "bot-management",
        "claude-cloud",
        "composio",
        "connect-slack-testers",
        "connect-v2",
        "disable-old-home",
        "enable-agent-dashboards",
        "enable-agent-navigation",
        "enable-agent-response-feedback",
        "enable-agent-session-activity",
        "enable-agent-signup",
        "enable-agent-work",
        "enable-ai-usage-billing",
        "enable-bulk-document-wakeup",
        "enable-calendar-prompt-mobile",
        "enable-calendar-prompt-web",
        "enable-calendar-scheduling",
        "enable-calendar-ui",
        "enable-call-channel-thread",
        "enable-calls",
        "enable-canvas-artifacts",
        "enable-canvas-next",
        "enable-channel-bots",
        "enable-channel-local-sync",
        "enable-channel-notification-list",
        "enable-channel-stack-done-checks",
        "enable-chat-v3-agents",
        "enable-codebase",
        "enable-crm",
        "enable-crm-activity",
        "enable-crm-pipelines",
        "enable-databases",
        "enable-desktop-tabs",
        "enable-dictation",
        "enable-document-channel-mentions",
        "enable-email-read-receipts",
        "enable-email-render-cache",
        "enable-email-saved-views",
        "enable-email-signatures",
        "enable-experimental-features",
        "enable-for-you",
        "enable-forms",
        "enable-fusion-import",
        "enable-generative-ui",
        "enable-git-blame",
        "enable-graphql-soup",
        "enable-home-recommendations",
        "enable-home-view",
        "enable-hotkey-profiles",
        "enable-link-previews",
        "enable-machines-cutover",
        "enable-multi-inbox",
        "enable-new-app-views",
        "enable-new-channels",
        "enable-new-home",
        "enable-new-inbox-view",
        "enable-new-login",
        "enable-new-onboarding",
        "enable-new-pricing",
        "enable-notification-settings",
        "enable-onboarding-v4",
        "enable-private-links",
        "enable-projects",
        "enable-quick-calls",
        "enable-reminders",
        "enable-routine-code-steps",
        "enable-routine-conditions",
        "enable-routine-sharing",
        "enable-scheduled-call-resume",
        "enable-sidebar-promotions",
        "enable-slack-archive-import",
        "enable-slack-connector",
        "enable-snippets",
        "enable-soup-filter-persistence",
        "enable-soup-group-by",
        "enable-spreadsheets",
        "enable-supported-soup-foreign-entities",
        "enable-tags-fe",
        "enable-tags-search-fe",
        "enable-task-duplicates",
        "enable-team-agents",
        "enable-team-invite-tiers",
        "enable-teams-onboarding",
        "enable-teams-settings",
        "enable-unified-document-discussions",
        "enable-unified-notifications",
        "find-in-view-channels",
        "inline-ai-editing",
        "macro-connect",
        "nango",
        "onboarding-v4-connectors",
        "pipedream-mcp",
        "pipedream-outage-banner",
        "public-event-log-email",
        "public-event-log-kill-switch",
    }
)

RUST_READ = r"feature_flags_core::flags::[A-Z0-9_]+"
WEB_READ = r"""(key:[[:space:]]*|FlagKey[[:space:]]*=[[:space:]]*)['"][a-z0-9-]+['"]"""
NOT_TESTS = [
    ":!*.test.ts",
    ":!*.test.tsx",
    ":!**/test.rs",
    ":!**/test/**",
    ":!**/tests/**",
    ":!**/browser-test/**",
    ":!crates/platform/config/feature_flags/**",
]
READER_CLAIM = re.compile(
    r"read by|\bnot read\b|no reader|\bunused\b|declared from", re.IGNORECASE
)


def grep(pattern: str, paths: list[str]) -> str:
    """Matches of `pattern` in tracked files under `paths`, outside tests."""
    result = subprocess.run(
        ["git", "grep", "-hoE", pattern, "--", *paths, *NOT_TESTS],
        capture_output=True,
        text=True,
    )
    if result.returncode > 1:
        raise RuntimeError(result.stderr.strip())
    return result.stdout


def read_keys() -> set[str]:
    """The keys code reads: Rust consts mapped back to keys, and web keys."""
    rust = {
        const.lower().replace("_", "-")
        for const in re.findall(r"flags::([A-Z0-9_]+)", grep(RUST_READ, ["*.rs"]))
    }
    web = set(
        re.findall(
            r"""['"]([a-z0-9-]+)['"]""",
            grep(
                WEB_READ,
                [
                    "apps/web/src/*.ts",
                    "apps/web/src/*.tsx",
                    "packages/*.ts",
                    "packages/*.tsx",
                ],
            ),
        )
    )
    return rust | web


def problems(declared: dict, read: set[str], unread: frozenset[str]) -> list[str]:
    lines = []
    for key in sorted(declared.keys() - read - unread):
        lines.append(
            f"{DECLARATIONS}: {key}: no code reads it; read it in this change, "
            "or delete the flag in PostHog and here"
        )
    for key in sorted(unread & read):
        lines.append(f"{DECLARATIONS}: {key}: code reads it now; remove it from UNREAD")
    for key in sorted(unread - declared.keys()):
        lines.append(f"{DECLARATIONS}: {key}: no longer declared; remove it from UNREAD")
    for key, declaration in declared.items():
        if READER_CLAIM.search(declaration.get("description", "")):
            lines.append(
                f"{DECLARATIONS}: {key}: the description claims whether code reads "
                "the flag; say what it controls (this check tracks readers)"
            )
    return lines


def main(read_keys=read_keys) -> int:
    try:
        declared = json.loads(DECLARATIONS.read_text())
    except (OSError, json.JSONDecodeError) as error:
        print(f"{DECLARATIONS}: {error}")
        return 1
    lines = problems(declared, read_keys(), UNREAD)
    for line in lines:
        print(line)
    return 1 if lines else 0


if __name__ == "__main__":
    sys.exit(main())
