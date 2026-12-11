#!/bin/sh
# macrod's installer moved to crates/ai/macrod/install/install.sh and is
# published on each release. This copy only forwards there, so the command
# published before the move
#
#   curl -fsSL https://raw.githubusercontent.com/macro-inc/macro/main/crates/coding_agent_worker/install/install.sh | sh
#
# keeps working. Options pass through unchanged.
set -eu
curl -fsSL https://github.com/macro-inc/macro/releases/latest/download/macrod-install.sh | sh -s -- "$@"
