# Runs after agent_runtime_pack.sh and agent_runtime_bundle.sh, which the
# step embeds first. Build the runtime and hand the bundle to `teammates_admin
# runtime publish`, which publishes it unless the newest release has the same
# archive, and creates its release record once. DRV and CONTRACT come from
# the plan step.
SOURCE_SHA=$(git rev-parse HEAD)
build_runtime_bundle
mv "$work/runtime.tar" "$work/runtime.tar.zst" "$ARTIFACT_DIR/"
"$CLI_DIR/teammates_admin" --env prod runtime publish --source "$SOURCE_SHA" \
  --drv "$DRV" --template-contract "$CONTRACT" --bundle "$ARTIFACT_DIR" --yes
