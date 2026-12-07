// User data for an account vault node. It holds no secrets: user data is
// readable by anyone who can describe the instance, so the node's TLS key
// comes from an SSM SecureString instead.
import { OPENBAO_GID, OPENBAO_UID } from './constants';
import {
  API_PORT,
  CLUSTER_PORT,
  DATA_MOUNT_PATH,
  NODE_TLS_DIRECTORY,
  NODE_TLS_SERVER_NAME,
} from './server-config';

/** Where the node's EBS volume is mounted on the host. */
export const HOST_DATA_DIRECTORY = '/var/lib/openbao';
/** The Auto Scaling launch hook a node completes once OpenBao answers. */
export const LAUNCH_HOOK_NAME = 'openbao-started';
const HOST_CONFIG_DIRECTORY = '/etc/openbao/config';
const HOST_TLS_DIRECTORY = '/etc/openbao/tls';
const SETUP_SCRIPT = '/usr/local/sbin/openbao-node-setup';
const STARTED_SCRIPT = '/usr/local/sbin/openbao-node-started';
const SNAPSHOT_SCRIPT = '/usr/local/sbin/openbao-raft-snapshot';
/** The log line each uploaded snapshot writes; Datadog's snapshot age monitor counts it. */
export const SNAPSHOT_SAVED_MESSAGE = 'openbao raft snapshot saved';

/**
 * Cloud-init runs this once per instance: it writes the config, the TLS
 * certificates, two scripts and three systemd units, then starts them. The
 * units run on every boot (except the last), in order:
 *
 * 1. `openbao-setup` (oneshot, idempotent): attach this node's network
 *    interface and volume (waiting while a replaced instance lets go of them),
 *    format the volume only if it has no file system, mount it, grow it to the
 *    volume's size, read the TLS key from SSM, and install Docker from the
 *    Amazon Linux repository if missing. AWS and package errors retry.
 * 2. `openbao`: the digest-pinned image with host networking, logging to
 *    CloudWatch through the awslogs driver.
 * 3. `openbao-started` (oneshot, launch only): once the API answers, complete
 *    the Auto Scaling launch hook, so an instance that never gets there is
 *    abandoned and replaced.
 *
 * And the `openbao-snapshot` timer, hourly on every node: the active node
 * logs in with its certificate (the `cert` auth role `raft-snapshot`, README
 * "Raft snapshots"), saves a Raft snapshot and uploads it to the snapshot
 * bucket, then logs `SNAPSHOT_SAVED_MESSAGE` to its log group. Standbys skip.
 *
 * The volume and the interface, and so the node's Raft state and address,
 * survive the instance.
 */
export function renderNodeUserData(args: {
  region: string;
  nodeId: string;
  volumeId: string;
  /**
   * The node's own network interface and its address. Raft remembers a peer
   * by address, so a replacement instance must come back on the same one.
   */
  networkInterfaceId: string;
  nodeIp: string;
  /** Digest-pinned (`repo@sha256:...`). */
  imageUri: string;
  logGroupName: string;
  serverConfig: string;
  caCertificatePem: string;
  nodeCertificatePem: string;
  /** SSM SecureString holding the node's TLS private key. */
  tlsKeyParameterName: string;
  /** The bucket and key prefix Raft snapshots go to. */
  snapshotBucket: string;
  snapshotPrefix: string;
}): string {
  const registry = args.imageUri.split('/')[0];
  // Nitro instances expose EBS volumes as NVMe devices named by volume ID.
  const device = `/dev/disk/by-id/nvme-Amazon_Elastic_Block_Store_${args.volumeId.replace('-', '')}`;
  // Shared by both scripts: region, retries, and the instance's identity.
  const preamble = `#!/bin/bash
set -euo pipefail
export AWS_DEFAULT_REGION=${args.region}
retry() { until "$@"; do sleep 10; done; }
# A fresh token per call: the attach loops can outlast any token.
imds() {
  local token
  token=$(curl -sf -X PUT http://169.254.169.254/latest/api/token \\
    -H 'X-aws-ec2-metadata-token-ttl-seconds: 60')
  curl -sf -H "X-aws-ec2-metadata-token: $token" \\
    "http://169.254.169.254/latest/meta-data/$1"
}
until instance_id=$(imds instance-id); do sleep 5; done`;
  return `#!/bin/bash
set -euo pipefail

install -d -m 755 ${HOST_CONFIG_DIRECTORY}
cat > ${HOST_CONFIG_DIRECTORY}/server.hcl <<'OPENBAO_CONFIG'
${args.serverConfig}OPENBAO_CONFIG
install -d -m 750 -o ${OPENBAO_UID} -g ${OPENBAO_GID} ${HOST_TLS_DIRECTORY}
cat > ${HOST_TLS_DIRECTORY}/ca.pem <<'OPENBAO_CA'
${args.caCertificatePem.trimEnd()}
OPENBAO_CA
cat > ${HOST_TLS_DIRECTORY}/node.pem <<'OPENBAO_CERT'
${args.nodeCertificatePem.trimEnd()}
OPENBAO_CERT
chown ${OPENBAO_UID}:${OPENBAO_GID} ${HOST_TLS_DIRECTORY}/*.pem

cat > ${SETUP_SCRIPT} <<'OPENBAO_SETUP'
${preamble}

interface_attached() {
  local mac
  for mac in $(imds network/interfaces/macs/); do
    [ "$(imds "network/interfaces/macs/\${mac}interface-id")" = ${args.networkInterfaceId} ] && return 0
  done
  return 1
}
# Attach calls fail while the replaced instance still holds the resource, and
# once it is attached here; either way, check again.
until interface_attached; do
  aws ec2 attach-network-interface --network-interface-id ${args.networkInterfaceId} \\
    --instance-id "$instance_id" --device-index 1 >/dev/null || sleep 10
done
until [ -e ${device} ]; do
  aws ec2 attach-volume --volume-id ${args.volumeId} \\
    --instance-id "$instance_id" --device /dev/sdf >/dev/null || sleep 10
  sleep 2
done
# amazon-ec2-net-utils configures the second interface and its routing.
until ip -4 -o addr show | grep -q "inet ${args.nodeIp}/"; do sleep 2; done

# Never format a volume that already has a file system.
if ! blkid ${device} >/dev/null; then
  mkfs.xfs -L openbao ${device}
fi
mkdir -p ${HOST_DATA_DIRECTORY}
mountpoint -q ${HOST_DATA_DIRECTORY} ||
  mount -t xfs "UUID=$(blkid -s UUID -o value ${device})" ${HOST_DATA_DIRECTORY}
xfs_growfs ${HOST_DATA_DIRECTORY} >/dev/null
chown ${OPENBAO_UID}:${OPENBAO_GID} ${HOST_DATA_DIRECTORY}
chmod 700 ${HOST_DATA_DIRECTORY}

(
  umask 077
  retry sh -c 'aws ssm get-parameter --name ${args.tlsKeyParameterName} \\
    --with-decryption --query Parameter.Value --output text \\
    > ${HOST_TLS_DIRECTORY}/node-key.pem.new'
  mv ${HOST_TLS_DIRECTORY}/node-key.pem.new ${HOST_TLS_DIRECTORY}/node-key.pem
)
chown ${OPENBAO_UID}:${OPENBAO_GID} ${HOST_TLS_DIRECTORY}/node-key.pem
chmod 400 ${HOST_TLS_DIRECTORY}/node-key.pem

# At the version this AMI's release pins.
rpm -q docker >/dev/null || retry dnf install -y docker
systemctl enable --now docker
OPENBAO_SETUP

cat > ${STARTED_SCRIPT} <<'OPENBAO_STARTED'
${preamble}

# Any HTTP answer means the server runs (uninitialized and sealed included).
until curl -s -o /dev/null --cacert ${HOST_TLS_DIRECTORY}/ca.pem \\
  --resolve ${NODE_TLS_SERVER_NAME}:${API_PORT}:127.0.0.1 \\
  https://${NODE_TLS_SERVER_NAME}:${API_PORT}/v1/sys/health; do
  sleep 5
done
# Retry transient errors: a missed completion gets a healthy node abandoned.
# Stop when no launch is pending (the hook already ended).
until result=$(aws autoscaling complete-lifecycle-action \\
  --lifecycle-hook-name ${LAUNCH_HOOK_NAME} --auto-scaling-group-name ${args.nodeId} \\
  --instance-id "$instance_id" --lifecycle-action-result CONTINUE 2>&1); do
  case "$result" in *"No active Lifecycle Action"*) break ;; esac
  sleep 10
done
OPENBAO_STARTED
cat > ${SNAPSHOT_SCRIPT} <<'OPENBAO_SNAPSHOT'
${preamble}

# Only the active node saves; a standby, or a node that can't answer, skips.
leader=$(curl -sf --cacert ${HOST_TLS_DIRECTORY}/ca.pem \\
  --resolve ${NODE_TLS_SERVER_NAME}:${API_PORT}:127.0.0.1 \\
  https://${NODE_TLS_SERVER_NAME}:${API_PORT}/v1/sys/leader) || exit 0
case "$leader" in *'"is_self":true'*) ;; *) exit 0 ;; esac

file=${HOST_DATA_DIRECTORY}/raft-snapshot.tmp
trap 'rm -f "$file"' EXIT
# A short-lived token from the node certificate, revoked once saved.
docker exec openbao sh -ec '
  BAO_TOKEN=$(bao login -method=cert -path=cert -token-only \\
    -client-cert=${NODE_TLS_DIRECTORY}/node.pem -client-key=${NODE_TLS_DIRECTORY}/node-key.pem name=raft-snapshot)
  export BAO_TOKEN
  bao operator raft snapshot save ${DATA_MOUNT_PATH}/raft-snapshot.tmp
  bao token revoke -self'
key="${args.snapshotPrefix}$(date -u +%Y/%m/%d/%H%M%SZ)-${args.nodeId}.snap"
bytes=$(stat -c %s "$file")
# Object Lock needs a checksum on every upload; the bucket's default lock
# and KMS encryption apply.
aws s3 cp "$file" "s3://${args.snapshotBucket}/$key" --only-show-errors \\
  --checksum-algorithm SHA256

stream=${args.nodeId}-snapshots
aws logs create-log-stream --log-group-name ${args.logGroupName} \\
  --log-stream-name "$stream" 2>/dev/null || true
aws logs put-log-events --log-group-name ${args.logGroupName} \\
  --log-stream-name "$stream" --log-events \\
  "[{\\"timestamp\\":$(date +%s%3N),\\"message\\":\\"${SNAPSHOT_SAVED_MESSAGE} key=$key bytes=$bytes\\"}]" >/dev/null
OPENBAO_SNAPSHOT
chmod 755 ${SETUP_SCRIPT} ${STARTED_SCRIPT} ${SNAPSHOT_SCRIPT}

cat > /etc/systemd/system/openbao-setup.service <<'OPENBAO_UNIT'
[Unit]
Description=OpenBao node volume, interface, TLS key and Docker
Wants=network-online.target
After=network-online.target

[Service]
Type=oneshot
RemainAfterExit=yes
TimeoutStartSec=infinity
Restart=on-failure
RestartSec=30
ExecStart=${SETUP_SCRIPT}

[Install]
WantedBy=multi-user.target
OPENBAO_UNIT

cat > /etc/systemd/system/openbao.service <<'OPENBAO_UNIT'
[Unit]
Description=OpenBao
Requires=openbao-setup.service
After=openbao-setup.service docker.service
Wants=docker.service
RequiresMountsFor=${HOST_DATA_DIRECTORY}

[Service]
Restart=always
RestartSec=5
ExecStartPre=-/usr/bin/docker rm -f openbao
# Pinned by digest, so a node whose image is already local still restarts
# when ECR is unreachable.
ExecStartPre=-/bin/sh -c 'aws ecr get-login-password --region ${args.region} | docker login --username AWS --password-stdin ${registry}'
ExecStartPre=-/usr/bin/docker pull ${args.imageUri}
ExecStart=/usr/bin/docker run --rm --name openbao --network host \\
  --log-driver awslogs \\
  --log-opt awslogs-region=${args.region} \\
  --log-opt awslogs-group=${args.logGroupName} \\
  --log-opt awslogs-stream=${args.nodeId} \\
  -e SKIP_CHOWN=true \\
  -e BAO_API_ADDR=https://${args.nodeIp}:${API_PORT} \\
  -e BAO_CLUSTER_ADDR=https://${args.nodeIp}:${CLUSTER_PORT} \\
  -e BAO_ADDR=https://127.0.0.1:${API_PORT} \\
  -e BAO_CACERT=${NODE_TLS_DIRECTORY}/ca.pem \\
  -e BAO_TLS_SERVER_NAME=${NODE_TLS_SERVER_NAME} \\
  -v ${HOST_DATA_DIRECTORY}:${DATA_MOUNT_PATH} \\
  -v ${HOST_CONFIG_DIRECTORY}:/openbao/config:ro \\
  -v ${HOST_TLS_DIRECTORY}:${NODE_TLS_DIRECTORY}:ro \\
  ${args.imageUri} server
ExecStop=/usr/bin/docker stop -t 30 openbao

[Install]
WantedBy=multi-user.target
OPENBAO_UNIT

cat > /etc/systemd/system/openbao-started.service <<'OPENBAO_UNIT'
[Unit]
Description=Tell Auto Scaling the OpenBao node started
Requires=openbao.service
After=openbao.service

[Service]
Type=oneshot
RemainAfterExit=yes
TimeoutStartSec=infinity
ExecStart=${STARTED_SCRIPT}
OPENBAO_UNIT

cat > /etc/systemd/system/openbao-snapshot.service <<'OPENBAO_UNIT'
[Unit]
Description=Save an OpenBao Raft snapshot to S3 (active node only)
# Never start a server an operator stopped (a restore in progress).
Requisite=openbao.service
After=openbao.service

[Service]
Type=oneshot
TimeoutStartSec=15min
ExecStart=${SNAPSHOT_SCRIPT}
OPENBAO_UNIT

cat > /etc/systemd/system/openbao-snapshot.timer <<'OPENBAO_UNIT'
[Unit]
Description=Hourly OpenBao Raft snapshot

[Timer]
OnCalendar=hourly
RandomizedDelaySec=5min

[Install]
WantedBy=timers.target
OPENBAO_UNIT

systemctl daemon-reload
systemctl enable --now openbao-snapshot.timer
systemctl enable openbao-setup.service openbao.service
# Only a launch has a hook to complete, so this one isn't enabled.
systemctl start --no-block openbao-started.service
`;
}
