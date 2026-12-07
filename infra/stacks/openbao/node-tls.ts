// The account vault's node TLS: one private CA per vault, kept only in Pulumi
// state, and the one certificate every node serves.
import * as aws from '@pulumi/aws';
import type * as pulumi from '@pulumi/pulumi';
import * as tls from '@pulumi/tls';
import { NODE_TLS_SERVER_NAME } from './server-config';

export function createNodeTls(args: {
  name: string;
  clusterName: string;
  stack: string;
  tags: Record<string, string>;
  provider: aws.Provider;
  parent: pulumi.Resource;
}) {
  const { name, clusterName, stack, tags, provider, parent } = args;
  const inAccount = { provider, parent };

  // TLS runs end to end: DSS to the NLB (ACM), the NLB to the node, and node to
  // node when joining. One private CA per vault, kept only in Pulumi state, and
  // one certificate every node serves. Peers verify it by name when joining;
  // the NLB doesn't verify targets. Raft traffic on the cluster port uses
  // OpenBao's own mutual TLS on top.
  const caKey = new tls.PrivateKey(
    `${name}-ca-key`,
    { algorithm: 'ECDSA', ecdsaCurve: 'P256' },
    // Replacing the CA breaks joins until every node is rolled.
    { parent, protect: true }
  );
  const caCertificate = new tls.SelfSignedCert(
    `${name}-ca`,
    {
      privateKeyPem: caKey.privateKeyPem,
      isCaCertificate: true,
      subject: { commonName: `${clusterName} node CA` },
      validityPeriodHours: 10 * 365 * 24,
      allowedUses: ['cert_signing', 'crl_signing'],
    },
    { parent, protect: true }
  );
  const nodeKey = new tls.PrivateKey(
    `${name}-node-key`,
    { algorithm: 'ECDSA', ecdsaCurve: 'P256' },
    { parent }
  );
  const nodeCertificate = new tls.LocallySignedCert(
    `${name}-node-certificate`,
    {
      certRequestPem: new tls.CertRequest(
        `${name}-node-certificate`,
        {
          privateKeyPem: nodeKey.privateKeyPem,
          subject: { commonName: NODE_TLS_SERVER_NAME },
          dnsNames: [NODE_TLS_SERVER_NAME],
        },
        { parent }
      ).certRequestPem,
      caPrivateKeyPem: caKey.privateKeyPem,
      caCertPem: caCertificate.certPem,
      validityPeriodHours: 3 * 365 * 24,
      // Reissued on the first deploy in the last 30 days; nodes pick it up when
      // rolled.
      earlyRenewalHours: 30 * 24,
      allowedUses: ['digital_signature', 'server_auth', 'client_auth'],
    },
    { parent }
  );
  // Not in user data, which anyone who can describe the instance may read.
  const nodeKeyParameter = new aws.ssm.Parameter(
    `${name}-node-key`,
    {
      name: `/openbao/${stack}/node-tls-key`,
      type: 'SecureString',
      value: nodeKey.privateKeyPem,
      tags,
    },
    inAccount
  );

  return { caCertificate, nodeCertificate, nodeKeyParameter };
}
