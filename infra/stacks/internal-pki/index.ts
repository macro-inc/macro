import * as pulumi from '@pulumi/pulumi';
import * as tls from '@pulumi/tls';
import * as doppler from '@pulumiverse/doppler';

type RpcService =
  | 'authentication-service'
  | 'email-service'
  | 'calendar-service'
  | 'document-storage-service'
  | 'agent-harness-service'
  | 'search-processing-service'
  | 'slack-import-worker';

const dopplerProjects: Record<RpcService, string> = {
  'authentication-service': 'authentication-service',
  'email-service': 'email-service',
  'calendar-service': 'calendar-service',
  'document-storage-service': 'cloud-storage-service',
  'agent-harness-service': 'agent-harness-service',
  'search-processing-service': 'search-processing-service',
  'slack-import-worker': 'slack-import-worker',
};

const stack = pulumi.getStack();
if (stack !== 'dev' && stack !== 'prod') {
  throw new Error('internal-pki requires a dev or prod stack');
}
const environment = stack === 'prod' ? 'prd' : 'dev';
const hoursPerDay = 24;

const caKey = new tls.PrivateKey(
  'internal-rpc-ca-key',
  { algorithm: 'ECDSA', ecdsaCurve: 'P256' },
  { protect: true }
);
const ca = new tls.SelfSignedCert(
  'internal-rpc-ca',
  {
    privateKeyPem: caKey.privateKeyPem,
    subject: { commonName: `Internal RPC CA (${environment})` },
    isCaCertificate: true,
    allowedUses: ['cert_signing', 'crl_signing'],
    validityPeriodHours: 5 * 365 * hoursPerDay,
  },
  { protect: true }
);

for (const [service, project] of Object.entries(dopplerProjects)) {
  const identity = `spiffe://macro.com/${environment}/${service}`;
  const key = new tls.PrivateKey(`${service}-rpc-key`, {
    algorithm: 'ECDSA',
    ecdsaCurve: 'P256',
  });
  const request = new tls.CertRequest(`${service}-rpc-request`, {
    privateKeyPem: key.privateKeyPem,
    uris: [identity],
  });
  const leaf = new tls.LocallySignedCert(`${service}-rpc-leaf`, {
    certRequestPem: request.certRequestPem,
    caPrivateKeyPem: caKey.privateKeyPem,
    caCertPem: ca.certPem,
    validityPeriodHours: 365 * hoursPerDay,
    earlyRenewalHours: 60 * hoursPerDay,
    allowedUses: ['digital_signature', 'client_auth', 'server_auth'],
  });

  const credentials = {
    INTERNAL_RPC_CERTIFICATE: leaf.certPem,
    INTERNAL_RPC_PRIVATE_KEY: key.privateKeyPem,
    INTERNAL_RPC_CA_BUNDLE: ca.certPem,
  };
  for (const [name, value] of Object.entries(credentials)) {
    new doppler.Secret(`${service}-${name}`, {
      project,
      config: environment,
      name,
      value: pulumi.secret(value),
    });
  }
}
