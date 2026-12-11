set -euo pipefail

if [[ "$SOURCE_CONCLUSION" == cancelled ]]; then
  # Only a tag's desktop run gets here. A newer run for the same tag cancels
  # the one it replaces (the workflow's concurrency group); that one reports.
  # A dispatch building the tag runs on the branch it was started from, so
  # any newer dispatch counts too; Desktop Release Watch still checks the
  # release's installers.
  runs="repos/$GITHUB_REPOSITORY/actions/workflows/$SOURCE_WORKFLOW_ID/runs?per_page=20"
  newer=$({
    gh api "$runs&branch=$SOURCE_REF"
    gh api "$runs&event=workflow_dispatch"
  } | jq -s --argjson id "$SOURCE_RUN_ID" '[.[].workflow_runs[] | select(.id > $id)] | length')
  if [[ "$newer" != 0 ]]; then
    echo "A newer run may have replaced this one"
    exit 0
  fi
fi

failed_jobs=$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$SOURCE_RUN_ID/jobs?per_page=100" --paginate |
  jq -sr --arg workflow "$SOURCE_WORKFLOW" '
    [.[].jobs[]
      | select(
          if $workflow == "Build Desktop on Tag" then
            # Every job matters: the publish jobs attach the installers and
            # promote the update feed. A job that ran out of time is cancelled.
            .conclusion == "failure" or .conclusion == "timed_out" or .conclusion == "cancelled"
          elif $workflow == "Deploy Production Release" then
            # Only the iOS App Store publish is native; its called job is
            # named "<caller job> / <job>".
            (.conclusion == "failure" or .conclusion == "timed_out")
              and (.name | startswith("Publish iOS App Store Version"))
          else
            # The Android and iOS release and publish workflows: every job
            # builds, checks or publishes the app.
            .conclusion == "failure" or .conclusion == "timed_out"
          end
        )
      | .name] | unique | join(", ")
  ')
echo "Failed jobs: ${failed_jobs:-none}"

# A production release may fail in a deploy job without the iOS publish
# failing.
if [[ -z "$failed_jobs" ]]; then
  exit 0
fi

if [[ -z "$MACRO_WEBHOOK_URL" || -z "$MACRO_BOT_TOKEN" ]]; then
  echo 'Configure the Macro Alerts webhook URL and bot token' >&2
  exit 1
fi
run_url="https://github.com/$GITHUB_REPOSITORY/actions/runs/$SOURCE_RUN_ID"
case "$SOURCE_CONCLUSION" in
  cancelled) outcome='was cancelled' ;;
  timed_out) outcome='timed out' ;;
  *) outcome=failed ;;
esac
message="🚨 $SOURCE_WORKFLOW $outcome on $SOURCE_REF. Failed jobs: $failed_jobs."
if [[ "$failed_jobs" == *"QA macOS release app"* ]]; then
  message="$message The macOS release app failed QA, so this version's Mac apps were not promoted to desktop-stable."
fi
message="$message $run_url"
jq -n --arg content "$message" '{content: $content}' |
  curl --fail-with-body --silent --show-error --retry 3 \
    --header 'Content-Type: application/json' \
    --header "x-macro-channel-bot-token: $MACRO_BOT_TOKEN" \
    --data-binary @- "$MACRO_WEBHOOK_URL"
