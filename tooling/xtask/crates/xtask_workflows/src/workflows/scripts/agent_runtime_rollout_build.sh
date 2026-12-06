
# Runs after agent_runtime_pack.sh and agent_runtime_bundle.sh, which the
# step embeds first.
[[ $ENVIRONMENT =~ ^(dev|prod)$ && $(git rev-parse HEAD) == "$SOURCE_SHA" ]]
build_runtime_bundle
publish_runtime_bundle
