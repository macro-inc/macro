# Deploys, as Grafana annotations: the successful deploy jobs CI reports to Loki
# (`{service_name="ci-telemetry"}`, one line per job). "Deploy on Push" deploys
# dev, "Deploy Production Release" prod. Each job is named after a Pulumi stack
# or a worker; `deployed` turns that into the service name spans carry.
#
# `service` and `env` are LogQL-safe strings, usually "$service" and "$env":
# `env` matches either spelling a service uses (dev or development, prod or
# production); `service` is matched exactly, or ".+" for every service.
{ lib }:
let
  jobs = lib.concatStringsSep "|" [
    "Deploy Cloud Storage Services / Deploy .+"
    "Deploy (Sync Service|AI Editing Worker|MCP ChatGPT Worker) / Deploy to Cloudflare"
    "Deploy Web App( / Deploy)?"
  ];
  stacks = "Deploy Cloud Storage Services / Deploy ";
  # The stack whose span service name differs from it.
  deployed = ''{{ if hasPrefix "${stacks}" .job }}{{ $s := trimPrefix "${stacks}" .job }}{{ if eq $s "document-storage-service" }}cloud-storage-service{{ else }}{{ $s }}{{ end }}{{ else }}{{ regexReplaceAll "^Deploy (.+?)( / .*)?$" .job "$1" | lower | replace " " "-" }}{{ end }}'';
  environments = ''{{ if eq .workflow "Deploy Production Release" }}prod production{{ else }}dev development{{ end }}'';
in
rec {
  logql =
    { service, env }:
    lib.concatStringsSep " " [
      ''{service_name="ci-telemetry"} | event="job" | conclusion="success"''
      ''| workflow=~"Deploy on Push|Deploy Production Release" | job=~"${jobs}"''
      "| label_format deployed=`${deployed}`, environments=`${environments}`, sha=`{{ trunc 10 .head_sha }}`"
      ''| deployed=~"${service}" | environments=~".*${env}.*"''
    ];

  annotation =
    { service, env }:
    {
      name = "Deploys";
      enable = true;
      iconColor = "#8F3BB8";
      datasource = {
        type = "loki";
        uid = "loki";
      };
      expr = logql { inherit service env; };
      instant = false;
      titleFormat = "Deploy {{deployed}}";
      textFormat = "{{workflow}}: {{job}} at {{sha}}";
      tagKeys = "deployed";
    };
}
