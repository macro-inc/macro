// Pipe the disposable credentials to macro_rpc's ignored KMS interop test.
import { issueLeaf, issueRoot } from './certificates';
import { FakeKmsSigner } from './fake-kms';

const signer = new FakeKmsSigner();
const issuedAt = Date.now();
const ca = await issueRoot(signer, 'Internal RPC CA (test)', issuedAt);

async function credentials(identity: string) {
  const leaf = await issueLeaf(signer, ca, identity, issuedAt);
  return {
    INTERNAL_RPC_CERTIFICATE: leaf.certPem,
    INTERNAL_RPC_PRIVATE_KEY: leaf.privateKeyPem,
    INTERNAL_RPC_CA_BUNDLE: ca,
  };
}

const [server, client] = await Promise.all([
  credentials('spiffe://macro.com/test/server'),
  credentials('spiffe://macro.com/test/client'),
]);
console.log(JSON.stringify({ server, client }));
