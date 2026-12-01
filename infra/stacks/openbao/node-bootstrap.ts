// First-boot script for an account vault node (EC2 user data). It holds no
// secrets: user data is readable by anyone who can describe the instance, so
// the node's TLS key comes from an SSM SecureString instead.
import {
  API_PORT,
  CLUSTER_PORT,
  DATA_MOUNT_PATH,
  NODE_TLS_DIRECTORY,
  NODE_TLS_SERVER_NAME,
} from './server-config';
import { OPENBAO_GID, OPENBAO_UID } from './constants';

/** Where the node's EBS volume is mounted on the host. */
export const HOST_DATA_DIRECTORY = '/var/lib/openbao';
const HOST_CONFIG_DIRECTORY = '/etc/openbao/config';
const HOST_TLS_DIRECTORY = '/etc/openbao/tls';

/**
 * Runs once per instance (cloud-init). In order:
 * 1. Attach this node's volume and network interface, waiting while a replaced
 *    instance lets go of them.
 * 2. Format it on first use only, then mount it by UUID.
 * 3. Write the server config and TLS files.
 * 4. Install Docker from the Amazon Linux repository (S3 gateway endpoint).
 * 5. Run the digest-pinned image under systemd with host networking, logging to
 *    CloudWatch through the awslogs driver.
 *
 * The data volume and the interface, and so the node's Raft state and address,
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
}): string {
  const registry = args.imageUri.split('/')[0];
  // Nitro instances expose EBS volumes as NVMe devices named by volume ID.
  const device = `/dev/disk/by-id/nvme-Amazon_Elastic_Block_Store_${args.volumeId.replace('-', '')}`;
  return `#!/bin/bash
set -euo pipefail
export AWS_DEFAULT_REGION=${args.region}

imds_token=$(curl -sf -X PUT http://169.254.169.254/latest/api/token \\
  -H 'X-aws-ec2-metadata-token-ttl-seconds: 300')
imds() {
  curl -sf -H "X-aws-ec2-metadata-token: $imds_token" \\
    "http://169.254.169.254/latest/meta-data/$1"
}
instance_id=$(imds instance-id)
# Transient AWS or repository errors retry rather than leave a dead node.
retry() { until "$@"; do sleep 10; done; }

# 1. The volume and the node's network interface stay attached to the
#    instance this one replaces until that one has terminated.
until aws ec2 attach-network-interface \\
  --network-interface-id ${args.networkInterfaceId} \\
  --instance-id "$instance_id" --device-index 1 >/dev/null; do
  sleep 10
done
until aws ec2 attach-volume --volume-id ${args.volumeId} \\
  --instance-id "$instance_id" --device /dev/sdf >/dev/null; do
  sleep 10
done
until [ -e ${device} ]; do sleep 2; done
# amazon-ec2-net-utils configures the second interface and its routing.
until ip -4 -o addr show | grep -q "inet ${args.nodeIp}/"; do sleep 2; done

# 2. Never format a volume that already has a file system.
if ! blkid ${device} >/dev/null; then
  mkfs.xfs -L openbao ${device}
fi
uuid=$(blkid -s UUID -o value ${device})
mkdir -p ${HOST_DATA_DIRECTORY}
echo "UUID=$uuid ${HOST_DATA_DIRECTORY} xfs defaults,nofail 0 2" >> /etc/fstab
mount ${HOST_DATA_DIRECTORY}
chown ${OPENBAO_UID}:${OPENBAO_GID} ${HOST_DATA_DIRECTORY}
chmod 700 ${HOST_DATA_DIRECTORY}

# 3. Config and TLS. Only the key is secret.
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
(
  umask 077
  retry sh -c 'aws ssm get-parameter --name ${args.tlsKeyParameterName} \\
    --with-decryption --query Parameter.Value --output text \\
    > ${HOST_TLS_DIRECTORY}/node-key.pem'
)
chown ${OPENBAO_UID}:${OPENBAO_GID} ${HOST_TLS_DIRECTORY}/*.pem
chmod 400 ${HOST_TLS_DIRECTORY}/node-key.pem

# 4. Docker, at the version this AMI's release pins.
retry dnf install -y docker
systemctl enable --now docker

# 5. The server.
cat > /etc/systemd/system/openbao.service <<OPENBAO_UNIT
[Unit]
Description=OpenBao
After=docker.service local-fs.target
Requires=docker.service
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
systemctl daemon-reload
systemctl enable --now openbao
`;
}
