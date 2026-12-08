#!/bin/sh
# macrod's installer moved to crates/ai/teammates/macrod/install/install.sh.
# This copy only forwards there, so the command published before the move
#
#   curl -fsSL https://raw.githubusercontent.com/macro-inc/macro/main/crates/coding_agent_worker/install/install.sh | sh
#
# keeps working. Options pass through unchanged.
set -eu
curl -fsSL https://raw.githubusercontent.com/macro-inc/macro/main/crates/ai/teammates/macrod/install/install.sh | sh -s -- "$@"
