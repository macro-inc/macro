"""Keep feature browser harnesses and E2E specs out of the web source tree.

Check tracked paths, including HTML roots and assets that ast-grep cannot
enforce by path. Ignore generated output, such as the untracked cache WASM.
"""

import re
import subprocess
import sys
from pathlib import Path, PurePosixPath


WEB_SRC = PurePosixPath("apps/web/src")
AST_GREP_RULE = Path("rules/ast-grep/web-no-src-browser-test.yml")
E2E_SPEC = re.compile(r"\.(?:browser|app)\.e2e\.")

# Temporary migration exceptions for existing harnesses, including the
# Lexical fuzz specs. Remove each line when its suite leaves src/, then run
# this script with --sync-ast-grep to refresh the native language rules.
LEGACY_FOLDERS = (
    "apps/web/src/components/app/mobile/browser-test",
    "apps/web/src/components/app/mobile/navigation-browser-test",
    "apps/web/src/components/app/split-layout/browser-test",
    "apps/web/src/components/app/split-layout/focus-browser-test",
    "apps/web/src/components/app/tab-layout/browser-test",
    "apps/web/src/components/list/browser-test",
    "apps/web/src/components/view-shell/browser-test",
    "apps/web/src/features/agent-cards/browser-test",
    "apps/web/src/features/agent-requests/browser-test",
    "apps/web/src/features/agent-screen/browser-test",
    "apps/web/src/features/agent-session-activity/browser-test",
    "apps/web/src/features/agents-view/browser-test",
    "apps/web/src/features/auth/browser-test",
    "apps/web/src/features/block-agent/browser-test",
    "apps/web/src/features/block-ai/browser-test",
    "apps/web/src/features/block-call/browser-test",
    "apps/web/src/features/block-canvas/browser-test",
    "apps/web/src/features/block-database/browser-test",
    "apps/web/src/features/block-email/browser-test",
    "apps/web/src/features/block-fig/browser-test",
    "apps/web/src/features/block-form/browser-test",
    "apps/web/src/features/block-image/browser-test",
    "apps/web/src/features/block-md/browser-test",
    "apps/web/src/features/block-md/comments/browser-test",
    "apps/web/src/features/block-pdf/browser-test",
    "apps/web/src/features/block-pptx/browser-test",
    "apps/web/src/features/block-pr/browser-test",
    "apps/web/src/features/block-psd/browser-test",
    "apps/web/src/features/block-spreadsheet/browser-test",
    "apps/web/src/features/block-video/browser-test",
    "apps/web/src/features/block-write/browser-test",
    "apps/web/src/features/calendar-view/browser-test",
    "apps/web/src/features/calendar/browser-test",
    "apps/web/src/features/call-settings/browser-test",
    "apps/web/src/features/changes/browser-test",
    "apps/web/src/features/channel-notification-stacks/browser-test",
    "apps/web/src/features/channel/Call/chat/browser-test",
    "apps/web/src/features/channel/Call/discussion/browser-test",
    "apps/web/src/features/channel/Channel/browser-test",
    "apps/web/src/features/channel/Input/browser-test",
    "apps/web/src/features/channel/browser-test",
    "apps/web/src/features/channels-view/components/rail/next/browser-test",
    "apps/web/src/features/command/browser-test",
    "apps/web/src/features/command/views/browser-test",
    "apps/web/src/features/connector-import/browser-test",
    "apps/web/src/features/crm/browser-test",
    "apps/web/src/features/database/browser-test",
    "apps/web/src/features/drive-view/browser-test",
    "apps/web/src/features/dynamic-ui/browser-test",
    "apps/web/src/features/email-compose/browser-test",
    "apps/web/src/features/email-message/browser-test",
    "apps/web/src/features/email-view/browser-test",
    "apps/web/src/features/entity/browser-test",
    "apps/web/src/features/import-jobs/browser-test",
    "apps/web/src/features/next-soup/soup-view/filters-bar/search/browser-test",
    "apps/web/src/features/next-soup/soup-view/views/inbox/browser-test",
    "apps/web/src/features/notification-sounds/browser-test",
    "apps/web/src/features/notifications-inbox/browser-test",
    "apps/web/src/features/notifications/browser-test",
    "apps/web/src/features/onboarding/browser-test",
    "apps/web/src/features/passwords/browser-test",
    "apps/web/src/features/projects/browser-test",
    "apps/web/src/features/property/browser-test",
    "apps/web/src/features/property/editors/inline/browser-test",
    "apps/web/src/features/property/tags/browser-test",
    "apps/web/src/features/reminders/browser-test",
    "apps/web/src/features/reviews-view/browser-test",
    "apps/web/src/features/routines/browser-test",
    "apps/web/src/features/runtime-sharing/browser-test",
    "apps/web/src/features/scheduling/browser-test",
    "apps/web/src/features/settings/browser-test",
    "apps/web/src/features/settings/computers/browser-test",
    "apps/web/src/features/sidebar-promotion/browser-test",
    "apps/web/src/features/suggestions/browser-test",
    "apps/web/src/features/tasks-view/browser-test",
    "apps/web/src/features/teammate-sidebar/browser-test",
    "apps/web/src/features/time-tracking/browser-test",
    "apps/web/src/features/universal-input/browser-test",
    "apps/web/src/features/video-tutorials/browser-test",
    "apps/web/src/lib/core/component/Emoji/browser-test",
    "apps/web/src/lib/core/component/FileDownload/browser-test",
    "apps/web/src/lib/core/component/ForwardMessageComposer/browser-test",
    "apps/web/src/lib/core/component/LexicalMarkdown/collaboration/browser-test",
    "apps/web/src/lib/core/component/LexicalMarkdown/component/core/browser-test",
    "apps/web/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test",
    "apps/web/src/lib/core/component/LexicalMarkdown/component/menu/MentionsMenu/browser-test",
    "apps/web/src/lib/core/component/LexicalMarkdown/component/misc/browser-test",
    "apps/web/src/lib/core/component/LexicalMarkdown/directive/browser-test",
    "apps/web/src/lib/core/component/LexicalMarkdown/fuzz",
    "apps/web/src/lib/core/component/Resize/browser-test",
    "apps/web/src/lib/core/email-link/browser-test",
    "apps/web/src/lib/core/internal/browser-test",
    "apps/web/src/lib/core/messages/browser-test",
    "apps/web/src/lib/graphql-cache/worker/browser-test",
    "apps/web/src/lib/i18n/browser-test",
    "apps/web/src/lib/queries/channel/browser-test",
    "apps/web/src/lib/queries/soup/graphql/browser-test",
    "apps/web/src/lib/tauri/browser-test",
    "apps/web/src/lib/urql-solid/browser-test",
)


def ast_grep_rules(folders: tuple[str, ...]) -> str:
    """Render native JS/TS/TSX rules from one list of migration exceptions."""
    if folders:
        # YAML keeps this on one line per rule so migration PRs edit only the
        # source list. A brace glob matches any of the exact directory prefixes.
        globs = [f"{folder}/**" for folder in sorted(folders)]
        excludes = globs[0] if len(globs) == 1 else "{" + ",".join(globs) + "}"
        ignores = f"ignores:\n  - '{excludes}'\n"
    else:
        ignores = ""

    rules = []
    for language in ("js", "ts", "tsx"):
        rules.append(
            f"""id: {language}-no-src-browser-test
language: {language}
severity: error
message: Put browser specs in CI-wired suites under apps/web/tests/ or verify the running app locally. Keep browser harnesses and E2E specs out of apps/web/src/.
files:
  - 'apps/web/src/**/*browser-test*/**'
  - 'apps/web/src/**/*.{{browser,app}}.e2e.*'
rule:
  kind: program
{ignores}"""
        )
    header = "# Generated by python3 checks/checks/python/web_browser_test_layout.py --sync-ast-grep\n"
    return header + "---\n".join(rules)


def tracked_paths() -> list[PurePosixPath]:
    output = subprocess.run(
        ["git", "ls-files", "-z", "--", str(WEB_SRC)],
        capture_output=True,
        check=True,
    ).stdout.decode()
    return [PurePosixPath(path) for path in output.split("\0") if path]


def main() -> int:
    expected_rules = ast_grep_rules(LEGACY_FOLDERS)
    if sys.argv[1:] == ["--sync-ast-grep"]:
        AST_GREP_RULE.write_text(expected_rules)
        return 0

    failed = False
    if not AST_GREP_RULE.is_file() or AST_GREP_RULE.read_text() != expected_rules:
        print(f"{AST_GREP_RULE}: regenerate with {__file__} --sync-ast-grep")
        failed = True

    exceptions = {PurePosixPath(folder) for folder in LEGACY_FOLDERS}

    used = set()
    for path in tracked_paths():
        harnesses = {parent for parent in path.parents if "browser-test" in parent.name}
        if not harnesses and E2E_SPEC.search(path.name):
            harnesses.add(path.parent)

        used.update(harnesses & exceptions)
        if harnesses - exceptions:
            print(f"{path}: put browser suites in apps/web/tests/ and wire them into CI")
            failed = True

    for folder in sorted(exceptions - used):
        print(f"{folder}: stale legacy browser test exception in {__file__}; remove it")
        failed = True
    return int(failed)


if __name__ == "__main__":
    sys.exit(main())
