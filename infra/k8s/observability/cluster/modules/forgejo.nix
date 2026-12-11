# Forgejo, Macro's own git forge with Forgejo Actions, at
# `macro.forgejo.hostname`: one replica in its own `forgejo` namespace and
# application, behind the existing ALB like the edge (TargetGroupBinding, IP
# targets, only in the ALB's zones), on its own RDS Postgres. The AWS layer
# (../aws/) makes the database, the bucket, the `forgejo/*` secrets, the
# target group, the listener rule, DNS and the certificate; the runners and
# KEDA are in modules/forgejo-runners/.
#
# - Repositories live on a 50 GiB gp3 volume (one zone, so one replica,
#   replaced rather than rolled). Everything else Forgejo stores (LFS,
#   attachments, avatars, packages, Actions logs and artifacts) goes to the
#   S3 bucket `macro-forgejo` through its S3 ("minio") client, with the Pod
#   Identity credentials of the service account `forgejo` (no access key:
#   minio-go's IAM provider reads AWS_CONTAINER_CREDENTIALS_FULL_URI and
#   AWS_CONTAINER_AUTHORIZATION_TOKEN_FILE, which the Pod Identity agent's
#   webhook sets; minio-go v7.1.0 in Forgejo v17.0.2).
# - Queue, cache and indexer are Forgejo's built-in ones on that volume;
#   sessions are in the database. No Valkey.
# - Sign-in is Google only, for accounts in macro.com: an OAuth source the
#   chart creates at startup with the required claim `hd = macro.com`, and
#   accounts made on first sign-in. Passwords work nowhere: not in the web UI
#   and not as HTTP basic auth. The API and git over HTTPS take access tokens
#   (and OAuth2 tokens of applications users register); the break-glass admin
#   `forgejo-admin` uses the CLI in the pod (README "Forgejo").
# - Git over SSH (`ssh`): Forgejo's built-in SSH server on `ssh.port`, keys
#   users add in their settings, host keys generated once on the volume.
#   Today through its own Network Load Balancer, open only to the agent
#   host. After the tailnet cut-over (`ssh.tailnet.enable`), over a tailnet:
#   the Tailscale operator (tailscale.nix) puts the SSH Service on it as the
#   node `ssh.tailnet.hostname`, and `ssh.hostname` resolves to that node's
#   tailnet address (../aws).
#
# Until `macro.forgejo.database` is set (after ../aws/ is applied) Forgejo
# runs 0 replicas and nothing here needs AWS: no ExternalSecrets, no
# TargetGroupBinding, no scrape credentials, no alert rules.
{
  charts,
  config,
  lib,
  ...
}:
let
  cfg = config.macro.forgejo;
  cluster = config.macro.cluster;
  namespace = "forgejo";
  workload = import ./lib/workload.nix { inherit lib; };

  enabled = cfg.database != null;
  port = 3000;
  selector = {
    "app.kubernetes.io/name" = "forgejo";
    "app.kubernetes.io/instance" = "forgejo";
  };
  # The chart's Service: `<release>-http`.
  service = "forgejo-http";
  # The chart's SSH Service: port 22 to the container's SSH_LISTEN_PORT.
  sshService = "forgejo-ssh";
  claimName = "forgejo-data";
  uid = 1000;

  rdsCaDir = "/etc/forgejo/rds";
  # The metrics token, copied into the node Alloy's namespace for its scrape.
  scrapeTokenDir = "/etc/alloy/forgejo";
  job = "forgejo/forgejo";
  kedaJob = "keda/keda-operator";

  # Secrets: Kubernetes Secret -> what it holds. Each its own ExternalSecret,
  # so one key not yet filled in leaves the others.
  secretKeys = {
    # The four Forgejo writes into app.ini on the volume at first start; the
    # chart keeps those from then on (changing them in Secrets Manager does
    # nothing, and changing SECRET_KEY would make stored secrets unreadable).
    forgejo-secret-key.token = "forgejo/secret-key";
    forgejo-internal-token.token = "forgejo/internal-token";
    forgejo-jwt-secret.token = "forgejo/jwt-secret";
    forgejo-lfs-jwt-secret.token = "forgejo/lfs-jwt-secret";
    forgejo-metrics-token.token = "forgejo/metrics-token";
  };
  # From the environment into app.ini (the chart's init container
  # `init-app-ini`, env-to-ini), at every start except the four above.
  fromSecret = section: key: secret: secretKey: {
    name = "FORGEJO__${section}__${key}";
    valueFrom.secretKeyRef = {
      name = secret;
      key = secretKey;
    };
  };

  # Rolls the pod (Reloader) when one of these Secrets changes: the database
  # password RDS rotates, and the metrics token.
  reloadOn = [
    "forgejo-db"
    "forgejo-metrics-token"
  ];

  ini = {
    # The page title and a few texts; the Macro theme is the fork's default.
    APP_NAME = "Macro Git";
    RUN_MODE = "prod";
    server = {
      DOMAIN = cfg.hostname;
      ROOT_URL = "https://${cfg.hostname}/";
      PROTOCOL = "http";
      HTTP_PORT = port;
      # Forgejo's own SSH server (no OpenSSH in the rootless image), which
      # keeps its host keys in APP_DATA_PATH/ssh on the volume. Clone URLs
      # read git@<ssh.hostname>:<owner>/<repo>.git.
      DISABLE_SSH = false;
      START_SSH_SERVER = true;
      SSH_DOMAIN = cfg.ssh.hostname;
      SSH_PORT = 22;
      SSH_LISTEN_PORT = cfg.ssh.port;
      BUILTIN_SSH_SERVER_USER = "git";
      LFS_START_SERVER = true;
      # Notification links come from ROOT_URL; there is no mailer.
      OFFLINE_MODE = true;
    };
    database = {
      DB_TYPE = "postgres";
      # Unused while 0 replicas run.
      HOST = if enabled then "${cfg.database.host}:5432" else "unset:5432";
      # pgx reads the CA from the connection string's sslrootcert.
      NAME = "forgejo?sslrootcert=${rdsCaDir}/ca.pem";
      SSL_MODE = "verify-full";
    };
    security = {
      INSTALL_LOCK = true;
      # The ALB is the one proxy in front: its X-Forwarded-For names the
      # client in logs and rate limits.
      REVERSE_PROXY_LIMIT = 1;
      REVERSE_PROXY_TRUSTED_PROXIES = lib.concatStringsSep "," config.macro.edge.albSourceCidrs;
    };
    service = {
      # Accounts are made only by signing in with Google.
      DISABLE_REGISTRATION = false;
      ALLOW_ONLY_EXTERNAL_REGISTRATION = true;
      ENABLE_INTERNAL_SIGNIN = false;
      # Basic auth with a password (the break-glass admin's is the only one).
      # Access and OAuth2 tokens still work as the basic-auth password, which
      # is how git over HTTPS sends them.
      ENABLE_BASIC_AUTHENTICATION = false;
      REQUIRE_SIGNIN_VIEW = true;
      DEFAULT_KEEP_EMAIL_PRIVATE = true;
      ENABLE_NOTIFY_MAIL = false;
    };
    oauth2_client = {
      ENABLE_AUTO_REGISTRATION = true;
      # The email's local part: Google has no nickname.
      USERNAME = "email";
      # A Google account whose email an account already has signs in to it;
      # no password to link with exists.
      ACCOUNT_LINKING = "auto";
    };
    # Forgejo as an OAuth2 provider: users register applications (SDK
    # clients) under Settings > Applications.
    oauth2.ENABLED = true;
    # The API's docs at /api/swagger (behind sign-in, REQUIRE_SIGNIN_VIEW).
    api.ENABLE_SWAGGER = true;
    openid = {
      ENABLE_OPENID_SIGNIN = false;
      ENABLE_OPENID_SIGNUP = false;
    };
    mailer.ENABLED = false;
    session = {
      PROVIDER = "db";
      PROVIDER_CONFIG = "";
      COOKIE_SECURE = true;
    };
    # Built in, on the volume.
    cache.ADAPTER = "memory";
    queue.TYPE = "level";
    indexer.ISSUE_INDEXER_TYPE = "bleve";
    storage = {
      STORAGE_TYPE = "minio";
      MINIO_ENDPOINT = "s3.${cluster.region}.amazonaws.com";
      MINIO_BUCKET = cfg.bucket;
      MINIO_LOCATION = cluster.region;
      MINIO_USE_SSL = true;
      # Empty: Forgejo then builds minio-go's credential chain, whose IAM
      # provider takes Pod Identity's credentials (see the top).
      MINIO_ACCESS_KEY_ID = "";
      MINIO_SECRET_ACCESS_KEY = "";
    };
    metrics.ENABLED = true;
    actions = {
      ENABLED = true;
      # `uses: actions/checkout@v4` resolves on github.com.
      DEFAULT_ACTIONS_URL = "github";
    };
    log.LEVEL = "Info";
  };

  # Rules for Forgejo and its runners, in the cluster's Grafana (grafana.nix,
  # `macro.grafana.ruleGroups`). Critical without `pages`: GoAlert notify.
  rule =
    {
      uid,
      title,
      expr,
      condition,
      for,
      noDataState ? "OK",
      summary,
      description,
      annotations ? { },
    }:
    {
      inherit uid title for;
      condition = "C";
      data = [
        {
          refId = "A";
          datasourceUid = "prometheus";
          relativeTimeRange = {
            from = 600;
            to = 0;
          };
          model = {
            refId = "A";
            inherit expr;
            instant = true;
          };
        }
        {
          refId = "B";
          datasourceUid = "__expr__";
          relativeTimeRange = {
            from = 0;
            to = 0;
          };
          model = {
            refId = "B";
            type = "reduce";
            expression = "A";
            reducer = "last";
          };
        }
        {
          refId = "C";
          datasourceUid = "__expr__";
          relativeTimeRange = {
            from = 0;
            to = 0;
          };
          model = {
            refId = "C";
            type = "math";
            expression = condition;
          };
        }
      ];
      inherit noDataState;
      execErrState = "Error";
      isPaused = false;
      labels = {
        severity = "critical";
        pages = "false";
      };
      annotations = {
        inherit summary description;
      }
      // annotations;
    };
  limits = import ../../../../stacks/observability/nixos/grafana-provisioning/telemetry-limits.nix {
    inherit lib;
  };
  value = "{{ with $values.B }}{{ printf \"%.0f\" .Value }}{{ end }}";
  pvc = ''namespace="${namespace}",persistentvolumeclaim="${claimName}"'';
  ruleGroup = {
    orgId = 1;
    name = "Forgejo";
    folder = "Macro";
    interval = "1m";
    rules = [
      (rule {
        uid = "forgejo-down";
        title = "Forgejo down";
        # The scrape's `up`; no target (no pod, or one not running) counts
        # as down. A rollout replaces the one pod (about a minute).
        expr = ''sum(up{job="${job}"}) or vector(0)'';
        condition = "$B < 1";
        for = "5m";
        summary = "Forgejo at ${cfg.hostname} has not answered its metrics scrape for 5 minutes.";
        description = "No Forgejo pod is running, or it doesn't answer on :${toString port}: git, the web UI and Actions are down. kubectl -n ${namespace} get pods,events; kubectl -n ${namespace} logs deploy/forgejo --all-containers. The ALB's own health check (GET /api/healthz, which also checks the database) has a CloudWatch alarm (../aws/ modules/alarms.nix).";
      })
      (rule {
        uid = "forgejo-repo-volume-full";
        title = "Forgejo repository volume over 80% full";
        expr = "max(kubelet_volume_stats_used_bytes{${pvc}} / kubelet_volume_stats_capacity_bytes{${pvc}})";
        condition = "$B > 0.8";
        for = "15m";
        summary = "Forgejo's repository volume ${claimName} is {{ with $values.B }}{{ humanizePercentage .Value }}{{ end }} full.";
        description = "Git repositories, the queue and the indexes live on it; a full volume fails pushes. Grow it: raise the PVC's request (the gp3 class allows expansion) in modules/forgejo.nix and sync; EBS resizes online.";
      })
      (rule {
        uid = "forgejo-runner-jobs-waiting";
        title = "Forgejo Actions jobs waiting for a runner";
        # Forgejo exports no Actions metrics. KEDA's ScaledJobs (one per
        # backend) read the organization's waiting and running jobs
        # (modules/forgejo-runners/); each runner or Namespace launcher pod
        # runs one job, so jobs minus those containers running
        # (cAdvisor, which sees a container only once it started: a Pending
        # pod counts as waiting) is the jobs waiting, per backend
        # (telemetry-limits.nix). Above 0 for 10 minutes stands in for "a
        # job has waited 10 minutes": a queue that keeps moving but never
        # empties fires it too, which still means jobs wait for capacity.
        expr = limits.runnerJobsWaiting;
        condition = "$B > 0";
        for = "10m";
        summary = "${value} Forgejo Actions jobs have been waiting for a {{ $labels.scaledObject }} runner for over 10 minutes.";
        description = "KEDA has seen more waiting and running jobs for this backend (ScaledJob {{ $labels.scaledObject }}: forgejo-runner for the cluster's labels, forgejo-runner-namespace for Namespace's) than its runner pods running, for 10 minutes. The linked panel (Telemetry limits, \"Jobs waiting for a runner, by backend\") shows each backend's queue, its pods and KEDA's errors. The ci node group may be at its maximum or unable to add nodes (cluster-autoscaler logs in kube-system), runner pods may be Pending or failing (kubectl -n forgejo-runners get pods,events), or the runners can't reach Forgejo.";
        annotations = limits.panelAnnotations "runnersWaiting";
      })
      (rule {
        uid = "forgejo-keda-scaler-errors";
        title = "KEDA can't read Forgejo's pending jobs";
        expr = ''sum(increase(keda_scaler_errors_total{job="${kedaJob}",namespace="forgejo-runners"}[10m]))'';
        condition = "$B > 0";
        for = "10m";
        summary = "KEDA's Forgejo scaler failed ${value} times in 10 minutes.";
        annotations = limits.panelAnnotations "runnersErrors";
        description = "No runners start while KEDA can't read the queue. Usually the API token (forgejo/keda-token, the ClusterTriggerAuthentication `forgejo`) is missing, expired or revoked, or Forgejo is down. kubectl -n keda logs deploy/keda-operator.";
      })
    ]
    # Only once SSH goes over the tailnet (`ssh.tailnet.enable`, README
    # "Tailnet"): before that the proxy doesn't exist and this would always fire.
    ++ lib.optional cfg.ssh.tailnet.enable (rule {
      uid = "forgejo-ssh-proxy-down";
      title = "Forgejo SSH tailnet proxy down";
      # cAdvisor sees the proxy's container only while it runs.
      expr = ''count(container_start_time_seconds{job="cadvisor",namespace="${config.macro.tailscale.namespace}",container="tailscale",pod=~"ts-${sshService}-.*"}) or vector(0)'';
      condition = "$B < 1";
      for = "5m";
      summary = "The Tailscale proxy for Forgejo's SSH (${cfg.ssh.tailnet.hostname} in ${config.macro.tailscale.tailnet}) has not run for 5 minutes.";
      description = "Git over SSH (${cfg.ssh.hostname}) resolves to this proxy's tailnet address: it is down. kubectl -n ${config.macro.tailscale.namespace} get pods,events; kubectl -n ${config.macro.tailscale.namespace} logs deploy/operator; the operator's OAuth client (observability/k8s/tailscale-operator) may be revoked or the tailnet policy may no longer let it own ${cfg.ssh.tailnet.tag}.";
    });
  };

  # The node Alloy scrapes Forgejo's /metrics (bearer token) and the KEDA
  # operator's, on its own node, as it does the backends
  # (backends/default.nix).
  alloyScrape = ''
    // Forgejo's /metrics (bearer token, modules/forgejo.nix) and the KEDA
    // operator's, from their pods on this node.
    discovery.kubernetes "forgejo" {
      role = "pod"

      namespaces {
        names = ["${namespace}", "keda"]
      }

      selectors {
        role  = "pod"
        field = "spec.nodeName=" + sys.env("K8S_NODE_NAME")
      }
    }

    discovery.relabel "forgejo" {
      targets = discovery.kubernetes.forgejo.targets

      rule {
        source_labels = ["__meta_kubernetes_namespace", "__meta_kubernetes_pod_label_app_kubernetes_io_name", "__meta_kubernetes_pod_container_port_name"]
        separator     = "/"
        regex         = "${namespace}/forgejo/http"
        action        = "keep"
      }

      rule {
        target_label = "job"
        replacement  = "${job}"
      }

      rule {
        source_labels = ["__meta_kubernetes_pod_name"]
        target_label  = "pod"
      }

      rule {
        source_labels = ["__meta_kubernetes_pod_node_name"]
        target_label  = "node"
      }
    }

    prometheus.scrape "forgejo" {
      targets           = discovery.relabel.forgejo.output
      job_name          = "forgejo"
      scrape_interval   = "30s"
      bearer_token_file = "${scrapeTokenDir}/token"
      forward_to        = [prometheus.remote_write.mimir.receiver]
    }

    discovery.relabel "keda" {
      targets = discovery.kubernetes.forgejo.targets

      rule {
        source_labels = ["__meta_kubernetes_namespace", "__meta_kubernetes_pod_label_app_kubernetes_io_name", "__meta_kubernetes_pod_container_port_name"]
        separator     = "/"
        regex         = "keda/keda-operator/metrics"
        action        = "keep"
      }

      rule {
        target_label = "job"
        replacement  = "${kedaJob}"
      }

      rule {
        source_labels = ["__meta_kubernetes_pod_name"]
        target_label  = "pod"
      }

      rule {
        source_labels = ["__meta_kubernetes_pod_node_name"]
        target_label  = "node"
      }
    }

    prometheus.scrape "keda" {
      targets         = discovery.relabel.keda.output
      job_name        = "keda"
      scrape_interval = "30s"
      forward_to      = [prometheus.remote_write.mimir.receiver]
    }
  '';
in
{
  options.macro.forgejo = with lib; {
    hostname = mkOption {
      type = types.str;
      description = "Forgejo's public hostname (`../aws/` settings): DOMAIN, ROOT_URL and the Google redirect URI.";
    };
    targetGroup = mkOption {
      type = types.str;
      description = "The ALB target group (by name) Forgejo's pods register in (`../aws/`).";
    };
    ssh = {
      hostname = mkOption {
        type = types.str;
        description = "Hostname of the SSH load balancer (`../aws/` settings `forgejo.ssh`): SSH_DOMAIN.";
      };
      targetGroup = mkOption {
        type = types.str;
        description = "The SSH load balancer's target group (by name) Forgejo's pods register in (`../aws/`).";
      };
      port = mkOption {
        type = types.port;
        default = 2222;
        description = "Forgejo's SSH_LISTEN_PORT, the target group's port.";
      };
      sourceCidrs = mkOption {
        type = types.listOf types.str;
        default = config.macro.edge.albSourceCidrs;
        description = "Where the SSH load balancer's traffic and health checks come from (`../aws/` output `forgejo_ssh_source_cidrs`).";
      };
      tailnet = {
        enable = mkEnableOption ''
          Git over SSH through the tailnet proxy, and its "Forgejo SSH tailnet
          proxy down" alert. Turn it on in the cut-over that syncs the
          `tailscale` application and sets `tailnetAddress` in ../aws
          (README "Tailnet")'';
        hostname = mkOption {
          type = types.str;
          default = "forgejo-ssh";
          description = "The SSH Service's node name in the tailnet (Tailscale operator, tailscale.nix).";
        };
        tag = mkOption {
          type = types.str;
          description = "The node's tag: the tailnet policy lets members reach it on port 22, and nothing else (README \"Tailnet\").";
        };
      };
    };
    bucket = mkOption {
      type = types.str;
      default = "macro-forgejo";
      description = "S3 bucket for LFS, attachments, packages and Actions logs and artifacts (`../aws/`).";
    };
    database = mkOption {
      type = types.nullOr (
        types.submodule {
          options = {
            host = mkOption {
              type = types.str;
              description = "RDS address (`../aws/` output `forgejo_db_address`).";
            };
            secretArn = mkOption {
              type = types.str;
              description = "ARN of the RDS-managed password secret (`../aws/` output `forgejo_db_secret_arn`).";
            };
          };
        }
      );
      default = null;
      description = ''
        Forgejo's database. Null until the AWS layer is applied: Forgejo
        runs 0 replicas and nothing in its application needs AWS.
      '';
    };
    databaseCidrs = mkOption {
      type = types.listOf types.str;
      default = config.macro.grafana.database.cidrs;
      description = "The private subnets the database can be in, for the egress policy (Grafana's: the same DB subnet group).";
    };
    # Macro's fork of Forgejo (github.com/macro-inc/forgejo, branch `macro`,
    # its MACRO.md): the rootless image its CI pushes to ECR in this account,
    # which the nodes pull with their own role. Rolling back to stock
    # Forgejo: registry `code.forgejo.org`, repository `forgejo/forgejo`, tag
    # `17.0.2`, digest
    # sha256:39362ab93a94c0c9b8b330d2a877ddbb3f02fa8c0cba1b8d686d437b39f36a04
    # (README "Forgejo", "The image").
    image = {
      registry = mkOption {
        type = types.str;
        default = "569036502058.dkr.ecr.us-east-2.amazonaws.com";
        description = "Registry of the Forgejo image.";
      };
      repository = mkOption {
        type = types.str;
        default = "forgejo";
        description = "Repository of the Forgejo image in `registry`.";
      };
      tag = mkOption {
        type = types.str;
        default = "17.0.2-macro.55.1-562413dbac23";
        description = "Image tag without `-rootless` (the chart appends it).";
      };
      digest = mkOption {
        type = types.str;
        default = "sha256:aee5e985212d86d5554cc11c65cf90fe2e32677ee0673685d05a1c88de964b19";
        description = "Digest of the multi-arch index `<registry>/<repository>:<tag>-rootless`.";
      };
    };
  };

  config = {
    # A rotated database password reaches Forgejo only through a restart.
    # Only once Forgejo runs: Reloader can't watch a namespace that doesn't
    # exist yet.
    macro.reloader.namespaces = lib.optional enabled namespace;

    macro.grafana.ruleGroups = lib.optional enabled ruleGroup;
    # Provisioned before the tailnet cut-over by mistake; delete it until then.
    macro.grafana.deleteRuleUids = lib.optional (
      enabled && !cfg.ssh.tailnet.enable
    ) "forgejo-ssh-proxy-down";

    # The SSH proxy reaches the Service's cluster IP, which the node turns
    # into the pod's address and port.
    macro.tailscale.egress = [
      {
        to = [
          {
            namespaceSelector.matchLabels."kubernetes.io/metadata.name" = namespace;
            podSelector.matchLabels = selector;
          }
        ];
        ports = workload.tcpPorts [
          22
          cfg.ssh.port
        ];
      }
    ];

    macro.alloyNode = lib.mkIf enabled {
      extraConfig = alloyScrape;
      secretMounts.forgejo-metrics-token = scrapeTokenDir;
      egress = [
        {
          to = [
            {
              namespaceSelector.matchLabels."kubernetes.io/metadata.name" = namespace;
              podSelector.matchLabels = selector;
            }
          ];
          ports = workload.tcpPorts [ port ];
        }
        {
          to = [
            {
              namespaceSelector.matchLabels."kubernetes.io/metadata.name" = "keda";
              podSelector.matchLabels."app.kubernetes.io/name" = "keda-operator";
            }
          ];
          ports = workload.tcpPorts [ 8080 ];
        }
      ];
    };

    # The scrape's copy of the metrics token.
    applications.alloy-node.yamls = lib.optional enabled (
      workload.externalSecret cluster {
        name = "forgejo-metrics-token";
        remote.token.key = "forgejo/metrics-token";
      }
    );

    applications.forgejo = {
      inherit namespace;
      createNamespace = true;
      # Synced by hand even while the cluster auto-syncs (README "Bringing
      # Forgejo up"): a merge here changes nothing until someone syncs it.
      syncPolicy.autoSync.enable = lib.mkForce false;

      helm.releases.forgejo = {
        chart = charts.forgejo-helm.forgejo;
        values = {
          image = {
            inherit (cfg.image)
              registry
              repository
              tag
              digest
              ;
            rootless = true;
          };

          # 0 until `database` is set: below, since the chart's schema
          # refuses 0.
          replicaCount = 1;
          # One ReadWriteOnce volume: the old pod goes before the new starts.
          strategy.type = "Recreate";
          affinity = workload.zoneAffinity config.macro.edge.zones;

          serviceAccount = {
            create = true;
            name = "forgejo";
            # Forgejo doesn't read the Kubernetes API. Pod Identity mounts
            # its own token.
            automountServiceAccountToken = false;
          };
          podSecurityContext = workload.podSecurity uid;
          containerSecurityContext = workload.containerSecurity;
          # The chart's `helm test` pod; Argo CD would run it as a plain Pod.
          test.enabled = false;

          service = {
            http.port = port;
            ssh = {
              port = 22;
              # The Tailscale operator's proxy for this Service: tailnet
              # address port 22 -> the Service -> the pod's `ssh.port`.
              annotations = {
                "tailscale.com/expose" = "true";
                "tailscale.com/hostname" = cfg.ssh.tailnet.hostname;
                "tailscale.com/tags" = cfg.ssh.tailnet.tag;
              };
            };
          };
          persistence = {
            enabled = true;
            # Not before the database: a claim with no pod stays Pending,
            # and Argo CD shows the application as progressing.
            create = enabled;
            inherit claimName;
            size = "50Gi";
            storageClass = "gp3";
            # Never pruned by Argo CD: the repositories live here.
            annotations."argocd.argoproj.io/sync-options" = "Delete=false";
          };

          resources = {
            requests = {
              cpu = "1";
              memory = "2Gi";
            };
            limits = {
              cpu = "2";
              memory = "4Gi";
            };
          };

          deployment.annotations."secret.reloader.stakater.com/reload" = lib.concatStringsSep "," reloadOn;
          gitea = {
            # Changes the chart's own checksums don't cover.
            podAnnotations."checksum/rds-ca" = workload.checksum (builtins.readFile ./rds-ca-us-east-2.pem);

            config = ini;
            additionalConfigFromEnvs = lib.optionals enabled [
              (fromSecret "DATABASE" "USER" "forgejo-db" "username")
              (fromSecret "DATABASE" "PASSWD" "forgejo-db" "password")
              (fromSecret "SECURITY" "SECRET_KEY" "forgejo-secret-key" "token")
              (fromSecret "SECURITY" "INTERNAL_TOKEN" "forgejo-internal-token" "token")
              (fromSecret "OAUTH2" "JWT_SECRET" "forgejo-jwt-secret" "token")
              (fromSecret "SERVER" "LFS_JWT_SECRET" "forgejo-lfs-jwt-secret" "token")
              (fromSecret "METRICS" "TOKEN" "forgejo-metrics-token" "token")
            ];

            # Break-glass admin, made or its password reset at every start.
            admin = {
              existingSecret = "forgejo-admin";
              # Never mailed (no mailer); a reserved domain.
              email = "forgejo-admin@forgejo.invalid";
              passwordMode = "keepUpdated";
            };

            # Created or updated by the chart at every start (`forgejo admin
            # auth add-oauth`/`update-oauth`). Google's ID token carries `hd`,
            # the Workspace domain; personal accounts have none.
            oauth = [
              {
                name = "Google";
                provider = "openidConnect";
                existingSecret = "forgejo-google-oauth";
                autoDiscoverUrl = "https://accounts.google.com/.well-known/openid-configuration";
                scopes = "email,profile";
                requiredClaimName = "hd";
                requiredClaimValue = "macro.com";
              }
            ];

            # /api/healthz checks the database too; it's also the ALB's check.
            readinessProbe = {
              httpGet = {
                path = "/api/healthz";
                port = "http";
              };
              periodSeconds = 10;
              failureThreshold = 3;
            };
          };

          extraVolumes = [
            {
              name = "rds-ca";
              configMap.name = "forgejo-rds-ca";
            }
          ];
          # `gitea migrate` runs in an init container, so both need the CA.
          extraInitVolumeMounts = [
            {
              name = "rds-ca";
              mountPath = rdsCaDir;
              readOnly = true;
            }
          ];
          extraContainerVolumeMounts = [
            {
              name = "rds-ca";
              mountPath = rdsCaDir;
              readOnly = true;
            }
          ];
        };
      };

      resources = {
        deployments.forgejo.spec.replicas = lib.mkIf (!enabled) (lib.mkForce 0);

        namespaces.${namespace}.metadata.labels = {
          "pod-security.kubernetes.io/enforce" = "restricted";
          "pod-security.kubernetes.io/warn" = "restricted";
          "pod-security.kubernetes.io/audit" = "restricted";
          # Gates a new pod's readiness on the ALB seeing it healthy (as the
          # edge's, edge.nix): pods behind a TargetGroupBinding only.
          "elbv2.k8s.aws/pod-readiness-gate-inject" = "enabled";
        };

        configMaps.forgejo-rds-ca.data."ca.pem" =
          assert lib.assertMsg (
            cluster.region == "us-east-2"
          ) "rds-ca-us-east-2.pem is us-east-2's RDS CA bundle; add ${cluster.region}'s";
          builtins.readFile ./rds-ca-us-east-2.pem;

        networkPolicies = {
          default-deny.spec = {
            podSelector = { };
            policyTypes = [
              "Ingress"
              "Egress"
            ];
          };

          allow-dns.spec = {
            podSelector = { };
            policyTypes = [ "Egress" ];
            egress = [ config.macro.networkPolicy.allowDns ];
          };

          forgejo.spec = {
            podSelector.matchLabels = selector;
            policyTypes = [
              "Ingress"
              "Egress"
            ];
            ingress = [
              {
                from =
                  # The ALB: traffic and health checks.
                  workload.cidrs config.macro.edge.albSourceCidrs ++ [
                    # Runners and their cache server.
                    { namespaceSelector.matchLabels."kubernetes.io/metadata.name" = "forgejo-runners"; }
                    # KEDA reads the pending jobs.
                    {
                      namespaceSelector.matchLabels."kubernetes.io/metadata.name" = "keda";
                      podSelector.matchLabels."app.kubernetes.io/name" = "keda-operator";
                    }
                    # The node Alloy scrapes /metrics.
                    { namespaceSelector.matchLabels."kubernetes.io/metadata.name" = "alloy"; }
                  ];
                ports = workload.tcpPorts [ port ];
              }
              # Git over SSH: from the tailnet through the Tailscale
              # operator's proxy (which masquerades: the pod sees the proxy's
              # address), and from its load balancer (traffic and health
              # checks).
              {
                from = [
                  (config.macro.tailscale.proxyPeer namespace sshService)
                ]
                ++ workload.cidrs cfg.ssh.sourceCidrs;
                ports = workload.tcpPorts [ cfg.ssh.port ];
              }
            ];
            egress = [
              {
                to = workload.cidrs cfg.databaseCidrs;
                ports = workload.tcpPorts [ 5432 ];
              }
              # Google sign-in, S3, mirrors and webhooks: HTTPS, no fixed
              # address.
              { ports = workload.tcpPorts [ 443 ]; }
              # EKS Pod Identity agent on every node.
              {
                to = workload.cidrs [ "169.254.170.23/32" ];
                ports = workload.tcpPorts [ 80 ];
              }
            ];
          };
        };
      };

      yamls = lib.optionals enabled (
        [
          (workload.externalSecret cluster {
            name = "forgejo-db";
            extract = cfg.database.secretArn;
            # A rotation invalidates the old password at once: new database
            # connections fail until this refresh and the restart it
            # triggers.
            refreshInterval = "1m";
          })
          (workload.externalSecret cluster {
            name = "forgejo-admin";
            remote.password.key = "forgejo/admin-password";
            template = {
              username = "forgejo-admin";
              password = "{{ .password }}";
            };
          })
          # The chart's OAuth source reads `key` and `secret`.
          (workload.externalSecret cluster {
            name = "forgejo-google-oauth";
            remote = {
              client_id = {
                key = "forgejo/google-oauth";
                property = "client_id";
              };
              client_secret = {
                key = "forgejo/google-oauth";
                property = "client_secret";
              };
            };
            template = {
              key = "{{ .client_id }}";
              secret = "{{ .client_secret }}";
            };
          })
        ]
        ++ lib.mapAttrsToList (
          name: keys:
          workload.externalSecret cluster {
            inherit name;
            remote = builtins.mapAttrs (_: key: { inherit key; }) keys;
          }
        ) secretKeys
        ++ [
          (builtins.toJSON {
            apiVersion = "elbv2.k8s.aws/v1beta1";
            kind = "TargetGroupBinding";
            metadata = {
              name = "forgejo";
              annotations."argocd.argoproj.io/sync-options" = "SkipDryRunOnMissingResource=true";
            };
            spec = {
              targetGroupName = cfg.targetGroup;
              targetType = "ip";
              serviceRef = {
                name = service;
                inherit port;
              };
            };
          })
          (builtins.toJSON {
            apiVersion = "elbv2.k8s.aws/v1beta1";
            kind = "TargetGroupBinding";
            metadata = {
              name = "forgejo-ssh";
              annotations."argocd.argoproj.io/sync-options" = "SkipDryRunOnMissingResource=true";
            };
            spec = {
              targetGroupName = cfg.ssh.targetGroup;
              targetType = "ip";
              serviceRef = {
                name = sshService;
                port = 22;
              };
            };
          })
        ]
      );
    };
  };
}
