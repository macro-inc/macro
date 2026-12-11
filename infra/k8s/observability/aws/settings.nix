# Every value the AWS layer is built from. Names here are part of the contract
# with infra/k8s/observability/cluster (service accounts, ports, bucket names):
# change both sides together.
rec {
  region = "us-east-2";
  accountId = "569036502058";
  # The egress address of the agent host that runs this cluster's rollouts:
  # it reaches the API endpoint and Git over SSH.
  agentHostCidr = "34.23.82.86/32";
  # The account of the regional EKS add-on image registry
  # (602401143452.dkr.ecr.<region>.amazonaws.com), the only ECR registry the
  # `ci` nodes may pull from.
  eksAddonRegistryAccount = "602401143452";

  # Applied to every resource through the provider's default_tags. Not
  # `project = observability`: the Pulumi stack's resources carry that tag and
  # are looked up by it.
  tags = {
    project = "observability-k8s";
    environment = "prod";
    managed-by = "opentofu";
  };

  # Load balancer logs (modules/lb-logs.nix): one private bucket, expired
  # after `expireDays`. The SSH NLB has only a TCP listener, for which AWS
  # writes no access logs, so its network interfaces get VPC flow logs here
  # instead. ALB access logs can go to the same bucket (`alb/` prefix): the
  # ALB is the Pulumi stack's.
  lbLogs = {
    bucket = "macro-observability-k8s-lb-logs";
    expireDays = 90;
    # Elastic Load Balancing's account in us-east-2, which writes ALB access
    # logs there (AWS's ELB access log docs, per region).
    elbAccount = "033677994240";
  };

  state = {
    bucket = "macro-observability-k8s-tofu-state";
    mainKey = "main/terraform.tfstate";
    bootstrapKey = "bootstrap/terraform.tfstate";
  };

  # Owned by the Pulumi `observability` stack (infra/stacks/observability).
  # Read only, never imported or changed.
  existing = {
    tags = {
      project = "observability";
      environment = "prod";
    };
    privateSubnetCidr = "10.88.10.0/24"; # us-east-2a, shared with the host
    # The ALB's subnets: it is enabled only in 2a and 2b, and its traffic and
    # health checks to pods come from these addresses.
    albZones = [
      "us-east-2a"
      "us-east-2b"
    ];
    albSubnetCidrs = [
      "10.88.0.0/24"
      "10.88.1.0/24"
    ];
    zone = "macro-internal.com";
    alarmTopic = "observability-prod-alerts";
    secret = "observability/prod";
    # The host's Loki and Tempo buckets. Pulumi names them with a random
    # suffix, so they are found by these prefixes among the stack's tagged
    # buckets (modules/existing.nix).
    bucketPrefixes = {
      logs = "observability-logs-";
      traces = "observability-traces-";
    };
  };

  # New private subnets; with the existing 2a subnet the cluster spans 3 AZs.
  privateSubnets = {
    b = "10.88.16.0/20";
    c = "10.88.32.0/20";
  };

  cluster = {
    name = "observability";
    # Newest version in EKS standard support; check before apply (README).
    version = "1.37";
    # The operators' egress addresses that reach the public API endpoint
    # (`var.public_access_cidrs` defaults to these; README "Cluster access").
    publicAccessCidrs = [
      "34.24.216.82/32"
      agentHostCidr
    ];
    # Managed node groups by name. To change the instance type, add a group,
    # apply, drain the old group's nodes, then remove it and apply again:
    # changing a group's type in place replaces the group, and every node
    # with it, at once.
    # Six spread over three zones: two in each, so a replica pinned to its
    # zone's volume can move to the other node there, and room for the memory
    # prod's busiest minute (57,500 spans a second) needs. With three, one
    # ran out of memory at 45,000 (the cluster's README).
    # A group with `autoscaled` is sized by the cluster's cluster-autoscaler
    # between `min` and `max` instead of `count`: it finds the group by the
    # tag `macro.com/cluster-autoscaler = <autoscaled>` on its Auto Scaling
    # group, and scales from zero by the node-template tags made from
    # `labels` and `taints` (modules/eks.nix). Optional per group: `amiType`
    # and `diskGiB` (default `nodes`), `labels`, `taints`, and `role = "ci"`
    # for the minimal node role (no SSM).
    nodeGroups = {
      observability-xlarge = {
        instanceType = "m7g.xlarge";
        count = 6;
      };
      # Forgejo Actions runners (`forgejo`): only runner pods tolerate the
      # taint. One node stays warm (its runner slots keep the job image,
      # test images and Cargo caches: ../cluster README "Node caches"); the
      # autoscaler adds one per pending job batch and removes extras after
      # 15 idle minutes. The disk holds those caches (wiped above 70%).
      ci = {
        instanceType = "m7a.2xlarge";
        amiType = "AL2023_x86_64_STANDARD";
        diskGiB = 200;
        role = "ci";
        autoscaled = "ci";
        min = 1;
        # Two runner pods a node: a 16-job CI run starts at once.
        max = 8;
        labels."macro.com/pool" = "ci";
        taints = [
          {
            key = "ci";
            value = "true";
            effect = "NO_SCHEDULE";
          }
        ];
      };
    };
    nodes = {
      amiType = "AL2023_ARM_64_STANDARD";
      diskGiB = 40;
    };
    # Control-plane log groups are kept this long.
    logRetentionDays = 30;
    # The one cluster admin: an IAM role whose only AWS permission is reading
    # the cluster, mapped to cluster admin. Who may assume it is an IAM tag on their IAM
    # user, `<adminTag> = admin` (people, MFA required) or `automation`
    # (agents and scripts, no MFA). Tagging an identity is the grant, so no
    # person is named here.
    adminRole = "observability-eks-admin";
    adminTag = "observability-eks";
  };

  # Pod Identity: namespace -> service account -> what its role may do.
  # The roles' policies are in modules/pod-identity.nix.
  serviceAccounts = {
    loki = {
      namespace = "observability";
      name = "loki";
    };
    tempo = {
      namespace = "observability";
      name = "tempo";
    };
    mimir = {
      namespace = "observability";
      name = "mimir";
    };
    grafana = {
      namespace = "observability";
      name = "grafana";
    };
    cloudwatchMetrics = {
      namespace = "observability";
      name = "cloudwatch-metrics";
    };
    externalSecrets = {
      namespace = "external-secrets";
      name = "external-secrets";
    };
    loadBalancerController = {
      namespace = "kube-system";
      name = "aws-load-balancer-controller";
    };
    ebsCsi = {
      namespace = "kube-system";
      name = "ebs-csi-controller-sa";
    };
    forgejo = {
      namespace = "forgejo";
      name = "forgejo";
    };
    clusterAutoscaler = {
      namespace = "kube-system";
      name = "cluster-autoscaler";
    };
  };

  # One new bucket per backend, used while the cluster is tested. At the switch
  # (README "The switch") Loki and Tempo move to the host's buckets below,
  # which keeps their history; Mimir keeps its own and gets the host's
  # Prometheus history uploaded. Two Loki or Tempo compactors on one bucket
  # delete each other's blocks, so the host's must be stopped first.
  buckets = {
    loki = "macro-observability-k8s-loki";
    tempo = "macro-observability-k8s-tempo";
    mimir = "macro-observability-k8s-mimir";
  };

  # Secrets External Secrets may read besides the RDS-managed Grafana password:
  # the host's bundle and any cluster-only secret under this prefix (such as
  # Argo CD's repository deploy key).
  clusterSecretPrefix = "observability/k8s/";

  # The CloudWatch Logs groups Grafana may run Logs Insights queries on, for
  # alert rules on logs that reach only CloudWatch Logs (modules/pod-identity.nix).
  grafanaLogGroups = {
    region = "us-east-1";
    # notification_retention_handler's (a Lambda), dev and prod.
    names = [
      "/aws/lambda/notification_retention_handler-dev"
      "/aws/lambda/notification_retention_handler-prod"
    ];
  };

  grafanaDb = {
    identifier = "observability-grafana";
    # db.t4g.micro (1 GiB): over the 168 hours to 2026-11-30 11:00 UTC its
    # hourly minimum FreeableMemory was 126–175 MiB and its hourly maximum
    # SwapUsage 30–33 MiB, with CPU at most 10% and 16 connections; Grafana
    # keeps state there for about 900 alert instances. 2 GiB here.
    instanceClass = "db.t4g.small";
    engineVersion = "17";
    storageGiB = 20;
    name = "grafana";
    username = "grafana";
    # RDS rotates its managed password every 7 days by default, and Grafana
    # loses new connections until it reads the new one. Once a year instead:
    # the first Sunday of January, the hour after the database's maintenance
    # window (UTC). cron, not rate(): AWS documents that changing a rate()
    # schedule can still run the previously scheduled rotation.
    passwordRotation = {
      schedule = "cron(0 5 ? 1 SUN#1 *)";
      window = "1h";
    };
  };

  # The ALB forwards to the edge nginx pods (IP targets) on this port; the
  # cluster's TargetGroupBinding and edge Service must use the same.
  # The ALB sends nothing to a target in a zone it isn't enabled in, so the edge
  # pods must run only in `existing.albZones` (node affinity), never in 2c.
  edge = {
    port = 8080;
    healthPath = "/healthz";
  };

  # The hostnames the cluster serves through the ALB. Grafana and OTLP came
  # over at the switch; their DNS records and certificate are the Pulumi
  # stack's and don't change. A host with `own = true` is new here: this layer
  # makes its DNS record and its certificate on the listener (modules/edge.nix).
  hosts = {
    grafana = {
      hostname = "grafana.macro-internal.com";
      targetGroup = "obs-k8s-grafana";
      priority = 10;
    };
    otlp = {
      hostname = "otlp.macro-internal.com";
      targetGroup = "obs-k8s-otlp";
      priority = 11;
    };
    # Argo CD's UI and API, behind Google sign-in (../cluster/README.md
    # "Argo CD").
    argocd = {
      hostname = "argo.macro-internal.com";
      targetGroup = "obs-k8s-argocd";
      priority = 12;
      own = true;
    };
    # Forgejo (`forgejo`): the ALB sends straight to its pods on its own
    # port, not through the edge, so `port` and `healthPath` override `edge`.
    forgejo = {
      inherit (forgejo) hostname port healthPath;
      targetGroup = "obs-k8s-forgejo";
      priority = 13;
      own = true;
      # Its target-group alarms only once Forgejo serves (`forgejo.serving`).
      alarms = forgejo.serving;
    };
  };

  # The private path into OTLP ingest for senders in other AWS accounts
  # (modules/private-ingest.nix): an internal Network Load Balancer with a TLS
  # listener (the stack's certificate, which covers `hosts.otlp.hostname`) in
  # front of the edge nginx pods, offered as a PrivateLink endpoint service.
  # Only `allowedPrincipals` may connect, from `supportedRegions`
  # (cross-region PrivateLink) besides this one, and their connections are
  # accepted automatically.
  # Senders still authenticate with the OTLP bearer token at Alloy; the edge
  # serves the same routes as through the ALB.
  privateIngest = {
    name = "obs-k8s-otlp-private";
    targetGroup = "obs-k8s-otlp-private";
    inherit (hosts.otlp) hostname;
    # The load balancer's own subnets, one per edge zone (`existing.albZones`):
    # NetworkPolicy admits the edge port from these addresses only, so they
    # hold nothing else. Free in the VPC's 10.88.0.0/16 after privateSubnets.
    subnets = {
      a = "10.88.48.0/27";
      b = "10.88.48.32/27";
    };
    # The connector service's account (Macro Connect).
    allowedPrincipals = [ "arn:aws:iam::978285923813:root" ];
    supportedRegions = [ "us-east-1" ];
    sslPolicy = "ELBSecurityPolicy-TLS13-1-2-2021-06";
  };

  # The switch (README "The switch"). True adds a listener rule per host and
  # the target-group alarms. The Pulumi stack's rule (priority 1) still wins
  # until it drops these hostnames, so applying this alone moves no traffic.
  switched = true;

  # The host copies its Prometheus blocks straight into Mimir's bucket: once
  # with one old block while the cluster is tested, then everything at the
  # switch (../cluster/README.md). `enable` lets the host's role list and
  # write `prefix` there, nothing else; turn it off once the copy is done.
  mimirBackfill = {
    enable = false;
    # Mimir's `blocks_storage.storage_prefix`, then the tenant (`anonymous`
    # with multitenancy off). Change it with ../cluster's
    # modules/backends/mimir.nix.
    prefix = "blocks/anonymous/";
  };

  alarms.target5xxPer5Min = 25;

  # CloudWatch Logs to Loki (modules/firehose.nix): an Amazon Data Firehose
  # stream in production's region that log groups' subscription filters send to.
  # It posts batches to the edge (../cluster, modules/ingest-firehose.alloy)
  # with the OTLP token as its access key, read from `secret`, whose value is
  # set by hand (README "Secrets"). Delivery that fails for `retrySeconds`
  # goes to `failedBucket`, kept `failedDays`.
  firehose = {
    region = "us-east-1";
    stream = "observability-cloudwatch-logs";
    secret = "observability/firehose-access-key";
    failedBucket = "macro-observability-k8s-firehose-failed";
    failedDays = 14;
    url = "https://${hosts.otlp.hostname}/awsfirehose/api/v1/push";
    # Posts at least every minute, as Datadog's stream does. 1 MiB of records
    # is about 1 MiB gzipped on the wire, far under the edge's 8 MiB.
    bufferMiB = 1;
    bufferSeconds = 60;
    retrySeconds = 300;
    errorLogDays = 14;
  };

  # Forgejo, the git forge for private repositories, and its Actions runners
  # (../cluster: namespaces `forgejo` and `forgejo-runners`). This layer makes
  # its database, bucket, secrets, ALB route (`hosts.forgejo`), the `ci` node
  # group (`cluster.nodeGroups.ci`) and the backup of its repository volume.
  forgejo = {
    hostname = "git.macro-internal.com";
    # Forgejo's HTTP port, on the container and its Service; the ALB's
    # target group and the cluster's TargetGroupBinding use the same.
    port = 3000;
    healthPath = "/api/healthz";
    # False until Forgejo runs and its target is healthy (README "Forgejo"):
    # until then its "no healthy target" alarm would page from the first apply.
    serving = true;

    # Git over SSH (modules/forgejo-ssh.nix): Forgejo's built-in SSH server
    # (key auth only) behind its own internet-facing Network Load Balancer,
    # since the ALB speaks only HTTP(S). Its own hostname, as `hostname`
    # points at the ALB: clone URLs read `git@<ssh.hostname>:<owner>/<repo>.git`.
    ssh = {
      hostname = "ssh.git.macro-internal.com";
      name = "obs-k8s-forgejo-ssh";
      targetGroup = "obs-k8s-forgejo-ssh";
      # The container's SSH_LISTEN_PORT (rootless image: not root, so not 22).
      port = 2222;
      # Only the agent host, which pushes and pulls over SSH; people use
      # HTTPS. The NLB's traffic is in VPC flow logs (`lbLogs`).
      sourceCidrs = [ agentHostCidr ];
      # The tailnet address of Forgejo's SSH node (`tailnet`): once set,
      # `hostname` resolves to it instead of the NLB. The operator keeps the
      # node's key in a Secret, so it survives restarts; a node made anew
      # (its Service or that Secret deleted) gets a new one, to set here.
      # Admin console > Machines > forgejo-ssh, or `tailscale ip forgejo-ssh`.
      tailnetAddress = null;
    };

    db = {
      identifier = "observability-forgejo";
      instanceClass = "db.t4g.micro";
      engineVersion = "17";
      storageGiB = 20;
      name = "forgejo";
      username = "forgejo";
      backupDays = 14;
      # As Grafana's: Forgejo reads its password at start, so rotate once a
      # year (the first Sunday of January, after the maintenance window), not
      # every 7 days.
      passwordRotation = grafanaDb.passwordRotation;
    };

    # Repository archives, LFS, attachments, packages and Actions artifacts
    # (Forgejo's MinIO storage type against S3, credentials by Pod Identity).
    # Versioned; a deleted or overwritten object is kept `noncurrentDays`.
    bucket = "macro-forgejo";
    noncurrentDays = 30;

    # Secrets Manager secrets this layer creates empty; each value is set by
    # hand (README "Forgejo"), and External Secrets reads everything under
    # `secretPrefix`.
    secretPrefix = "forgejo/";
    secrets = [
      "secret-key"
      "internal-token"
      "jwt-secret"
      "lfs-jwt-secret"
      "google-oauth"
      "admin-password"
      "metrics-token"
      "runner-secret"
      "keda-token"
      # The runners' Namespace token (../cluster, backend "namespace").
      "nsc-token"
    ];

    # Macro's Forgejo image (modules/forgejo-image.nix), built from the fork
    # github.com/<image.github.repository> (its MACRO.md) by GitHub Actions,
    # which pushes it here; the nodes pull it with their ECR read policy.
    # Tags are immutable and the deploy pins a digest, so the newest
    # `keepImages` multi-arch images stay for rollback, and each one's
    # platform images (tagged `<tag>-<platform>`) `platformMargin` releases
    # longer (modules/forgejo-image.nix).
    image = {
      repository = "forgejo";
      keepImages = 30;
      platforms = [
        "amd64"
        "arm64"
      ];
      platformMargin = 10;
      untaggedDays = 14;
      # The role the fork's workflow assumes through the account's GitHub
      # OIDC provider: only from these refs, and it may push only here.
      github = {
        repository = "macro-inc/forgejo";
        # The repository's OIDC `sub` prefix. It uses GitHub's immutable
        # subject (owner and repository by name@id; `gh api
        # repos/<repository>/actions/oidc/customization/sub`), so a renamed or
        # recreated repository of the same name can't assume the role.
        subPrefix = "repo:macro-inc@65687018/forgejo@1490888088";
        refs = [
          "refs/heads/macro"
          "refs/tags/v*-macro.*"
        ];
        role = "forgejo-image-push";
      };
    };

    # AWS Backup of the repository volume: the gp3 StorageClass is shared,
    # so it is chosen by the tag the EBS CSI driver puts on every volume it
    # provisions, the PVC's namespace.
    backup = {
      vault = "observability-forgejo";
      # Daily at 06:00 UTC, after the database's backup window.
      schedule = "cron(0 6 * * ? *)";
      keepDays = 35;
      volumeTag = {
        key = "kubernetes.io/created-for/pvc/namespace";
        value = "forgejo";
      };
    };
  };

  # The tailnet Git over SSH to Forgejo goes over (Tailscale; README
  # "Tailnet"). The Tailscale operator in the cluster (../cluster,
  # modules/tailscale.nix, `macro.tailscale`) signs in to it with an OAuth
  # client kept in `operatorSecret`, made empty here and filled by hand; the
  # client decides the tailnet. For now an operator's own tailnet, whose
  # policy is edited by hand; Macro's own tailnet replaces it (README
  # "Moving to another tailnet"), with its policy as code in
  # tailnet/policy.hujson (`nix run .#tailnet-policy`).
  tailnet = {
    # The tailnet's DNS name (MagicDNS suffix), for the docs and checks.
    name = "tail41eab0.ts.net";
    operatorSecret = "${clusterSecretPrefix}tailscale-operator";
    # Whether `policy.hujson` is this tailnet's policy.
    policyAsCode = false;
  };

  # ECS task stops to Loki (modules/ecs-events.nix): the log group in
  # production's region that EventBridge writes stopped tasks' events to.
  ecsEvents = {
    logGroup = "/aws/events/ecs-task-stopped";
    retentionDays = 14;
  };
}
