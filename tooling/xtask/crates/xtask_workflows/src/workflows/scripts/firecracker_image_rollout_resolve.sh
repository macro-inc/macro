# What this run rolls out: a dispatch's inputs, or for the scheduled dev run
# the workflow's own main commit as today's image, `macro-box/<UTC date>n`.
set -euo pipefail

if [ "$EVENT_NAME" = schedule ]; then
  environment=dev
  source_sha=$GITHUB_SHA
  image_version="macro-box/$(date -u +%Y-%m-%d)n"
else
  environment=$INPUT_ENVIRONMENT
  source_sha=$INPUT_SOURCE_SHA
  image_version=$INPUT_IMAGE_VERSION
fi

{
  echo "environment=$environment"
  echo "source_sha=$source_sha"
  echo "image_version=$image_version"
} >>"$GITHUB_OUTPUT"
