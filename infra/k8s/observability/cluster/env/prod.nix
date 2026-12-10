# The observability EKS cluster in Ohio. Argo CD syncs main from this path.
{
  nixidy.target = {
    repository = "git@github.com:macro-inc/macro-internal.git";
    branch = "main";
    rootPath = "./infra/k8s/observability/cluster/manifests/prod";
  };

  # The switch: Loki and Tempo on the host's buckets, which hold its history
  # (../aws output `host_buckets`; README "The switch", step 4).
  macro.backends.buckets = {
    loki = "observability-logs-2be9169";
    tempo = "observability-traces-fa2328d";
  };

  macro.cluster = {
    # Argo CD applies every merge to main. Off only while a rollout needs each
    # application synced by hand (README "Bootstrap", "Going back").
    autoSync = true;
    name = "observability";
    region = "us-east-2";
    kubernetesVersion = "1.37.0";
    # The Pulumi observability stack tags its VPC with these and no Name.
    vpcTags = {
      project = "observability";
      environment = "prod";
    };
    secretsManagerSecret = "observability/prod";
  };

  # From ../aws/settings.nix (hosts, edge, existing.alb*) and its outputs.
  macro.edge = {
    # The ALB sends these here from the switch on (README "The switch"); until
    # then reach the edge through `kubectl port-forward` with a Host header.
    grafanaHosts = [ "grafana.macro-internal.com" ];
    otlpHosts = [ "otlp.macro-internal.com" ];
    argocdHosts = [ "argo.macro-internal.com" ];
    # From the switch's step 2: the AWS layer's listener rules use the target
    # groups, so a pod is ready only once the ALB reports it healthy
    # (modules/edge.nix).
    albReadinessGate = true;
    targetGroups = {
      grafana = "obs-k8s-grafana";
      otlp = "obs-k8s-otlp";
      argocd = "obs-k8s-argocd";
    };
    zones = [
      "us-east-2a"
      "us-east-2b"
    ];
    albSourceCidrs = [
      "10.88.0.0/24"
      "10.88.1.0/24"
    ];
    # ../aws settings `privateIngest`: the internal NLB behind the
    # PrivateLink endpoint service. Off until the AWS layer has made its
    # target group: a binding to a missing one holds every new edge pod
    # unready. Flip `enable` in a change of its own after that apply.
    privateIngest = {
      enable = false;
      targetGroup = "obs-k8s-otlp-private";
      sourceCidrs = [
        "10.88.48.0/27"
        "10.88.48.32/27"
      ];
    };
  };

  # ../aws settings `hosts.argocd`, which also makes its DNS record and
  # certificate.
  macro.argocd.hostname = "argo.macro-internal.com";

  macro.grafana = {
    hostname = "grafana.macro-internal.com";
    # Served at `hostname` through the ALB from the switch's step 2 on.
    localTesting = false;
    # Through the ALB: GoAlert stays on the host. Only the GoAlert-only host's
    # nginx lets /api/v2/grafana/ through, so the GoAlert contact points page
    # from the switch's step 8 on (README "Before Grafana runs"); the
    # heartbeat path is open on both.
    goalertUrl = "https://oncall.macro-internal.com";
    # Notifies from the switch's step 6 on; until then only the host's did.
    notify = true;
    alertTopicArn = "arn:aws:sns:us-east-2:569036502058:observability-prod-alerts";
    # The versions the host's nixpkgs ships with Grafana 13.0.9.
    plugins = {
      grafana-lokiexplore-app = "2.0.4";
      grafana-metricsdrilldown-app = "2.0.3";
      grafana-exploretraces-app = "2.0.3";
    };
    database = {
      # ../aws outputs grafana_db_address and grafana_db_secret_arn
      # (`nix run .#tofu -- main output`). Grafana runs 0 replicas while
      # either is null.
      host = "observability-grafana.c7laebw90i5d.us-east-2.rds.amazonaws.com";
      secret = "arn:aws:secretsmanager:us-east-2:569036502058:secret:rds!db-89830474-27c7-4b12-bece-45bf280892da-l6lPOq";
      # The private subnets RDS uses: the host's 2a and the cluster's 2b, 2c.
      cidrs = [
        "10.88.10.0/24"
        "10.88.16.0/20"
        "10.88.32.0/20"
      ];
    };
  };

  # ../aws settings and outputs (README "Forgejo").
  macro.forgejo = {
    hostname = "git.macro-internal.com";
    targetGroup = "obs-k8s-forgejo";
    ssh = {
      hostname = "ssh.git.macro-internal.com";
      targetGroup = "obs-k8s-forgejo-ssh";
      # Its node's tag in the tailnet (`macro.tailscale`), which the policy
      # lets members reach on tcp:22 and the operator's tag owns.
      tailnet.tag = "tag:forgejo";
    };
    # ../aws outputs forgejo_db_address and forgejo_db_secret_arn
    # (`nix run .#tofu -- main output`), as `{ host; secretArn; }`. Forgejo
    # runs 0 replicas, with nothing that needs AWS, while null.
    database = {
      host = "observability-forgejo.c7laebw90i5d.us-east-2.rds.amazonaws.com";
      secretArn = "arn:aws:secretsmanager:us-east-2:569036502058:secret:rds!db-15fe1783-35cf-42c0-9f09-cec4d93e7506-cAIFqn";
    };
  };
  # ../aws settings `tailnet` (README "Tailnet"): the tailnet Forgejo's SSH
  # is on, through the operator's OAuth client in `oauthSecret`.
  macro.tailscale = {
    tailnet = "tail41eab0.ts.net";
    oauthSecret = "observability/k8s/tailscale-operator";
  };
  macro.forgejoRunners.privateCidrs = [
    # The VPC (../aws), the cluster's Service range
    # (`aws eks describe-cluster`: kubernetesNetworkConfig.serviceIpv4Cidr)
    # and link-local.
    "10.88.0.0/16"
    "172.20.0.0/16"
    "169.254.0.0/16"
  ];
}
