# Nix derivations the repository keeps in step with its lockfiles. Recipes run
# from the repository root.

set working-directory := '../..'

# Update the fixed-output js node_modules hash after bun.lock changes.
node-modules-hash:
    tooling/scripts/update-node-modules-hash.sh

# Verify the fixed-output js node_modules derivation matches bun.lock.
node-modules-check:
    mj --name check-node-modules-nix-build -- nix build .#js-node-modules --no-link
    mj --name check-node-modules-nix-rebuild -- nix build .#js-node-modules --no-link --rebuild
