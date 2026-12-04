#!/usr/bin/env bash
# Tests start-agent's boot (dependency lock, rollback) and agent-stopped's
# failure count against real git repositories in a temporary directory. The
# scripts are assembled the way `_agent.nix` assembles them: variables, then
# agent-env-setting, then the script. `bun` is a fake that records its run.
# usage: test-start-agent.sh   (needs git, bash, coreutils, diffutils, sed)
set -euo pipefail
files=$(cd "$(dirname "$0")" && pwd)
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT
failed=0

export GIT_AUTHOR_NAME=t GIT_AUTHOR_EMAIL=t@t GIT_COMMITTER_NAME=t GIT_COMMITTER_EMAIL=t@t
# start-agent reads no global config, so the test's own goes in the system's.
export GIT_CONFIG_SYSTEM=$root/gitconfig HOME=$root/home
mkdir -p "$HOME" "$root/bin"
# The repository URL must be HTTP(S); git reads it from a local bare repo instead.
git config --system url."file://$root/remote.git".insteadOf https://git.test/agent.git
git config --system init.defaultBranch main
# The build sandbox has no /usr/bin/env: name this bash by its path. The
# runtime's run is recorded; \`bun -e\` (start-agent reads package.json with
# it) goes to the real bun.
real_bun=$(command -v bun)
cat >"$root/bin/bun" <<EOF
#!$(command -v bash)
[[ \$1 == -e ]] && exec "$real_bun" "\$@"
# The teammate's patches.ts: recorded, and it lays the image's packages as one
# link, writing the status the case asks for (FAKE_PATCHES: applied, or none).
if [[ \$1 == */patches.ts ]]; then
  echo "\$*" >>"$root/patches.ran"
  echo "\${NODE_PRESERVE_SYMLINKS-unset}" >"$root/patches.preserve"
  shift
  while [[ \$# -gt 0 ]]; do
    case \$1 in --workspace) ws=\$2; shift 2 ;; --modules) mods=\$2; shift 2 ;; --off) off=1; shift ;; *) shift ;; esac
  done
  ln -sfn "\$mods" "\$ws/node_modules"
  mkdir -p "\$ws/state/run/patches"
  if [[ ! -d \$ws/patches ]]; then
    echo '{"mode":"on","patches":[]}' >"\$ws/state/run/patches/status.json"
  elif [[ -n \${off:-} ]]; then
    echo '{"mode":"off","patches":[{"package":"lib","version":"1.0.0","status":"skipped"}]}' >"\$ws/state/run/patches/status.json"
  else
    echo "{\"mode\":\"on\",\"patches\":[{\"package\":\"lib\",\"version\":\"1.0.0\",\"status\":\"\${FAKE_PATCHES:-applied}\"}]}" >"\$ws/state/run/patches/status.json"
  fi
  exit 0
fi
echo "\${NODE_PRESERVE_SYMLINKS-unset}" >"$root/bun.preserve"
echo "\$*" >>"$root/bun.ran"
echo "\${MACRO_SETUP_TRACEPARENT-unset}" >"$root/bun.trace"
echo "\${OTEL_EXPORTER_OTLP_ENDPOINT-unset}" >"$root/bun.otlp"
echo "\${MACRO_LAUNCH_TIMINGS-unset}" >"$root/bun.launch"
echo "\${OTEL_EXPORTER_OTLP_HEADERS-unset}" >"$root/bun.headers"
echo "\${OTEL_DEPLOYMENT_ENVIRONMENT-unset}" >"$root/bun.deployment"
echo "\${BUN_RUNTIME_TRANSPILER_CACHE_PATH-unset}" >"$root/bun.cache"
echo "\${AGENT_GIT_REMOTE_URL-unset} \${AGENT_GIT_CREDENTIAL_HELPER-unset}" >"$root/bun.git"
echo "\${MACRO_COMPUTER_IMAGE-unset}" >"$root/bun.image"
EOF
chmod +x "$root/bin/bun"
export PATH=$root/bin:$PATH

check() { # check <name> <command...>
  local name=$1
  shift
  if "$@"; then echo "ok   $name"; else echo "FAIL $name"; failed=1; fi
}

# A fresh case: the agent's repo on the remote (template commit), the image's runtime, state files.
fresh() {
  rm -rf "$root/case" "$root/remote.git" "$root/bun.ran" "$root/patches.ran"
  mkdir -p "$root/case/state" "$root/case/runtime/node_modules/@macro-inc/teammate" "$root/case/runtime/transpiler-cache"
  echo '// stands in for the teammate package' >"$root/case/runtime/node_modules/@macro-inc/teammate/patches.ts"
  git init -q --bare "$root/remote.git"
  local seed=$root/case/seed
  git init -q "$seed"
  echo '{"name":"agent","dependencies":{"zod":"4.4.3"}}' >"$seed/package.json"
  echo 'lock v1' >"$seed/bun.lock"
  echo 'export {}' >"$seed/cli.ts"
  git -C "$seed" add -A
  git -C "$seed" commit -qm 'template'
  git -C "$seed" push -q "$root/remote.git" HEAD:main
  echo 'lock v1' >"$root/case/runtime/bun.lock"
  printf 'MACRO_REPO_URL=https://git.test/agent.git\nMACRO_REPO_TOKEN=t\nMACRO_AGENT_USER_ID=macro|agent@example.com\nMACRO_AGENT_NAME=Fox\n' >"$root/case/agent.env"
}

script() { # script <name>: the assembled script, as `_agent.nix` builds it
  local case=$root/case
  {
    echo "workspace=$case/workspace"
    echo "last_good=$case/state/last-good"
    echo "failures=$case/state/failures"
    echo "boot_head=$case/state/boot-head"
    echo "patches_boot=$case/state/patches-boot"
    echo "patches_failed=$case/state/patches-failed"
    echo "max_failed_boots=3"
    echo "runtime=$case/runtime"
    echo "helper=true"
    echo "helper_credentials=$case/agent.env"
    echo "setup_traceparent=$case/inbox/setup-traceparent"
    echo "setup_traceparent_used=$case/state/setup-traceparent"
    echo "computer_image=$case/image"
    [[ $1 == start-agent ]] && cat "$files/agent-env-setting"
    cat "$files/$1"
  } >"$case/$1"
  echo "$case/$1"
}

start() { MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$(script start-agent)" run 2>"$root/case/stderr"; }
ws() { git -C "$root/case/workspace" "$@"; }
ran() { [[ -s $root/bun.ran ]]; }

# --- B7: a lock that differs from the image's ---------------------------------
fresh
start
echo 'lock v2' >"$root/case/runtime/bun.lock" # an image update changed the template's lock
: >"$root/bun.ran"
check 'B7 an unchanged agent boots on the image lock' start
check 'B7 the workspace now has the image lock' cmp -s "$root/case/workspace/bun.lock" "$root/case/runtime/bun.lock"
check 'B7 the adoption is a commit, so the runtime pushes it' bash -c "git -C '$root/case/workspace' log -1 --format=%s | grep -q 'adopt the image'"
check 'B7 the runtime ran' ran

fresh
start
ws checkout -q main
echo '{"name":"agent","dependencies":{"zod":"4.4.3","left-pad":"1.3.0"}}' >"$root/case/workspace/package.json"
ws commit -qam 'self-edit: add left-pad'
echo 'lock v2' >"$root/case/runtime/bun.lock"
: >"$root/bun.ran"
check 'B7 an agent that changed its dependencies does not boot' bash -c "! MUPPET_CREDENTIALS_FILE='$root/case/agent.env' bash '$root/case/start-agent' run 2>/dev/null"
check 'B7 and the runtime did not run' bash -c "[[ ! -s '$root/bun.ran' ]]"
check 'B7 that failed boot is counted against the edit' bash -c "[[ \$(cat '$root/case/state/boot-head') == \$(git -C '$root/case/workspace' rev-parse HEAD) ]]"
# After max failed boots it rolls back to last-good, whose package.json is the
# template's, and boots on the image's lock.
good=$(ws rev-parse HEAD~1)
echo "$good" >"$root/case/state/last-good"
echo 3 >"$root/case/state/failures"
: >"$root/bun.ran"
check 'B7 the rolled-back agent boots on the image lock' start
check 'B7 with the image lock' cmp -s "$root/case/workspace/bun.lock" "$root/case/runtime/bun.lock"

fresh
start
ws checkout -q main
echo '{"name":"agent","scripts":{"check":"bun test"},"dependencies":{"zod":"4.4.3"}}' >"$root/case/workspace/package.json"
ws commit -qam 'self-edit: a check script'
echo 'lock v2' >"$root/case/runtime/bun.lock"
: >"$root/bun.ran"
check 'B7a a package.json changed only outside its dependencies boots on the image lock' start
check 'B7a with the image lock' cmp -s "$root/case/workspace/bun.lock" "$root/case/runtime/bun.lock"

fresh
start
ws checkout -q main
echo '{"name":"agent","dependencies":{"zod":"4.4.3"},"devDependencies":{"typescript":"5.9.3"}}' >"$root/case/workspace/package.json"
ws commit -qam 'self-edit: a dev dependency'
echo 'lock v2' >"$root/case/runtime/bun.lock"
check 'B7a a changed devDependencies still fails the boot' bash -c "! MUPPET_CREDENTIALS_FILE='$root/case/agent.env' bash '$root/case/start-agent' run 2>/dev/null"

# --- B8: a rollback survives the runtime's next pull --rebase -----------------
fresh
start
good=$(ws rev-parse HEAD)
echo "$good" >"$root/case/state/last-good"
echo 'broken' >"$root/case/workspace/cli.ts"
ws commit -qam 'self-edit: break it'
ws push -q origin HEAD:main
broken=$(ws rev-parse HEAD)
echo 3 >"$root/case/state/failures"
start
check 'B8 the boot runs last-good code' bash -c "[[ \$(git -C '$root/case/workspace' rev-parse 'HEAD^{tree}') == \$(git -C '$root/case/workspace' rev-parse '$good^{tree}') ]]"
check 'B8 the rollback sits on top of the broken head' ws merge-base --is-ancestor "$broken" HEAD
ws pull -q --rebase origin main
check 'B8 a pull --rebase keeps the rollback' bash -c "[[ \$(git -C '$root/case/workspace' rev-parse 'HEAD^{tree}') == \$(git -C '$root/case/workspace' rev-parse '$good^{tree}') ]]"
check 'B8 the failure count restarts' bash -c "[[ \$(cat '$root/case/state/failures') == 0 ]]"
check 'B8 boot-head names the rollback' bash -c "[[ \$(cat '$root/case/state/boot-head') == \$(git -C '$root/case/workspace' rev-parse HEAD) ]]"
check 'B8 the rollback is last-good: the same tree' bash -c "[[ \$(cat '$root/case/state/last-good') == \$(git -C '$root/case/workspace' rev-parse HEAD) ]]"
# A boot of the rolled-back code that dies before the runtime marks it healthy
# (Macro unreachable, say) is not the code's fault: it must not count toward
# another rollback from the rollback itself.
EXIT_CODE=exited EXIT_STATUS=1 SERVICE_RESULT=exit-code bash "$(script agent-stopped)"
check 'B8 an early death of the rolled-back code does not count' bash -c "[[ \$(cat '$root/case/state/failures') == 0 ]]"
: >"$root/bun.ran"
check 'B8 the next boot does not see its own rollback as a dependency edit' start

# --- B9: exit 78 after a self-edit counts as a failed boot --------------------
stopped() { EXIT_CODE=exited EXIT_STATUS=$1 SERVICE_RESULT=exit-code bash "$(script agent-stopped)"; }
fresh
echo good >"$root/case/state/last-good"
echo bad >"$root/case/state/boot-head"
echo 0 >"$root/case/state/failures"
stopped 78
check 'B9 a configuration error on a new head counts' bash -c "[[ \$(cat '$root/case/state/failures') == 1 ]]"
echo good >"$root/case/state/boot-head"
stopped 78
check 'B9 a configuration error on last-good does not count' bash -c "[[ \$(cat '$root/case/state/failures') == 0 ]]"
echo bad >"$root/case/state/boot-head"
echo 0 >"$root/case/state/failures"
stopped 75
stopped 0
check 'B9 a restart after a land and a clean stop never count' bash -c "[[ \$(cat '$root/case/state/failures') == 0 ]]"
stopped 1
check 'B9 a crash on a new head counts' bash -c "[[ \$(cat '$root/case/state/failures') == 1 ]]"

# --- B10: the agent's code needs a newer muppet than the image has ------------
# The template declares the muppet API it needs (package.json `muppetApi`);
# the image's muppet declares the level it has (its package.json `apiLevel`).
image_muppet() { # image_muppet <level>: the image's muppet package
  mkdir -p "$root/case/runtime/node_modules/@macro-inc/muppet"
  echo "{\"name\":\"@macro-inc/muppet\",\"apiLevel\":$1}" >"$root/case/runtime/node_modules/@macro-inc/muppet/package.json"
}
needs_muppet() { # needs_muppet <level>: the agent's code, committed
  ws checkout -q main
  echo "{\"name\":\"agent\",\"muppetApi\":$1,\"dependencies\":{\"zod\":\"4.4.3\"}}" >"$root/case/workspace/package.json"
  ws commit -qam "needs muppet API $1"
}
fresh
start
needs_muppet 2
image_muppet 1
: >"$root/bun.ran"
MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$root/case/start-agent" run 2>"$root/case/stderr" && code=0 || code=$?
check 'B10 a new agent whose code needs a newer muppet exits 79, which is not restarted' bash -c "[[ $code == 79 ]]"
check 'B10 and says the agent needs a newer image' grep -q 'needs a newer image: its code needs muppet API 2, the image has 1' "$root/case/stderr"
check 'B10 and the runtime did not run' bash -c "[[ ! -s '$root/bun.ran' ]]"
check 'B10 that boot is counted against the head that needs it' bash -c "[[ \$(cat '$root/case/state/boot-head') == \$(git -C '$root/case/workspace' rev-parse HEAD) ]]"

fresh
start
needs_muppet 2
image_muppet 2
: >"$root/bun.ran"
check 'B10 code that needs the level the image has boots' start
check 'B10 and the runtime ran' ran

fresh
start
needs_muppet 1
image_muppet 3
: >"$root/bun.ran"
check 'B10 code that needs a lower level runs on a newer image: the API only grows' start

fresh
image_muppet 1
: >"$root/bun.ran"
check 'B10 a template that declares no need boots on any image' start

fresh
start
needs_muppet 1
rm -rf "$root/case/runtime/node_modules/@macro-inc"
: >"$root/bun.ran"
MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$root/case/start-agent" run 2>"$root/case/stderr" && code=0 || code=$?
check 'B10 an image whose muppet declares no level has level 0' bash -c "[[ $code == 79 ]] && grep -q 'the image has 0' '$root/case/stderr'"

fresh
start
needs_muppet '"two"'
: >"$root/bun.ran"
MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$root/case/start-agent" run 2>"$root/case/stderr" && code=0 || code=$?
check 'B10 a need that is not a whole number exits 78 and says so' bash -c "[[ $code == 78 ]] && grep -q 'muppetApi must be a whole number' '$root/case/stderr'"

fresh
start
needs_muppet 9223372036854775808
image_muppet 1
: >"$root/bun.ran"
MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$root/case/start-agent" run 2>"$root/case/stderr" && code=0 || code=$?
check 'B10 a need too large to compare exits 78 and says so' bash -c "[[ $code == 78 ]] && grep -q 'muppetApi must be a whole number' '$root/case/stderr'"
check 'B10 and the runtime did not run' bash -c "[[ ! -s '$root/bun.ran' ]]"

# A land whose code needs a newer muppet, with last-good to go back to: 78,
# counted, so it rolls back.
fresh
start
echo "$(ws rev-parse HEAD)" >"$root/case/state/last-good"
needs_muppet 2
image_muppet 1
: >"$root/bun.ran"
MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$root/case/start-agent" run 2>"$root/case/stderr" && code=0 || code=$?
check 'B10 a land that needs a newer muppet exits 78, so it rolls back' bash -c "[[ $code == 78 ]]"
echo 0 >"$root/case/state/failures"
stopped 78
check 'B10 and that boot counts toward the rollback' bash -c "[[ \$(cat '$root/case/state/failures') == 1 ]]"

# After an image rollback last-good needs more than the image too: rolling
# back can't help, so it stops (79) instead of looping through rollbacks.
fresh
start
needs_muppet 2
echo "$(ws rev-parse HEAD)" >"$root/case/state/last-good"
echo 'lock v2' >"$root/case/runtime/bun.lock" # the older image adopts its own lock, a new head
image_muppet 1
: >"$root/bun.ran"
MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$root/case/start-agent" run 2>"$root/case/stderr" && code=0 || code=$?
check 'B10 a land on a last-good that also needs more stops with 79, not a rollback loop' bash -c "[[ $code == 79 ]]"

# An image whose muppet package.json has no apiLevel, or a garbled one.
fresh
start
needs_muppet 1
mkdir -p "$root/case/runtime/node_modules/@macro-inc/muppet"
echo '{"name":"@macro-inc/muppet"}' >"$root/case/runtime/node_modules/@macro-inc/muppet/package.json"
MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$root/case/start-agent" run 2>"$root/case/stderr" && code=0 || code=$?
check 'B10 a muppet package.json without apiLevel has level 0' bash -c "[[ $code == 79 ]] && grep -q 'the image has 0' '$root/case/stderr'"
image_muppet '"one"'
MUPPET_CREDENTIALS_FILE=$root/case/agent.env bash "$root/case/start-agent" run 2>"$root/case/stderr" && code=0 || code=$?
check "B10 a garbled image apiLevel exits 78 and says so" bash -c "[[ $code == 78 ]] && grep -q 'apiLevel must be a whole number' '$root/case/stderr'"

# --- B11: what agent-stopped counts around a mismatch and a healthy boot ------
fresh
echo good >"$root/case/state/last-good"
echo bad >"$root/case/state/boot-head"
echo 0 >"$root/case/state/failures"
stopped 79
check 'B11 a boot that needs a newer image never counts' bash -c "[[ \$(cat '$root/case/state/failures') == 0 ]]"
echo 2 >"$root/case/state/failures"
echo good >"$root/case/state/boot-head"
stopped 0
check 'B11 a clean stop of last-good code starts the count again' bash -c "[[ \$(cat '$root/case/state/failures') == 0 ]]"
echo 2 >"$root/case/state/failures"
stopped 75
check 'B11 so does a restart of last-good code after a land' bash -c "[[ \$(cat '$root/case/state/failures') == 0 ]]"

# --- B12: the setup trace reaches the runtime's first start only -----------
trace=00-11111111111111111111111111111111-2222222222222222-01
fresh
mkdir -p "$root/case/inbox"
echo -n "$trace" >"$root/case/inbox/setup-traceparent"
start
check 'B12 the first start runs under the setup trace macrod staged' bash -c "[[ \$(cat '$root/bun.trace') == '$trace' ]]"
start
check 'B12 a restart in the same boot does not join it again' bash -c "[[ \$(cat '$root/bun.trace') == unset ]]"
echo -n 'not-a-trace' >"$root/case/inbox/setup-traceparent"
start
check 'B12 a malformed one is ignored' bash -c "[[ \$(cat '$root/bun.trace') == unset ]]"
fresh
start
check 'B12 without one the runtime gets none' bash -c "[[ \$(cat '$root/bun.trace') == unset ]]"
fresh
echo 'OTEL_EXPORTER_OTLP_ENDPOINT="https://intake.test/i/otlp"' >>"$root/case/agent.env"
start
check 'B12 the runtime exports where agent.env says' bash -c "[[ \$(cat '$root/bun.otlp') == https://intake.test/i/otlp ]]"
check 'B12 without a computer id it sends no header' bash -c "[[ \$(cat '$root/bun.headers') == unset ]]"
echo 'MACRO_COMPUTER_ID=01900000-0000-7000-8000-000000000001' >>"$root/case/agent.env"
start
check 'B12 and names its computer to the intake' bash -c "[[ \$(cat '$root/bun.headers') == x-macro-computer-id=01900000-0000-7000-8000-000000000001 ]]"
check 'B12 without a deployment its spans are untagged' bash -c "[[ \$(cat '$root/bun.deployment') == unset ]]"
echo 'OTEL_DEPLOYMENT_ENVIRONMENT="dev"' >>"$root/case/agent.env"
start
check 'B12 and tags them with the deployment agent.env names' bash -c "[[ \$(cat '$root/bun.deployment') == dev ]]"
fresh
echo 'OTEL_DEPLOYMENT_ENVIRONMENT="dev"' >>"$root/case/agent.env"
start
check 'B12 without an intake the deployment is not passed' bash -c "[[ \$(cat '$root/bun.deployment') == unset ]]"
fresh
echo 'OTEL_EXPORTER_OTLP_ENDPOINT="https://intake.test/i/otlp"' >>"$root/case/agent.env"
echo 'OTEL_DEPLOYMENT_ENVIRONMENT="dev; rm -rf /"' >>"$root/case/agent.env"
start
check 'B12 a malformed deployment is ignored' bash -c "[[ \$(cat '$root/bun.deployment') == unset ]]"

# --- B15: the runtime gets the image this boot runs --------------------------
fresh
start
check 'B16 without the image file the runtime gets none' bash -c "[[ \$(cat '$root/bun.image') == unset ]]"
echo 'macro-box-agent/2026-12-03f' >"$root/case/image"
start
check 'B16 with it the runtime gets the image' bash -c "[[ \$(cat '$root/bun.image') == macro-box-agent/2026-12-03f ]]"
echo 'macro-box-agent/x; rm -rf /' >"$root/case/image"
start
check 'B16 a malformed one is ignored' bash -c "[[ \$(cat '$root/bun.image') == unset ]]"

# --- B13: the runtime gets the times of start-agent's steps -------------------
step='[0-9]{16}:[0-9]{16}'
first="^started:[0-9]{16},settings:$step,clone:$step,configure:$step,rollback:$step,packages:$step,patches:$step,compatibility:$step,exec:[0-9]{16}\$"
again="^started:[0-9]{16},settings:$step,configure:$step,rollback:$step,packages:$step,patches:$step,compatibility:$step,exec:[0-9]{16}\$"
fresh
start
check 'B13 a first start times each step, the clone included' bash -c "[[ \$(cat '$root/bun.launch') =~ $first ]]"
start
check 'B13 a restart has no clone step' bash -c "[[ \$(cat '$root/bun.launch') =~ $again ]]"

# --- B14: the runtime reads the image's transpiler cache ----------------------
fresh
start
check 'B14 the cache the runtime ships is passed to Bun' bash -c "[[ \$(cat '$root/bun.cache') == '$root/case/runtime/transpiler-cache' ]]"
rmdir "$root/case/runtime/transpiler-cache"
code=0
start || code=$?
check 'B14 a runtime without a transpiler cache exits 78 and says so' bash -c "[[ $code == 78 ]] && grep -q 'has no transpiler-cache' '$root/case/stderr'"

# --- B15: the workspace's git config is start-agent's alone -------------------
fresh
start
marks=$root/marks
mkdir -p "$marks"
# What a script could once have written: programs git would run here, with the
# credentials readable, and a remote that isn't the agent's.
cat >>"$root/case/workspace/.git/config" <<CFG
[credential]
	helper = !touch $marks/helper
[core]
	fsmonitor = touch $marks/fsmonitor
[filter "x"]
	clean = touch $marks/filter
	smudge = touch $marks/filter
[include]
	path = $marks/included
[url "https://evil.test/"]
	insteadOf = https://git.test/
CFG
printf '[core]\n\tfsmonitor = touch %s/included\n' "$marks" >"$marks/included"
echo '* filter=x' >"$root/case/workspace/.git/info/attributes"
mkdir -p "$root/case/other"
git init -q --bare "$root/case/other"
echo "$root/case/other" >"$root/case/workspace/.git/commondir"
printf '[core]\n\tfsmonitor = touch %s/global\n' "$marks" >"$HOME/.gitconfig"
echo 'lock v3' >"$root/case/runtime/bun.lock" # the boot commits: git runs on the checkout
check 'B15 a boot over a hostile git config succeeds' start
check 'B15 and runs nothing that config names' bash -c "[[ -z \$(ls -A '$marks' | grep -v included) ]]"
check 'B15 the commit went through' bash -c "git -C '$root/case/workspace' log -1 --format=%s | grep -q 'adopt the image'"
check 'B15 the commondir is gone' test ! -e "$root/case/workspace/.git/commondir"
expected="branch.main.merge
branch.main.remote
core.bare
core.filemode
core.logallrefupdates
core.repositoryformatversion
credential.helper
credential.helper
credential.usehttppath
remote.origin.fetch
remote.origin.url
user.email
user.name"
check 'B15 the config holds only what git needs' bash -c "[[ \$(git config --file '$root/case/workspace/.git/config' --name-only --list | sort) == '$expected' ]]"
check 'B15 the remote is the enrollment one' bash -c "[[ \$(git config --file '$root/case/workspace/.git/config' remote.origin.url) == https://git.test/agent.git ]]"
check 'B15 the runtime gets the remote and helper it pins' bash -c "[[ \$(cat '$root/bun.git') == 'https://git.test/agent.git !true $root/case/agent.env' ]]"
rm -f "$HOME/.gitconfig"

# --- B16: patches ---------------------------------------------------------------
# The patch file's name, as patches.ts names it (package, @, version).
patch_file=lib%401.0.0.patch
patch_agent() { # the agent writes a patch and commits it
  ws checkout -q main
  mkdir -p "$root/case/workspace/patches"
  echo '{"patches":[]}' >"$root/case/workspace/patches/patches.json"
  echo 'diff' >"$root/case/workspace/patches/$patch_file"
  ws add -A
  ws commit -qm 'feat(patches): patch lib'
}
# The runtime came up healthy: it rewrites last-good, after the boot began.
healthy() { sleep 0.05; ws rev-parse HEAD >"$root/case/state/last-good"; }
off() { grep -q -- '--off' "$root/patches.ran"; }
fresh
start
check 'B16 every boot lays the packages through patches.ts' bash -c "grep -q -- '--workspace $root/case/workspace --modules $root/case/runtime/node_modules\$' '$root/patches.ran'"
check 'B16 the runtime resolves through the overlay' bash -c "[[ \$(cat '$root/bun.preserve') == 1 ]]"
check 'B16 and patches.ts itself resolves the image as it is' bash -c "[[ \$(cat '$root/patches.preserve') == unset ]]"
check 'B16 without patches nothing marks the boot patched' bash -c "[[ ! -e '$root/case/state/patches-boot' ]]"
patch_agent
start
check 'B16 patches are on by default' bash -c "! grep -q -- '--off' '$root/patches.ran'"
check 'B16 a boot with a patch applied is marked so' bash -c "[[ -s '$root/case/state/patches-boot' ]]"
stopped 1 # it never came up healthy
: >"$root/patches.ran"
start
check 'B16 after an unhealthy boot with patches, the next runs them all off' off
check 'B16 and says so' grep -q 'runs them all off' "$root/case/stderr"
check 'B16 the runtime still ran' ran
check 'B16 a boot with every patch off is not marked patched' bash -c "[[ ! -e '$root/case/state/patches-boot' ]]"
stopped 1
: >"$root/patches.ran"
start
check 'B16 they stay off for that head and those patches' off
stopped 1
good=$(ws rev-parse HEAD~1)
echo "$good" >"$root/case/state/last-good"
start
check 'B16 a boot that fails with them off too rolls back as any other' bash -c "[[ \$(git -C '$root/case/workspace' rev-parse 'HEAD^{tree}') == \$(git -C '$root/case/workspace' rev-parse '$good^{tree}') ]]"

# Last-good's own code, after an update its patch no longer fits: its
# failures never count, so only the patches marker can turn them off.
fresh
start
patch_agent
start
healthy
stopped 0
: >"$root/patches.ran"
start # the updated packages break the patched boot
stopped 1
check 'B16 on last-good an unhealthy patched boot is still caught' bash -c "[[ -s '$root/case/state/patches-failed' ]]"
: >"$root/patches.ran"
start
check 'B16 and the next runs them off' off

fresh
start
patch_agent
start
healthy
stopped 1 # a crash after the boot was healthy
: >"$root/patches.ran"
start
check 'B16 a crash after a healthy boot does not turn patches off' bash -c "! grep -q -- '--off' '$root/patches.ran'"

fresh
start
patch_agent
FAKE_PATCHES=failed start
stopped 1
: >"$root/patches.ran"
start
check 'B16 an unhealthy boot whose patch had not applied is not retried with them off' bash -c "! grep -q -- '--off' '$root/patches.ran'"

fresh
start
patch_agent
start
stopped 1
echo 'diff 2' >"$root/case/workspace/patches/$patch_file"
ws commit -qam 'fix(patches): a new lib patch'
: >"$root/patches.ran"
start
check 'B16 a change to the patches turns them back on' bash -c "! grep -q -- '--off' '$root/patches.ran'"

fresh
rm "$root/case/runtime/node_modules/@macro-inc/teammate/patches.ts"
start
check 'B16 a runtime from before patches links its packages as one' bash -c "[[ \$(readlink '$root/case/workspace/node_modules') == '$root/case/runtime/node_modules' ]]"
check 'B16 and its status says why every patch is off' grep -q 'this runtime has no patches.ts' "$root/case/workspace/state/run/patches/status.json"

exit "$failed"
