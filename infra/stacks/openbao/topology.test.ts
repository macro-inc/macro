import { describe, expect, mock, test } from 'bun:test';

// Avoid the shared barrel's pre-existing ESM cycle; only `stack` is read.
mock.module('../../packages/shared', () => ({ stack: 'dev' }));
const { renderNodeUserData } = await import('./node-bootstrap');
const { renderClusterServerConfig } = await import('./server-config');
const {
  nodeAddress,
  parseInstanceType,
  parseNodeCount,
  parseReplicaRegion,
  parseSnapshotRetentionDays,
  parseVpcCidr,
  zoneIndexForNode,
} = await import('./topology');

describe('account vault topology', () => {
  test('accepts only an odd Raft quorum of one to five nodes', () => {
    expect([1, 3, 5].map(parseNodeCount)).toEqual([1, 3, 5]);
    for (const nodeCount of [0, 2, 4, 6, 7, -1, 1.5, Number.NaN]) {
      expect(() => parseNodeCount(nodeCount)).toThrow('openbao:nodeCount');
    }
  });

  test('takes a 10.x.0.0/16 and nothing else', () => {
    expect(parseVpcCidr('10.89.0.0/16')).toBe('10.89');
    for (const cidr of ['10.89.0.0/20', '192.168.0.0/16', '10.89.1.0/16']) {
      expect(() => parseVpcCidr(cidr)).toThrow('openbao:vpcCidr');
    }
  });

  test('accepts only x86_64 Nitro instance types', () => {
    expect(parseInstanceType('t3.small')).toBe('t3.small');
    expect(parseInstanceType('m7i-flex.large')).toBe('m7i-flex.large');
    for (const instanceType of ['t4g.small', 't2.micro', 'm7g.large', 'm7i']) {
      expect(() => parseInstanceType(instanceType)).toThrow(
        'openbao:instanceType'
      );
    }
  });

  test('takes a replica region other than the stack region, or none', () => {
    expect(parseReplicaRegion('us-west-2', 'us-east-1')).toBe('us-west-2');
    expect(parseReplicaRegion(undefined, 'us-east-1')).toBeUndefined();
    for (const region of ['us-east-1', 'uswest2', 'us-west-2a', '']) {
      expect(() => parseReplicaRegion(region, 'us-east-1')).toThrow(
        'openbao:replicaRegion'
      );
    }
  });

  test('locks snapshots for whole days, at least one and at most a year', () => {
    expect([1, 30, 365].map(parseSnapshotRetentionDays)).toEqual([1, 30, 365]);
    for (const days of [0, -1, 1.5, 366, Number.NaN]) {
      expect(() => parseSnapshotRetentionDays(days)).toThrow(
        'openbao:snapshotRetentionDays'
      );
    }
  });

  test('pins node addresses clear of the reserved ones', () => {
    expect(nodeAddress('10.89', 2, 4)).toBe('10.89.2.14');
  });

  test('spreads three nodes over three zones, one each', () => {
    expect([0, 1, 2].map((index) => zoneIndexForNode(index, 3))).toEqual([
      0, 1, 2,
    ]);
    expect([0, 1, 2, 3, 4].map((index) => zoneIndexForNode(index, 3))).toEqual([
      0, 1, 2, 0, 1,
    ]);
  });
});

describe('node server config', () => {
  const config = renderClusterServerConfig({
    nodeId: 'openbao-dev-1',
    region: 'us-east-1',
    sealKeyArn: 'arn:aws:kms:us-east-1:169344408001:key/synthetic',
    clusterTag: 'openbao-dev',
  });

  test('serves TLS on the node and joins peers by tag over verified TLS', () => {
    expect(config).toContain('node_id = "openbao-dev-1"');
    expect(config).toContain('tls_cert_file = "/openbao/tls/node.pem"');
    expect(config).not.toContain('tls_disable');
    expect(config).toContain(
      'auto_join = "provider=aws region=us-east-1 tag_key=openbao-cluster tag_value=openbao-dev addr_type=private_v4"'
    );
    expect(config).toContain('auto_join_scheme = "https"');
    expect(config).toContain('leader_tls_servername = "node.openbao.internal"');
    expect(config).toContain('leader_ca_cert_file = "/openbao/tls/ca.pem"');
  });

  test('keeps the KMS seal plugin, its checksum and the redacted audit device', () => {
    expect(config).toContain('seal "awskms"');
    expect(config).toContain(
      'kms_key_id = "arn:aws:kms:us-east-1:169344408001:key/synthetic"'
    );
    expect(config).toMatch(/sha256sum = "[0-9a-f]{64}"/);
    expect(config).toContain('audit "file" "passwords"');
    expect(config).toContain('log_raw = "false"');
    expect(config).not.toContain('plugin_auto_download');
  });
});

describe('node user data', () => {
  const userData = renderNodeUserData({
    region: 'us-east-1',
    nodeId: 'openbao-dev-0',
    volumeId: 'vol-0123456789abcdef0',
    networkInterfaceId: 'eni-0123456789abcdef0',
    nodeIp: '10.89.0.10',
    imageUri:
      '169344408001.dkr.ecr.us-east-1.amazonaws.com/openbao-dev@sha256:abc',
    logGroupName: 'openbao-dev',
    serverConfig: 'ui = false\n',
    caCertificatePem: 'CA PEM\n',
    nodeCertificatePem: 'NODE PEM\n',
    tlsKeyParameterName: '/openbao/dev/node-tls-key',
    snapshotBucket: 'openbao-dev-raft-snapshots-169344408001-us-east-1',
    snapshotPrefix: 'raft/',
  });

  test('attaches its own volume and formats it only when empty', () => {
    expect(userData).toContain('--volume-id vol-0123456789abcdef0');
    expect(userData).toContain(
      '/dev/disk/by-id/nvme-Amazon_Elastic_Block_Store_vol0123456789abcdef0'
    );
    expect(userData).toMatch(/if ! blkid .*\n\s+mkfs\.xfs/);
  });

  test('advertises its own interface, whose address survives the instance', () => {
    expect(userData).toContain('--network-interface-id eni-0123456789abcdef0');
    expect(userData).toContain('-e BAO_API_ADDR=https://10.89.0.10:8200');
    expect(userData).toContain('-e BAO_CLUSTER_ADDR=https://10.89.0.10:8201');
  });

  test('reads the TLS key from SSM, never from user data', () => {
    expect(userData).toContain(
      'aws ssm get-parameter --name /openbao/dev/node-tls-key \\\n    --with-decryption'
    );
    expect(userData).not.toContain('PRIVATE KEY');
  });

  test('runs the image by digest with host networking and awslogs', () => {
    expect(userData).toContain(
      '--password-stdin 169344408001.dkr.ecr.us-east-1.amazonaws.com'
    );
    expect(userData).toContain('--network host \\\n  --log-driver awslogs');
    expect(userData).toContain('--log-opt awslogs-stream=openbao-dev-0');
    expect(userData).toContain(
      '169344408001.dkr.ecr.us-east-1.amazonaws.com/openbao-dev@sha256:abc server'
    );
  });

  test('sets the node up on every boot and completes its launch hook once OpenBao answers', () => {
    expect(userData).toContain('WantedBy=multi-user.target');
    expect(userData).toContain('Requires=openbao-setup.service');
    expect(userData).toContain('xfs_growfs /var/lib/openbao');
    expect(userData).toContain('rpm -q docker >/dev/null ||');
    expect(userData).toContain(
      '--lifecycle-hook-name openbao-started --auto-scaling-group-name openbao-dev-0'
    );
    expect(userData).not.toContain('/etc/fstab');
  });

  test('saves an hourly Raft snapshot on the active node only, with a certificate login', () => {
    expect(userData).toContain('OnCalendar=hourly');
    expect(userData).toContain('Requisite=openbao.service');
    expect(userData).toContain('systemctl enable --now openbao-snapshot.timer');
    expect(userData).toContain(
      `case "$leader" in *'"is_self":true'*) ;; *) exit 0 ;; esac`
    );
    expect(userData).toContain(
      'bao login -method=cert -path=cert -token-only \\\n    -client-cert=/openbao/tls/node.pem -client-key=/openbao/tls/node-key.pem name=raft-snapshot'
    );
    expect(userData).toContain('bao token revoke -self');
    expect(userData).not.toContain('BAO_TOKEN=s.');
  });

  test('uploads under the prefix with a checksum, then logs the saved event', () => {
    expect(userData).toContain(
      'key="raft/$(date -u +%Y/%m/%d/%H%M%SZ)-openbao-dev-0.snap"'
    );
    expect(userData).toContain(
      'aws s3 cp "$file" "s3://openbao-dev-raft-snapshots-169344408001-us-east-1/$key" --only-show-errors \\\n  --checksum-algorithm SHA256'
    );
    expect(userData).toContain(
      '\\"message\\":\\"openbao raft snapshot saved key=$key bytes=$bytes\\"'
    );
    expect(userData).toContain('--log-stream-name "$stream"');
    expect(userData).toContain('stream=openbao-dev-0-snapshots');
  });
});
