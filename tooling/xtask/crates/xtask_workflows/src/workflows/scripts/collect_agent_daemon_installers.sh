set -euo pipefail
# Copy the one-line installers into artifacts/ under their release asset names.
mkdir -p artifacts
cp "$INSTALL_SH" artifacts/macrod-install.sh
cp "$INSTALL_PS1" artifacts/macrod-install.ps1
