# Deploys services/transcription_service (the working directory) to the LiveKit Cloud
# agent of $DEPLOY_ENVIRONMENT. LiveKit Cloud builds the image and rolls it out.
set -euo pipefail

case "$DEPLOY_ENVIRONMENT" in
  dev | prod) ;;
  *)
    echo "Unknown environment '$DEPLOY_ENVIRONMENT': expected dev or prod" >&2
    exit 1
    ;;
esac

# The project credentials are in the cloud-storage-service Doppler config,
# which Doppler syncs to Secrets Manager for the ECS services.
secret_id="/doppler-sync/cloud-storage-service/$DEPLOY_ENVIRONMENT/doppler"
config=$(aws secretsmanager get-secret-value --region us-east-1 --secret-id "$secret_id" --query SecretString --output text)
LIVEKIT_URL=$(jq -r '.LIVEKIT_SERVER_URL // empty' <<<"$config")
LIVEKIT_API_KEY=$(jq -r '.LIVEKIT_API_KEY // empty' <<<"$config")
LIVEKIT_API_SECRET=$(jq -r '.LIVEKIT_API_SECRET // empty' <<<"$config")
unset config
for name in LIVEKIT_URL LIVEKIT_API_KEY LIVEKIT_API_SECRET; do
  if [ -z "${!name}" ]; then
    echo "$secret_id has no ${name/LIVEKIT_URL/LIVEKIT_SERVER_URL}" >&2
    exit 1
  fi
done
echo "::add-mask::$LIVEKIT_API_KEY"
echo "::add-mask::$LIVEKIT_API_SECRET"
export LIVEKIT_URL LIVEKIT_API_KEY LIVEKIT_API_SECRET

# livekit.toml names the project and agent. lk refuses credentials whose URL is
# another project's, so a dev/prod mix-up fails here instead of deploying.
cp "livekit.$DEPLOY_ENVIRONMENT.toml" livekit.toml
lk agent deploy --yes
