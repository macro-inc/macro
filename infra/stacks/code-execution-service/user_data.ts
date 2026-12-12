// User data for a code execution host. It holds no secrets: user data is
// readable by anyone who can describe the instance, so the service's Doppler
// config and the telemetry token are read from Secrets Manager at boot.

/** The gRPC port the harness calls (`CodeExecutionServiceRpcUrl`). */
export const RPC_PORT = 8449;
/** `GET /health`, for the load balancer's health check. */
export const HEALTH_PORT = 8080;
/**
 * Host uids of the sandbox slots (`code_execution_sandbox`: slot `n` runs as
 * 200000 + n, n < 64). The firewall drops everything they send.
 */
export const SANDBOX_UID_RANGE = '200000-200063';
/** Where the service's container reads its entrypoint. */
export const ENTRYPOINT = '/app/code-execution-entrypoint.sh';
/** The service binary in the image; the entrypoint execs it as uid 10001. */
export const SERVICE_BINARY = '/app/svc';
/** Seconds Docker waits after SIGTERM: a 30 s run drains, plus margin. */
export const STOP_TIMEOUT_SECONDS = 45;
/** Memory kept back from the service's container for the host and Alloy. */
export const HOST_RESERVED_MIB = 1024;

const FIREWALL_SCRIPT = '/usr/local/sbin/code-execution-firewall';
const ALLOY_CONFIG = '/etc/code-execution/config.alloy';
const ALLOY_SCRIPT = '/usr/local/sbin/code-execution-alloy';
/** tmpfs mounts of the service's otherwise read-only container. */
const SERVICE_TMPFS = [
  '/run:rw,nosuid,nodev,noexec,mode=0755,size=128m',
  '/tmp:rw,nosuid,nodev,noexec,size=64m',
];

export type UserDataArgs = {
  region: string;
  /** `dev` or `prod`: the service's `ENVIRONMENT`. */
  stack: string;
  /** Digest-pinned (`repo@sha256:...`), so every image is a new template version. */
  imageUri: string;
  logGroupName: string;
  /** `/doppler-sync/code-execution-service/<stack>/doppler`: `APP_SECRETS_JSON`. */
  dopplerSecretId: string;
  /** The ingest-only Grafana token (`observability/dev-ingest`). */
  telemetryTokenSecretId: string;
  /** Digest-pinned Alloy image. */
  alloyImage: string;
  alloyConfig: string;
};

/**
 * Cloud-init runs this once per instance, as root:
 *
 * 1. Log the kernel's LSM list and `user.max_user_namespaces`: the service's
 *    startup self-test needs user namespaces (and uses Landlock when listed),
 *    and these lines say why it failed if it does.
 * 2. Install Docker and iptables from the Amazon Linux repository.
 * 3. Install and start `code-execution-firewall` (before Docker on every
 *    boot): no non-root process reaches the instance metadata service, and
 *    sandbox uids send nothing at all. Sandboxes have no route out of their
 *    own network namespace anyway; this covers one that escapes into the
 *    host's.
 * 4. Run the service: privileged with a private cgroup namespace, so its
 *    entrypoint can delegate a cgroup subtree, mask the kernel's knobs and
 *    then drop to uid 10001 with only CAP_SETUID and CAP_SETGID
 *    (`docker/code_execution_service/entrypoint.sh`). Its root file system
 *    is read-only, with tmpfs `/run` and `/tmp`. Host networking: the load
 *    balancer reaches 8449 and 8080 on the instance.
 * 5. Start Alloy on 127.0.0.1:4317, the service's default OTLP endpoint,
 *    which forwards to Grafana with the ingest-only token. It is not
 *    essential, so it starts last and in the background (a transient
 *    systemd unit): a Docker Hub outage or rate limit delays telemetry, not
 *    the host turning healthy.
 *
 * Both containers restart with Docker, so a reboot brings them back with the
 * secrets read at first boot. Rotating a Doppler value needs an instance
 * refresh.
 */
export function renderUserData(args: UserDataArgs): string {
  const registry = args.imageUri.split('/')[0];
  return `#!/bin/bash
set -euo pipefail
export AWS_DEFAULT_REGION=${args.region}
retry() { until "$@"; do sleep 10; done; }

echo "code-execution: lsm=$(cat /sys/kernel/security/lsm)"
echo "code-execution: user.max_user_namespaces=$(sysctl -n user.max_user_namespaces)"

retry dnf install -y docker iptables-nft

cat > ${FIREWALL_SCRIPT} <<'FIREWALL'
#!/bin/bash
set -euo pipefail
# Only root (the Docker daemon's awslogs driver, ECR credentials) may reach
# the instance metadata service; the service runs as 10001, Alloy as 473.
iptables -C OUTPUT -d 169.254.169.254 -m owner ! --uid-owner 0 -j REJECT 2>/dev/null ||
  iptables -I OUTPUT -d 169.254.169.254 -m owner ! --uid-owner 0 -j REJECT
# Sandbox uids send nothing from the host's network namespace.
for table in iptables ip6tables; do
  $table -C OUTPUT -m owner --uid-owner ${SANDBOX_UID_RANGE} -j REJECT 2>/dev/null ||
    $table -I OUTPUT -m owner --uid-owner ${SANDBOX_UID_RANGE} -j REJECT
done
FIREWALL
chmod 755 ${FIREWALL_SCRIPT}
cat > /etc/systemd/system/code-execution-firewall.service <<'UNIT'
[Unit]
Description=Firewall rules for code execution sandboxes
Before=docker.service network-pre.target
Wants=network-pre.target

[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=${FIREWALL_SCRIPT}

[Install]
WantedBy=multi-user.target
UNIT
systemctl daemon-reload
systemctl enable --now code-execution-firewall.service
systemctl enable --now docker

instance_id=$(ec2-metadata --instance-id | cut -d' ' -f2)

APP_SECRETS_JSON=$(retry aws secretsmanager get-secret-value \\
  --secret-id ${args.dopplerSecretId} --query SecretString --output text)
export APP_SECRETS_JSON
retry sh -c 'aws ecr get-login-password | docker login --username AWS --password-stdin ${registry}'
retry docker pull ${args.imageUri}
memory_mib=$(( $(awk '/^MemTotal:/ { print $2 }' /proc/meminfo) / 1024 - ${HOST_RESERVED_MIB} ))
docker run -d --name code-execution --restart always \\
  --privileged --cgroupns=private --network host \\
  --read-only ${SERVICE_TMPFS.map((mount) => `--tmpfs ${mount}`).join(' ')} \\
  --memory "\${memory_mib}m" --memory-swap "\${memory_mib}m" \\
  --stop-timeout ${STOP_TIMEOUT_SECONDS} \\
  -e APP_SECRETS_JSON -e ENVIRONMENT=${args.stack} \\
  -e DD_SERVICE=code-execution-service -e DD_ENV=${args.stack} \\
  -e OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:4317 \\
  --log-driver awslogs --log-opt awslogs-region=${args.region} \\
  --log-opt awslogs-group=${args.logGroupName} \\
  --log-opt "awslogs-stream=$instance_id" \\
  --entrypoint ${ENTRYPOINT} \\
  ${args.imageUri} ${SERVICE_BINARY}
unset APP_SECRETS_JSON
docker logout ${registry}

install -d -m 755 /etc/code-execution
cat > ${ALLOY_CONFIG} <<'ALLOY'
${args.alloyConfig.trimEnd()}
ALLOY
chmod 644 ${ALLOY_CONFIG}

cat > ${ALLOY_SCRIPT} <<'ALLOY_SCRIPT'
#!/bin/bash
set -euo pipefail
export AWS_DEFAULT_REGION=${args.region}
retry() { until "$@"; do sleep 10; done; }
instance_id=$(ec2-metadata --instance-id | cut -d' ' -f2)
GRAFANA_OTLP_TOKEN=$(retry aws secretsmanager get-secret-value \\
  --secret-id ${args.telemetryTokenSecretId} --query SecretString --output text)
export GRAFANA_OTLP_TOKEN
retry docker pull ${args.alloyImage}
docker run -d --name alloy --restart always --network host --user 473 \\
  --memory 512m \\
  -e GRAFANA_OTLP_TOKEN -e TELEMETRY_SERVICE=code-execution-service \\
  -e TELEMETRY_ENVIRONMENT=${args.stack} -e GOMEMLIMIT=400MiB \\
  -v ${ALLOY_CONFIG}:/etc/alloy/config.alloy:ro \\
  --log-driver awslogs --log-opt awslogs-region=${args.region} \\
  --log-opt awslogs-group=${args.logGroupName} \\
  --log-opt "awslogs-stream=$instance_id-alloy" \\
  ${args.alloyImage} run --server.http.listen-addr=127.0.0.1:12345 \\
  --storage.path=/tmp/alloy /etc/alloy/config.alloy
unset GRAFANA_OTLP_TOKEN
ALLOY_SCRIPT
chmod 700 ${ALLOY_SCRIPT}
systemd-run --no-block --unit code-execution-alloy --property Type=oneshot ${ALLOY_SCRIPT}
`;
}
