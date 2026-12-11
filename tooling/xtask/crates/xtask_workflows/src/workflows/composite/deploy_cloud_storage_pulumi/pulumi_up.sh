set -uo pipefail
# `pulumi up` for macro-inc/$ENVIRONMENT, run from the stack's directory.
# The image builds run on a shared Namespace BuildKit builder, which now and
# then drops a build mid-flight ("failed to receive status: rpc error: code =
# NotFound desc = no such job", "DeadlineExceeded"). Such a failure says
# nothing about the code, so it gets one more attempt; any other failure
# fails the deploy at once. `pulumi up` is idempotent: a second attempt only
# finishes what the first left undone.
pulumi stack select --create "macro-inc/$ENVIRONMENT" --non-interactive || exit 1
builder_flake='docker-build:index:Image.*error: .*(rpc error: code = (NotFound|Unavailable|Canceled|DeadlineExceeded)|DeadlineExceeded|context deadline exceeded|connection reset by peer|unexpected EOF)'
for attempt in 1 2; do
  log="$RUNNER_TEMP/pulumi-up-$attempt.log"
  if pulumi up --yes --skip-preview --non-interactive --stack "macro-inc/$ENVIRONMENT" 2>&1 | tee "$log"; then
    exit 0
  fi
  if [[ $attempt -eq 1 ]] && grep -qE "$builder_flake" "$log"; then
    echo "::warning::pulumi up failed on a transient Docker builder error; retrying once"
    continue
  fi
  exit 1
done
