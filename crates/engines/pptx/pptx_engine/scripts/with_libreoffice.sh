#!/usr/bin/env bash
# Runs a command with the pinned reference LibreOffice (24.2.7.2, the version
# baseline.json is scored against) and poppler first on PATH.
#
# LD_LIBRARY_PATH is unset: the Nix dev shell puts a newer glib on it, and
# soffice.bin then fails to load (`GLIBC_ABI_GNU2_TLS not found`) on every deck.
set -euo pipefail
NIXPKGS="github:NixOS/nixpkgs/d98abf5cf5914e5e4e9d57205e3af55ca90ffc1d"
OUTS=$(nix build --no-link --print-out-paths "$NIXPKGS#libreoffice" "$NIXPKGS#poppler_utils")
LIBREOFFICE=$(grep -- '-libreoffice-' <<<"$OUTS")
POPPLER=$(grep -- '-poppler-utils-' <<<"$OUTS")
export PATH="$LIBREOFFICE/bin:$POPPLER/bin:$PATH"
unset LD_LIBRARY_PATH
exec "$@"
