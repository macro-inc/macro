/** The Raft volume in the container (legacy: EFS; account vault: EBS); the upstream entrypoint owns `/openbao/file`. */
export const DATA_MOUNT_PATH = '/openbao/file';
export const API_PORT = 8200;
/** Raft and request forwarding between nodes, over OpenBao's own mTLS. */
export const CLUSTER_PORT = 8201;
/** EC2 tag every node of one vault carries; `retry_join` discovers peers by it. */
export const CLUSTER_TAG_KEY = 'openbao-cluster';
/** Where a node's TLS files are mounted in the container. */
export const NODE_TLS_DIRECTORY = '/openbao/tls';
/** The name every node's certificate carries; peers verify it when joining. */
export const NODE_TLS_SERVER_NAME = 'node.openbao.internal';
/** Where `image/Dockerfile` puts the AWS KMS seal plugin; outside the volume. */
export const PLUGIN_DIRECTORY = '/usr/lib/openbao/plugins';
const KMS_AWS_PLUGIN_COMMAND = 'openbao-plugin-kms-aws';
// The linux_amd64 binary of the openbao/openbao-plugins `kms-aws-v0.1.1`
// release, which the plugin image in `image/Dockerfile` contains.
const KMS_AWS_PLUGIN_SHA256 =
  '0dffe0a159a5bdbeb147a892595fe517de858f48a99a64f33fabc775af0eec76';

/**
 * The server HCL. The upstream image's entrypoint writes `BAO_LOCAL_CONFIG` to
 * `/openbao/config/local.json`, which the HCL parser reads as HCL.
 *
 * Request duration, Raft layout and the redacted `passwords` audit device match
 * the Passwords local stack config (landing with Passwords); its hosted
 * provisioning will refuse a vault without that audit device. The seal is AWS
 * KMS, never the local static seal.
 */
export function renderServerConfig(args: {
  apiAddress: string;
  region: string;
  sealKeyArn: string;
}): string {
  return `ui = false
disable_mlock = true
log_format = "json"
default_max_request_duration = "90s"
api_addr = "${args.apiAddress}"
cluster_addr = "https://127.0.0.1:8201"

# TLS terminates at the internal ALB; only its security group reaches this port.
listener "tcp" {
  address = "0.0.0.0:${API_PORT}"
  tls_disable = true
}

storage "raft" {
  path = "${DATA_MOUNT_PATH}/data"
  node_id = "macro-dev"
}

${renderSealAndAudit(args)}`;
}

/**
 * The server HCL for one node of the account vault's Raft cluster. TLS runs on
 * the node itself (the NLB's target group is TLS too), and nodes find each other
 * by their EC2 tag (`auto_join`, which finds peers' primary addresses; the API
 * listens on every address, so joining works through them). The node's own
 * addresses come from `BAO_API_ADDR` and `BAO_CLUSTER_ADDR`, which its systemd
 * unit sets to the node interface's pinned address (`node-bootstrap.ts`).
 */
export function renderClusterServerConfig(args: {
  nodeId: string;
  region: string;
  sealKeyArn: string;
  /** The `openbao-cluster` tag value every node of this vault carries. */
  clusterTag: string;
}): string {
  return `ui = false
disable_mlock = true
# OpenBao 2.5+ enables read-enabled standbys by default, which re-sync every
# namespace and identity on each commit and reject write paths on standbys.
disable_standby_reads = true
log_format = "json"
default_max_request_duration = "90s"

listener "tcp" {
  address = "0.0.0.0:${API_PORT}"
  cluster_address = "0.0.0.0:${CLUSTER_PORT}"
  tls_cert_file = "${NODE_TLS_DIRECTORY}/node.pem"
  tls_key_file = "${NODE_TLS_DIRECTORY}/node-key.pem"
  tls_min_version = "tls12"
}

storage "raft" {
  path = "${DATA_MOUNT_PATH}/data"
  node_id = "${args.nodeId}"

  # Every node tries to join whichever tagged node leads; a node that already
  # holds Raft data (its volume outlives the instance) just rejoins.
  retry_join {
    auto_join = "provider=aws region=${args.region} tag_key=${CLUSTER_TAG_KEY} tag_value=${args.clusterTag} addr_type=private_v4"
    auto_join_scheme = "https"
    auto_join_port = ${API_PORT}
    leader_tls_servername = "${NODE_TLS_SERVER_NAME}"
    leader_ca_cert_file = "${NODE_TLS_DIRECTORY}/ca.pem"
  }
}

${renderSealAndAudit(args)}`;
}

function renderSealAndAudit(args: { region: string; sealKeyArn: string }) {
  return `# OpenBao 2.7 no longer builds in the AWS KMS seal; it is an external plugin
# baked into our image. No download: the task has no route to a registry.
plugin_directory = "${PLUGIN_DIRECTORY}"

plugin "kms" "awskms" {
  command = "${KMS_AWS_PLUGIN_COMMAND}"
  sha256sum = "${KMS_AWS_PLUGIN_SHA256}"
}

seal "awskms" {
  region = "${args.region}"
  kms_key_id = "${args.sealKeyArn}"
}

audit "file" "passwords" {
  options {
    file_path = "stdout"
    log_raw = "false"
  }
}
`;
}
