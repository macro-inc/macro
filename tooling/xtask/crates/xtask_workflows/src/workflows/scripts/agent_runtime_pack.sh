# The teammate runtime bundle's format: its archive, manifest, template
# contract and release record. The Agent runtime rollout and the Teammate
# runtime release embed this first; `just run_local --computers docker`
# (xtask_local's `teammate_runtime.rs`) runs it to publish the worktree's
# runtime to its LocalStack. The caller defines `tool`, which runs a command
# with zstd and jq on PATH, and `jq`.

# Pack the built runtime in directory $1 into $2/runtime.tar{,.zst} and set
# `digest` to the archive's SHA-256. zstd writes the same bytes for any
# thread count, so -T0 changes only how long it takes.
pack_runtime_bundle() {
  local runtime=$1 out=$2
  tar --hard-dereference --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner \
    -C "$runtime" -cf "$out/runtime.tar" bun.lock template.json node_modules transpiler-cache
  tool zstd -q -T0 -10 "$out/runtime.tar" -o "$out/runtime.tar.zst"
  digest=$(sha256sum "$out/runtime.tar.zst" | cut -d' ' -f1)
}

# Write the manifest of the runtime in directory $1, packed with `digest`,
# as source $2 to file $3.
write_runtime_manifest() {
  local modules="$1/node_modules/@macro-inc"
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -nS --arg version "$2" --arg digest "$digest" \
    --slurpfile teammate "$modules/teammate/package.json" \
    --slurpfile muppet "$modules/muppet/package.json" \
    --slurpfile sdk "$modules/sdk/package.json" \
    --slurpfile observability "$modules/observability/package.json" \
    '{version: $version, digest: $digest, muppetApi: $muppet[0].apiLevel,
      teammateVersion: $teammate[0].version, teammateMuppetApi: $teammate[0].muppetApi,
      muppetVersion: $muppet[0].version, sdkVersion: $sdk[0].version,
      observabilityVersion: $observability[0].version}' >"$3"
}

# Print the checkout's template contract: what agents on the template depend
# on, the starter's dependency fields (the ones the guest updater compares)
# and the teammate's muppetApi.
runtime_template_contract() {
  jq -ncS --slurpfile template packages/starter-agent/package.json \
    --slurpfile teammate packages/teammate/package.json '{
      template: ($template[0] | {dependencies, devDependencies, optionalDependencies,
        peerDependencies, workspaces, overrides}),
      muppetApi: $teammate[0].muppetApi}' | sha256sum | cut -d' ' -f1
}

# Write the release record of version $2 (major $3, from derivation $4 with
# template contract $5) for the bundle whose manifest is file $1, to file $6.
write_release_record() {
  # shellcheck disable=SC2016 # the $names are jq's, not the shell's
  jq -S --arg version "$2" --argjson major "$3" --arg drvPath "$4" \
    --arg contract "$5" '{
      version: $version, sourceSha: .version, digest: .digest,
      muppetApi: .muppetApi, major: $major, drvPath: $drvPath,
      templateContract: $contract,
      packages: {teammate: .teammateVersion, muppet: .muppetVersion,
        sdk: .sdkVersion, observability: .observabilityVersion}
    }' "$1" >"$6"
}
