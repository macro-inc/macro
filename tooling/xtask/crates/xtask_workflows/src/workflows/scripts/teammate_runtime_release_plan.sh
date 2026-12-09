# Runs after agent_runtime_pack.sh and agent_runtime_bundle.sh, which the
# step embeds first. Plan the release of the runtime main's tip builds,
# before building it: `teammates_admin --env prod runtime publish` (hosted_runtimes'
# runtime_publish) numbers it, checks main's history and the major's
# template contract, and says `build=false` when the newest release of its
# major.minor has this derivation. The derivation and the contract go on to
# the publish step.
drv=$(nix eval --raw .#macro-agent-runtime.drvPath)
contract=$(runtime_template_contract)
printf 'drv=%s\ncontract=%s\n' "$drv" "$contract" >>"$GITHUB_OUTPUT"
"$CLI_DIR/teammates_admin" --env prod runtime publish --source "$(git rev-parse HEAD)" \
  --drv "$drv" --template-contract "$contract"
