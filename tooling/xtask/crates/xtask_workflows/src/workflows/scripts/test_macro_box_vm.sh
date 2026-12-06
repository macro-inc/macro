# Build every check in $CHECKS with KVM (the NixOS tests' VMs need it; without
# it QEMU would emulate and time out), and name the ones that failed.
set -uo pipefail
[ -e /dev/kvm ] || { echo "::error::this runner has no /dev/kvm"; exit 1; }
features="$(nix config show system-features) kvm"
failed=()
for check in $CHECKS; do
  start=$SECONDS
  if nix build --no-link --print-build-logs --option system-features "$features" "$check"; then
    echo "passed: $check ($((SECONDS - start))s)"
  else
    echo "::error::$check failed ($((SECONDS - start))s)"
    failed+=("$check")
  fi
done
[ ${#failed[@]} -eq 0 ] || { echo "failed: ${failed[*]}"; exit 1; }
