# The `forgejo-runners` application: Forgejo Actions runners that exist only
# while there is a job for them, and the cache server they share.
#
# With `backend = "namespace"` (the default) a job runs on Namespace
# (namespace.so), not here: each runner Job is a small launcher pod that
# `nsc run`s the runner image on its own ephemeral instance (`machineType`,
# with Docker), passes it the registration and config, and waits until the
# instance is gone (it ends when the runner exits: after one job, or
# `idleMinutes` without one); a deleted pod destroys its instance. On the
# instance, jobs run in the instance's Docker on its host network, as below,
# and `actions/cache` goes to the runner's own cache server on a Namespace
# cache volume (`cacheVolume`). The instance holds the runner secret (an `nsc
# run` environment variable, visible to the Namespace workspace) and no AWS
# credentials. The rest of this comment is the `cluster` backend.
#
# KEDA (keda.nix) asks Forgejo how many of the `macro` organization's jobs
# with our labels are waiting or running, and keeps that many runner Jobs
# (ScaledJob `forgejo-runner`). Each Job's pod is on a `ci` node (the
# autoscaler adds one if none has room) and holds:
#
# - `dind`: a privileged Docker daemon (a native sidecar, so it stops with the
#   runner), listening only on the pod's loopback. Jobs run in it on its host
#   network, which is the pod's: a test's `docker run --publish 127.0.0.1::port`
#   is reachable on 127.0.0.1, as on a GitHub VM, and one job per pod means
#   ports never collide.
# - `runner`: `forgejo-runner one-job` in a loop until it has run one job, or
#   for `idleMinutes` if none comes (another pod took it, or it was
#   cancelled), then exits and the pod ends.
#
# Every pod uses the same offline registration: the runner's UUID and token
# come from the 40-hex secret in `forgejo/runner-secret`, registered once on
# the server with `forgejo forgejo-cli actions register` (README "Runners").
# A non-ephemeral runner may run several jobs at once, so the pods can share
# it; an ephemeral one is deleted after its first job and would need a
# registration per pod.
#
# The pods carry no AWS role and no service account token; jobs get AWS
# access only through Forgejo's OIDC tokens. A NetworkPolicy lets them reach
# DNS, Forgejo, the cache server and the internet, but nothing else in the
# VPC, the cluster's Services or instance metadata.
#
# That holds only for a job that stays in its containers. The Docker daemon is
# privileged and every job can use it, so a job (or anything it runs: a build
# script, a package's install hook, an action) can start a privileged
# container and become root on its `ci` node. There it is outside the
# NetworkPolicy, can take the `ci` node role (../aws: worker, image pulls
# from the EKS add-on registry and network interfaces in this VPC only) and
# can read the shared runner registration of the other pod on the node, with
# which it could take later jobs, and their secrets, of any repository in the
# organization. Accepted with the dind design: nothing else runs on `ci`
# nodes, and only the organization's own repositories run jobs.
{
  config,
  lib,
  ...
}:
let
  cfg = config.macro.forgejoRunners;
  cluster = config.macro.cluster;
  workload = import ../lib/workload.nix { inherit lib; };
  inherit (cfg) namespace;

  runnerPods."app.kubernetes.io/name" = "forgejo-runner";
  cachePods."app.kubernetes.io/name" = "forgejo-runner-cache";
  cachePort = 4001;
  cacheUrl = "http://forgejo-runner-cache.${namespace}.svc.cluster.local:${toString cachePort}/";
  # The runner's cache proxy, which jobs reach on the pod's loopback.
  cacheProxyPort = 4002;
  dockerHost = "tcp://127.0.0.1:2375";
  onNamespace = cfg.backend == "namespace";
  ns = cfg.namespaceCloud;
  idleSeconds = toString (cfg.idleMinutes * 60);

  # Runs on the Namespace instance, in the runner image (busybox sh), as root
  # with the instance's Docker socket. RUNNER_TOKEN and RUNNER_UUID come from
  # the launcher.
  namespaceRunnerScript = ''
    set -eu
    mkdir -p /run/fr /cache/actcache
    printf %s "$RUNNER_TOKEN" > /run/fr/token
    cat > /run/fr/config.yml <<YML
    ${builtins.toJSON {
      log.level = "info";
      runner = {
        capacity = 1;
        labels = map (name: "${name}:docker://${cfg.images.job}") cfg.labels;
      };
      # The runner's own cache server, on the cache volume.
      cache = {
        enabled = true;
        dir = "/cache/actcache";
      };
      container = {
        network = "host";
        privileged = false;
        # Jobs get the instance's Docker socket, as on a GitHub VM.
        docker_host = "automount";
      };
      # Outside the cluster: Forgejo's public URL.
      server.connections.forgejo = {
        url = "https://${config.macro.forgejo.hostname}/";
        uuid = "@UUID@";
        token_url = "file:/run/fr/token";
      };
    }}
    YML
    sed -i "s/@UUID@/$RUNNER_UUID/" /run/fr/config.yml
    deadline=$(($(date +%s) + ${idleSeconds}))
    while :; do
      s=0
      forgejo-runner --config /run/fr/config.yml one-job || s=$?
      if [ "$s" -ne 2 ]; then exit "$s"; fi
      if [ "$(date +%s)" -ge "$deadline" ]; then echo "no job for ${toString cfg.idleMinutes} minutes"; exit 0; fi
      sleep 5
    done
  '';

  # The launcher pod: one instance, held until it ends (or destroyed when the
  # pod is deleted). `nsc list` drops an instance once its container exits.
  launcherScript = ''
    set -eu
    export HOME=/tmp NSC_TOKEN_FILE=/nsc-token/token.json
    nsc=/nsc/nsc
    secret=$(tr -d '[:space:]' </secrets/runner-secret)
    hex=$(printf %s "$secret" | cut -c1-16 | tr -d '\n' | od -An -tx1 -v | tr -d ' \n')
    uuid=$(echo "$hex" | sed -E 's/^(.{8})(.{4})(.{4})(.{4})(.{12})$/\1-\2-\3-\4-\5/')
    out=$("$nsc" run --image ${cfg.images.runner} --enable_docker --user root \
      --machine_type ${ns.machineType} --duration ${ns.duration} --volume ${ns.cacheVolume} \
      --documented_purpose "forgejo-runner one-job ($POD_NAME)" \
      -e RUNNER_TOKEN="$secret" -e RUNNER_UUID="$uuid" \
      --wait -o json -- sh -c "$(cat /config/namespace-runner.sh)")
    id=$(printf %s "$out" | tr -d ' \n' | sed -n 's/.*"instance_id":"\([^"]*\)".*/\1/p')
    [ -n "$id" ] || { echo "nsc run gave no instance: $out"; exit 1; }
    echo "instance $id"
    trap '"$nsc" destroy --force "$id" >/dev/null 2>&1 || true' TERM INT
    misses=0
    while :; do
      if list=$("$nsc" list -o json 2>/dev/null); then
        misses=0
        case "$list" in *"\"$id\""*) ;; *) echo "instance $id ended"; exit 0 ;; esac
      else
        misses=$((misses + 1))
        if [ "$misses" -ge 20 ]; then echo "nsc list failing"; "$nsc" destroy --force "$id" || true; exit 1; fi
      fi
      sleep 15 & wait $!
    done
  '';
  # The launcher runs on the cluster's arm64 nodes (the `ci` nodes are for
  # the `cluster` backend).
  nscUrl = "https://get.namespace.so/packages/nsc/v${ns.nsc.version}/nsc_${ns.nsc.version}_linux_arm64.tar.gz";

  namespacePod = {
    restartPolicy = "Never";
    serviceAccountName = "forgejo-runner";
    automountServiceAccountToken = false;
    enableServiceLinks = false;
    securityContext = workload.podSecurity 1000;
    nodeSelector."kubernetes.io/arch" = "arm64";
    # Time to destroy the instance of a cancelled job.
    terminationGracePeriodSeconds = 30;
    initContainers = [
      {
        name = "nsc";
        image = ns.image;
        command = [
          "/bin/sh"
          "-c"
          ''
            set -eu
            wget -qO /tmp/nsc.tgz ${nscUrl}
            echo "${ns.nsc.sha256}  /tmp/nsc.tgz" | sha256sum -c -
            tar -xzf /tmp/nsc.tgz -C /nsc nsc
          ''
        ];
        securityContext = workload.containerSecurity;
        resources = {
          requests = {
            cpu = "50m";
            memory = "64Mi";
          };
          limits.memory = "256Mi";
        };
        volumeMounts = [
          {
            name = "nsc";
            mountPath = "/nsc";
          }
          {
            name = "tmp";
            mountPath = "/tmp";
          }
        ];
      }
    ];
    containers = [
      {
        name = "launcher";
        image = ns.image;
        command = [
          "/bin/sh"
          "-c"
          launcherScript
        ];
        env = [
          {
            name = "POD_NAME";
            valueFrom.fieldRef.fieldPath = "metadata.name";
          }
        ];
        securityContext = workload.containerSecurity;
        resources = {
          requests = {
            cpu = "20m";
            memory = "64Mi";
          };
          limits.memory = "256Mi";
        };
        volumeMounts = [
          {
            name = "nsc";
            mountPath = "/nsc";
            readOnly = true;
          }
          {
            name = "config";
            mountPath = "/config";
            readOnly = true;
          }
          {
            name = "secrets";
            mountPath = "/secrets";
            readOnly = true;
          }
          {
            name = "nsc-token";
            mountPath = "/nsc-token";
            readOnly = true;
          }
          {
            name = "tmp";
            mountPath = "/tmp";
          }
        ];
      }
    ];
    volumes = [
      {
        name = "nsc";
        emptyDir = { };
      }
      {
        name = "config";
        configMap.name = "forgejo-runner";
      }
      {
        name = "secrets";
        secret.secretName = "forgejo-runner";
      }
      {
        name = "nsc-token";
        secret.secretName = "forgejo-runner-nsc";
      }
      {
        name = "tmp";
        emptyDir = { };
      }
    ];
  };

  # The runner's configuration (config.example.yaml in the runner's
  # repository). `@UUID@` is filled in at start from the secret.
  runnerConfig = builtins.toJSON {
    log.level = "info";
    runner = {
      capacity = 1;
      # Jobs reach the pod's Docker daemon as on a GitHub VM.
      envs.DOCKER_HOST = dockerHost;
      labels = map (name: "${name}:docker://${cfg.images.job}") cfg.labels;
    };
    cache = {
      enabled = true;
      external_server = cacheUrl;
      secret_url = "file:/run/forgejo-runner/cache-secret";
      host = "127.0.0.1";
      proxy_port = cacheProxyPort;
    };
    container = {
      network = "host";
      privileged = false;
      # The daemon is TCP, which the runner never mounts into a job;
      # `DOCKER_HOST` above points jobs at it instead.
      docker_host = "-";
    };
    server.connections.forgejo = {
      url = "${cfg.forgejo.url}/";
      uuid = "@UUID@";
      token_url = "file:/run/forgejo-runner/token";
    };
  };

  # The runner's UUID is the first 16 characters of the secret, read as
  # bytes (`create-runner-file`). Then one job, or none for `idleMinutes`:
  # `one-job` exits 2 when no job was waiting for it.
  runnerScript = ''
    set -euo pipefail
    secret=$(tr -d '[:space:]' </secrets/runner-secret)
    printf %s "$secret" >/run/forgejo-runner/token
    tr -d '[:space:]' </secrets/cache-secret >/run/forgejo-runner/cache-secret
    hex=$(printf %s "''${secret:0:16}" | od -An -tx1 -v | tr -d ' \n')
    uuid="''${hex:0:8}-''${hex:8:4}-''${hex:12:4}-''${hex:16:4}-''${hex:20:12}"
    sed "s/@UUID@/$uuid/" /config/config.yml >/run/forgejo-runner/config.yml
    deadline=$((SECONDS + ${toString (cfg.idleMinutes * 60)}))
    while :; do
      status=0
      forgejo-runner --config /run/forgejo-runner/config.yml one-job || status=$?
      if [ "$status" -ne 2 ]; then exit "$status"; fi
      if [ "$SECONDS" -ge "$deadline" ]; then
        echo "no job for ${toString cfg.idleMinutes} minutes"
        exit 0
      fi
      sleep 10
    done
  '';

  externalSecret = name: template: {
    apiVersion = "external-secrets.io/v1";
    kind = "ExternalSecret";
    metadata = {
      inherit name;
      # The CRD comes from the external-secrets application.
      annotations."argocd.argoproj.io/sync-options" = "SkipDryRunOnMissingResource=true";
    };
    spec = {
      refreshInterval = "1h";
      secretStoreRef = {
        kind = "ClusterSecretStore";
        name = cluster.secretStore;
      };
      target = {
        inherit name;
        creationPolicy = "Owner";
        template = {
          engineVersion = "v2";
          data = template;
        };
      };
      # A plain-text secret: its whole value.
      data = [
        {
          secretKey = "secret";
          remoteRef.key = cfg.runnerSecret;
        }
      ];
    };
  };
  # The cache server's secret, derived from the runner secret so that it
  # needs no secret of its own and doesn't hold the runner's token.
  cacheSecretTemplate = ''{{ printf "%s/cache" (.secret | trim) | sha256sum }}'';
in
{
  options.macro.forgejoRunners = with lib; {
    labels = mkOption {
      type = types.listOf types.str;
      default = [ "ubuntu-24.04" ];
      description = ''
        `runs-on` labels the runners take, all run in `images.job`. KEDA
        counts a job only if every one of its `runs-on` labels is here.
      '';
    };
    idleMinutes = mkOption {
      type = types.ints.positive;
      default = 10;
      description = "How long a runner pod waits for a job before it gives up.";
    };
    runnerSecret = mkOption {
      type = types.str;
      default = "forgejo/runner-secret";
      description = "Secrets Manager secret (plain text, 40 hex characters): the offline registration secret (../aws).";
    };
    images = {
      runner = mkOption {
        type = types.str;
        default = "data.forgejo.org/forgejo/runner:13.3.0@sha256:99467ac759767c1e47088d766dc452d70a64cd737b077e9a374cf97927c2f015";
        description = "forgejo-runner, for the runners and the cache server.";
      };
      dind = mkOption {
        type = types.str;
        default = "docker.io/library/docker:29.10.1-dind@sha256:788c403e819858c41171119a6fa32ac79431d3ea5b50596a9712a5a7db5a1679";
        description = "The Docker daemon jobs run in (Docker 25 or later: `--publish 127.0.0.1::port` on the host network).";
      };
      job = mkOption {
        type = types.str;
        # catthehacker's images rebuild GitHub's Ubuntu runner image for act
        # every week: the `act` image (Node 20 and 24, git, the Docker CLI)
        # plus rustup with stable Rust. Bump the dated tag and digest
        # together.
        default = "ghcr.io/catthehacker/ubuntu:rust-24.04-20261202@sha256:46b85904957200f36072e490bca1e6ff259a55320168767deae20b588100eee0";
        description = "The image every job's container runs (Ubuntu 24.04, amd64).";
      };
    };
    pool = {
      nodeSelector = mkOption {
        type = types.attrsOf types.str;
        default."macro.com/pool" = "ci";
        description = "Label of the `ci` node group's nodes (../aws).";
      };
      toleration = mkOption {
        type = types.attrs;
        default = {
          key = "ci";
          operator = "Equal";
          value = "true";
          effect = "NoSchedule";
        };
        description = "Toleration of the `ci` node group's taint; only runner pods carry it.";
      };
    };
  };

  config.applications.forgejo-runners = {
    inherit namespace;
    createNamespace = true;
    # Synced by hand even while the cluster auto-syncs, like `forgejo`
    # (README "Forgejo runners"): a merge here changes nothing until someone
    # syncs it.
    syncPolicy.autoSync.enable = lib.mkForce false;

    yamls =
      map builtins.toJSON [
        (externalSecret "forgejo-runner" {
          runner-secret = "{{ .secret | trim }}";
          cache-secret = cacheSecretTemplate;
        })
        (externalSecret "forgejo-runner-cache" { cache-secret = cacheSecretTemplate; })
      ]
      ++ map builtins.toJSON (
        lib.optionals onNamespace [
          # The launcher's Namespace token: the JSON file `nsc token create
          # --token_file` writes, kept whole.
          {
            apiVersion = "external-secrets.io/v1";
            kind = "ExternalSecret";
            metadata = {
              name = "forgejo-runner-nsc";
              annotations."argocd.argoproj.io/sync-options" = "SkipDryRunOnMissingResource=true";
            };
            spec = {
              refreshInterval = "1h";
              secretStoreRef = {
                kind = "ClusterSecretStore";
                name = cluster.secretStore;
              };
              target = {
                name = "forgejo-runner-nsc";
                creationPolicy = "Owner";
              };
              data = [
                {
                  secretKey = "token.json";
                  remoteRef.key = ns.tokenSecret;
                }
              ];
            };
          }
        ]
      )
      ++ map builtins.toJSON [

        {
          apiVersion = "keda.sh/v1alpha1";
          kind = "ScaledJob";
          metadata = {
            name = "forgejo-runner";
            # The CRD comes from the keda application.
            annotations."argocd.argoproj.io/sync-options" = "SkipDryRunOnMissingResource=true";
          };
          spec = {
            pollingInterval = 15;
            maxReplicaCount = cfg.maxJobs;
            successfulJobsHistoryLimit = 5;
            failedJobsHistoryLimit = 5;
            # Forgejo counts waiting and running jobs; `default` subtracts the
            # runner Jobs already running.
            scalingStrategy.strategy = "default";
            jobTargetRef = {
              backoffLimit = 0;
              template = {
                metadata = {
                  labels = runnerPods;
                  # The autoscaler never drains a node from under a running
                  # job (a node with one pod of two is under its utilization
                  # threshold); an idle pod ends by itself after `idleMinutes`.
                  annotations."cluster-autoscaler.kubernetes.io/safe-to-evict" = "false";
                };
                spec =
                  if onNamespace then
                    namespacePod
                  else
                    {
                      restartPolicy = "Never";
                      serviceAccountName = "forgejo-runner";
                      automountServiceAccountToken = false;
                      enableServiceLinks = false;
                      nodeSelector = cfg.pool.nodeSelector;
                      tolerations = [ cfg.pool.toleration ];
                      # A cancelled job's containers get time to stop.
                      terminationGracePeriodSeconds = 60;
                      initContainers = [
                        {
                          name = "dind";
                          image = cfg.images.dind;
                          # A native sidecar: started first, stopped after the
                          # runner, and the Job completes when the runner exits.
                          restartPolicy = "Always";
                          # `dockerd` first: the entrypoint then adds no default
                          # listeners (0.0.0.0:2375 or :2376) and generates no TLS
                          # certificates, whatever DOCKER_TLS_CERTDIR says.
                          args = [
                            "dockerd"
                            "--host=${dockerHost}"
                            "--tls=false"
                          ];
                          securityContext.privileged = true;
                          # Run in the pod: a tcpSocket probe's `host` is dialled
                          # from the node, whose 127.0.0.1 isn't the pod's.
                          startupProbe = {
                            exec.command = [
                              "docker"
                              "--host=${dockerHost}"
                              "version"
                            ];
                            periodSeconds = 2;
                            timeoutSeconds = 2;
                            failureThreshold = 60;
                          };
                          resources = {
                            # With the runner's 200m and 512Mi, two pods fit on an
                            # m7a.2xlarge (README "Forgejo runners").
                            requests = {
                              cpu = "3500m";
                              memory = "12Gi";
                              ephemeral-storage = "40Gi";
                            };
                            limits.memory = "12Gi";
                          };
                          volumeMounts = [
                            {
                              name = "docker";
                              mountPath = "/var/lib/docker";
                            }
                          ];
                        }
                      ];
                      containers = [
                        {
                          name = "runner";
                          image = cfg.images.runner;
                          command = [
                            "/bin/bash"
                            "-c"
                            runnerScript
                          ];
                          env = [
                            {
                              name = "DOCKER_HOST";
                              value = dockerHost;
                            }
                          ];
                          securityContext = workload.containerSecurity // {
                            runAsNonRoot = true;
                            runAsUser = 1000;
                            runAsGroup = 1000;
                          };
                          resources = {
                            requests = {
                              cpu = "200m";
                              memory = "512Mi";
                            };
                            limits.memory = "1Gi";
                          };
                          volumeMounts = [
                            {
                              name = "config";
                              mountPath = "/config";
                              readOnly = true;
                            }
                            {
                              name = "secrets";
                              mountPath = "/secrets";
                              readOnly = true;
                            }
                            {
                              name = "run";
                              mountPath = "/run/forgejo-runner";
                            }
                            {
                              name = "data";
                              mountPath = "/data";
                            }
                            {
                              name = "tmp";
                              mountPath = "/tmp";
                            }
                          ];
                        }
                      ];
                      volumes = [
                        {
                          name = "docker";
                          emptyDir = { };
                        }
                        {
                          name = "config";
                          configMap.name = "forgejo-runner";
                        }
                        {
                          name = "secrets";
                          secret.secretName = "forgejo-runner";
                        }
                        {
                          name = "run";
                          emptyDir.medium = "Memory";
                        }
                        {
                          name = "data";
                          emptyDir = { };
                        }
                        {
                          name = "tmp";
                          emptyDir = { };
                        }
                      ];
                    };
              };
            };
            triggers = [
              {
                type = "forgejo-runner";
                metadata = {
                  address = cfg.forgejo.url;
                  org = cfg.org;
                  labels = lib.concatStringsSep "," cfg.labels;
                };
                authenticationRef = {
                  kind = "ClusterTriggerAuthentication";
                  name = "forgejo";
                };
              }
            ];
          };
        }
      ];

    resources = {
      # Docker-in-Docker needs a privileged container; the Namespace
      # launcher doesn't.
      namespaces.${namespace}.metadata.labels = {
        "pod-security.kubernetes.io/enforce" = if onNamespace then "restricted" else "privileged";
      };

      serviceAccounts.forgejo-runner.automountServiceAccountToken = false;
      serviceAccounts.forgejo-runner-cache.automountServiceAccountToken = false;

      configMaps.forgejo-runner.data = {
        "config.yml" = runnerConfig;
        "namespace-runner.sh" = namespaceRunnerScript;
      };

      persistentVolumeClaims.forgejo-runner-cache.spec = {
        accessModes = [ "ReadWriteOnce" ];
        storageClassName = "gp3";
        resources.requests.storage = "100Gi";
      };

      deployments.forgejo-runner-cache.spec = {
        replicas = 1;
        # One volume, one writer.
        strategy.type = "Recreate";
        selector.matchLabels = cachePods;
        template = {
          metadata.labels = cachePods;
          spec = {
            serviceAccountName = "forgejo-runner-cache";
            automountServiceAccountToken = false;
            enableServiceLinks = false;
            securityContext = workload.podSecurity 1000;
            containers = [
              {
                name = "cache";
                image = cfg.images.runner;
                command = [
                  "/bin/forgejo-runner"
                  "cache-server"
                  "--dir=/cache"
                  "--port=${toString cachePort}"
                  "--secret=$(CACHE_SECRET)"
                ];
                env = [
                  {
                    name = "CACHE_SECRET";
                    valueFrom.secretKeyRef = {
                      name = "forgejo-runner-cache";
                      key = "cache-secret";
                    };
                  }
                ];
                ports = [
                  {
                    name = "cache";
                    containerPort = cachePort;
                  }
                ];
                readinessProbe.tcpSocket.port = cachePort;
                securityContext = workload.containerSecurity;
                resources = {
                  requests = {
                    cpu = "100m";
                    memory = "256Mi";
                  };
                  limits.memory = "1Gi";
                };
                volumeMounts = [
                  {
                    name = "cache";
                    mountPath = "/cache";
                  }
                ];
              }
            ];
            volumes = [
              {
                name = "cache";
                persistentVolumeClaim.claimName = "forgejo-runner-cache";
              }
            ];
          };
        };
      };

      services.forgejo-runner-cache.spec = {
        selector = cachePods;
        ports = [
          {
            name = "cache";
            port = cachePort;
            targetPort = "cache";
          }
        ];
      };

      networkPolicies = {
        default-deny.spec = {
          podSelector = { };
          policyTypes = [
            "Ingress"
            "Egress"
          ];
        };

        # Nothing connects to a runner pod.
        forgejo-runner.spec = {
          podSelector.matchLabels = runnerPods;
          policyTypes = [ "Egress" ];
          egress = [
            config.macro.networkPolicy.allowDns
            {
              to = [ cfg.forgejo.peer ];
              ports = workload.tcpPorts [ cfg.forgejo.port ];
            }
            {
              to = [ (workload.pods cachePods) ];
              ports = workload.tcpPorts [ cachePort ];
            }
            # The internet (through the NAT): registries, crates, GitHub's
            # actions, AWS STS for OIDC, Forgejo's public URL.
            {
              to = [
                {
                  ipBlock = {
                    cidr = "0.0.0.0/0";
                    except = cfg.privateCidrs;
                  };
                }
              ];
            }
          ];
        };

        # The cache server only answers runner pods.
        forgejo-runner-cache.spec = {
          podSelector.matchLabels = cachePods;
          policyTypes = [ "Ingress" ];
          ingress = [
            {
              from = [ (workload.pods runnerPods) ];
              ports = workload.tcpPorts [ cachePort ];
            }
          ];
        };
      };
    };
  };
}
