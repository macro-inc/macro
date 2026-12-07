set -euo pipefail
# The store before the image build, so the push afterwards sends only what
# this job built.
nix path-info --all | sort >"$RUNNER_TEMP/store-before"
