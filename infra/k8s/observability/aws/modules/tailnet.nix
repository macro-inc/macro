# The tailnet (`settings.tailnet`, README "Tailnet"): the secret the
# Tailscale operator's OAuth client goes in. Metadata only, as Forgejo's
# (modules/forgejo.nix): its value is set by hand, and External Secrets
# reads it under `clusterSecretPrefix` (modules/pod-identity.nix). The DNS
# record for Forgejo's SSH node is in modules/forgejo-ssh.nix; the tailnet's
# policy is tailnet/policy.hujson.
{ settings, ... }:
{
  resource.aws_secretsmanager_secret.tailscale_operator = {
    name = settings.tailnet.operatorSecret;
    description = "Tailscale operator OAuth client, set by hand (infra/k8s/observability/aws README)";
  };
}
