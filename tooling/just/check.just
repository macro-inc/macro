# Single local quality gate: format + lint + code rules, scoped to files you
# changed vs origin/main (merge-base, plus uncommitted and untracked work) so
# the output is exactly what is wrong with YOUR changes — legacy findings in
# untouched files never appear. Findings print as file:line with the rule id;
# ast-grep rule ids map to docs/development/style-guide.md (its `severity: error` rules fail
# the run, warnings/hints only print). oxlint enforces FE-12, FE-13
# (typescript/no-floating-promises, --type-aware on apps/web), and FE-78
# (vitest/* test rules on *.test.ts(x)).
#
#   just check        fast: rustfmt + cargo shear + biome + oxlint + proto + ast-grep + checks/ + PII   (~seconds)
#   just check full   also runs tsc + clippy in parallel with the fast checks
#
# Override the diff base with CHECK_BASE=<ref> (useful in shallow clones,
# where no origin/main merge-base exists and the scope silently narrows to
# uncommitted work only).
check *ARGS:
    #!/usr/bin/env bash
    set -uo pipefail
    cd {{ justfile_directory() }}

    base="${CHECK_BASE:-$(git merge-base HEAD origin/main 2>/dev/null || true)}"
    if [ -z "$base" ]; then
      echo "note: no merge-base with origin/main (shallow clone?); checking uncommitted changes only."
      echo "      Set CHECK_BASE=<ref> to widen."
    fi
    # A file moved without edits (R100) is not a change: renaming a directory
    # must not surface the legacy findings of every file in it.
    changed_since() { git diff -M --name-status "$1" | awk -F'\t' '$1 != "R100" { print $NF }'; }
    touched=$({ [ -n "$base" ] && changed_since "$base"; \
                changed_since HEAD; \
                git ls-files --others --exclude-standard; } | sort -u)
    # Deleted paths still count as a change (the repository rules can catch a
    # stale reference), but the per-file tools only see files that exist.
    if [ -z "$touched" ]; then echo "no changed files — nothing to check"; exit 0; fi
    changed=$(while IFS= read -r f; do [ -f "$f" ] && printf '%s\n' "$f"; done <<<"$touched")

    rs=$(grep -E '^(crates|services|tooling)/.*\.rs$' <<<"$changed" || true)
    manifests=$(grep -E '(^|/)Cargo\.toml$' <<<"$changed" || true)
    proto=$(grep -E '\.proto$' <<<"$changed" | grep -Ev '^crates/comms/whatsapp/(whatsmeow_proto|whatsmeow_signal)/proto/' || true)
    proto_config=$(grep -E '^(buf\.yaml|checks/proto_check\.py)$' <<<"$changed" || true)
    # Match the SDK and collaboration Biome configs: preserve generator output verbatim.
    js=$(grep -E '^(apps/(web|marketing)|packages|services/(analytics_proxy_service|ai_editing_service|lexical_service|websocket_service))/.*\.(ts|tsx)$' <<<"$changed" | grep -Ev '^packages/(sdk/generated|collaboration/src/sync-service/generated)/' || true)
    sg=$(grep -E '^(apps|crates|packages|services|tooling)/.*\.(rs|ts|tsx|plist)$' <<<"$changed" || true)

    fail=0
    # Run the independent whole-repository checks alongside the per-file tools.
    # Buffer each job's diagnostics and wait for every exit status, even on failure.
    logs=$(mktemp -d) || exit 1
    trap 'rm -rf "$logs"' EXIT
    jobs=()
    # Give each background job a process group so cancellation also stops
    # its children. SIGKILL bypasses shell traps, so a hard timeout must
    # target the whole process tree.
    stop_checks() {
      local job
      for job in "${jobs[@]}"; do
        kill -TERM -- "-${job%:*}" 2>/dev/null || true
      done
      exit "$1"
    }
    trap 'stop_checks 130' INT
    trap 'stop_checks 143' TERM
    trap 'stop_checks 129' HUP
    set -m
    if [ -n "$rs" ]; then
      echo "── cargo fmt (root workspace)"
      (cargo fmt --check || { echo "   fix: cargo fmt"; exit 1; }) >"$logs/fmt" 2>&1 &
      jobs+=("$!:fmt")
    fi
    if [ -n "$rs$manifests" ]; then
      echo "── cargo shear (unused dependencies)"
      (cargo shear || { echo "   fix: cargo shear --fix, or list a side-effect dependency in [package.metadata.cargo-shear] ignored"; exit 1; }) >"$logs/shear" 2>&1 &
      jobs+=("$!:shear")
    fi
    echo "── repository rules (checks/, whole repo)"
    python3 checks/run.py >"$logs/rules" 2>&1 &
    jobs+=("$!:rules")
    if [ "{{ ARGS }}" = "full" ]; then
      if [ -n "$js" ]; then
        echo "── tsc (apps/web)"
        mj --name check-tsc-web --cpus 8 --mem 16G --io 1 --placement any -- bun run check >"$logs/tsc" 2>&1 &
        jobs+=("$!:tsc")
      fi
      if [ -n "$rs" ]; then
        echo "── clippy (root workspace)"
        (RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods" \
            RUSTDOCFLAGS=-Dwarnings SQLX_OFFLINE=true mj --name check-clippy-workspace --cpus 32 --mem 64G --io 2 --placement any -- cargo clippy --workspace --all-features \
            --exclude sync_service && \
         RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods" \
            RUSTDOCFLAGS=-Dwarnings SQLX_OFFLINE=true mj --name check-clippy-sync-service --cpus 16 --mem 32G --io 1 --placement any -- cargo clippy -p sync_service -- \
            -A clippy::unnecessary_map_or -A clippy::collapsible_if) >"$logs/clippy" 2>&1 &
        jobs+=("$!:clippy")
      fi
    fi
    set +m
    if [ -n "$js" ]; then
      # The SDK has its own Biome config and version. Running its files from
      # apps/web applies web formatting rules that contradict the SDK's formatter.
      # Absolute paths preserve literal path characters across both roots.
      js_paths=()
      web_paths=()
      sdk_paths=()
      while IFS= read -r f; do
        js_paths+=("$PWD/$f")
        if [[ "$f" == packages/sdk/* ]]; then
          sdk_paths+=("$PWD/$f")
        else
          web_paths+=("$PWD/$f")
        fi
      done <<<"$js"
      echo "── biome (changed JS/TS format + lint, same flags as CI)"
      if [ "${#web_paths[@]}" -gt 0 ]; then
        (\cd apps/web && bunx --bun @biomejs/biome ci --colors=off --no-errors-on-unmatched \
            --error-on-warnings "${web_paths[@]}") \
          || { echo "   fix: bun run fix, then re-check"; fail=1; }
      fi
      if [ "${#sdk_paths[@]}" -gt 0 ]; then
        if [ ! -x packages/sdk/node_modules/.bin/biome ]; then
          echo "   install SDK tooling: (\cd packages/sdk && bun install --frozen-lockfile)"
          fail=1
        else
          (\cd packages/sdk && ./node_modules/.bin/biome ci --colors=off --no-errors-on-unmatched \
              --error-on-warnings "${sdk_paths[@]}") \
            || { echo "   fix: (\cd packages/sdk && bun run format && bun run lint), then re-check"; fail=1; }
        fi
      fi
      # Only apps/web is linted --type-aware: tsgolint rejects apps/marketing's
      # tsconfig.
      ox_web_paths=()
      ox_other_paths=()
      while IFS= read -r f; do
        if [[ "$f" == apps/web/* ]]; then
          ox_web_paths+=("$PWD/$f")
        else
          ox_other_paths+=("$PWD/$f")
        fi
      done <<<"$js"
      # A generated-client-only web diff can be entirely ignored by oxlint.
      echo "── oxlint (docs/development/style-guide.md FE-12, FE-13, FE-78)"
      if [ "${#ox_web_paths[@]}" -gt 0 ]; then
        (\cd apps/web && ../../node_modules/.bin/oxlint --type-aware --no-error-on-unmatched-pattern "${ox_web_paths[@]}") \
          || { echo "   fix: resolve reported oxlint errors (FE-13 floating promises or FE-78 vitest rules)"; fail=1; }
      fi
      if [ "${#ox_other_paths[@]}" -gt 0 ]; then
        (\cd apps/web && ../../node_modules/.bin/oxlint --no-error-on-unmatched-pattern "${ox_other_paths[@]}") || fail=1
      fi
    fi
    if grep -qx 'static_assets/schema.graphql' <<<"$changed"; then
      echo "── GraphQL schema compatibility (docs/guides/add-graphql-field.md step 8)"
      cargo x graphql-schema-compat --base "${base:-origin/main}" || fail=1
    fi
    if [ -n "$proto_config" ]; then
      echo "── proto (buf build + format + lint, whole repo)"
      python3 checks/proto_check.py || fail=1
    elif [ -n "$proto" ]; then
      echo "── proto (buf build + format + lint, changed .proto roots)"
      proto_paths=()
      while IFS= read -r f; do
        proto_paths+=("$f")
      done <<<"$proto"
      python3 checks/proto_check.py "${proto_paths[@]}" || fail=1
    fi
    if [ -n "$sg" ]; then
      echo "── ast-grep code rules (rule ids map to docs/development/style-guide.md)"
      bunx --yes @ast-grep/cli@0.44.1 scan --report-style=short $sg || fail=1
    fi
    echo "── PII scan (added lines vs merge-base)"
    python3 tooling/pii/scan.py --changed --skip-gitleaks || fail=1
    if grep -q '^tooling/pii/' <<<"$changed"; then
      echo "── PII scanner tests"
      ( \cd tooling/pii && python3 -m unittest test_scan.py ) || fail=1
    fi
    for index in "${!jobs[@]}"; do
      job=${jobs[$index]}
      echo "── collecting ${job#*:} results"
      if ! wait "${job%:*}"; then
        echo "   ${job#*:} failed"
        fail=1
      fi
      unset 'jobs[index]'
      cat "$logs/${job#*:}"
    done

    echo
    if [ "$fail" -ne 0 ]; then echo "FAIL"; exit 1; fi
    echo "OK"

#   just pr-privacy                                  commits since origin/main
#   PR_TITLE="fix(x): ..." just pr-privacy body.md   plus the PR title and body
#
# The same script CI's PR Privacy Check runs; the rule is the Privacy section
# of .agents/skills/git/SKILL.md.
# Scan branch commits (and a PR title and body) for personal or support details.
pr-privacy BODY="":
    @cd {{ justfile_directory() }} && PR_BODY_FILE="{{ BODY }}" \
      bash tooling/xtask/crates/xtask_workflows/src/workflows/scripts/pr_privacy_check.sh

# Validate all non-vendored .proto files with buf (schema build + format + lint).
proto-check *ARGS:
    @cd {{ justfile_directory() }} && python3 checks/proto_check.py {{ ARGS }}

# Format all non-vendored .proto files in place with buf.
proto-fmt *ARGS:
    @cd {{ justfile_directory() }} && python3 checks/proto_check.py --fix {{ ARGS }}
