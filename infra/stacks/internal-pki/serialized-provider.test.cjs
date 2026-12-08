const assert = require('node:assert/strict');
const { createPrivateKey, X509Certificate } = require('node:crypto');
const { compileFunction } = require('node:vm');

// Pulumi serializes provider code under Node. Exercise the serialized code,
// as opposed to directly invoking the same helpers the Bun tests call.
process.env.TS_NODE_COMPILER = require.resolve('typescript6');
process.env.TS_NODE_COMPILER_OPTIONS = JSON.stringify({
  module: 'CommonJS',
  moduleResolution: 'node',
  ignoreDeprecations: '6.0',
  rootDir: __dirname,
});
require('ts-node/register/transpile-only');

const pulumi = require('@pulumi/pulumi');
const { KmsRootCaCert, KmsSignedLeafCert } = require('./kms-certificates.ts');
const { DAY_MS, RENEWAL_DAYS } = require('./certificates.ts');
const { FakeKmsSigner } = require('./fake-kms.ts');

const signer = new FakeKmsSigner();
const providers = new Map();
const keyArn = 'mock-kms-key';
const region = 'us-east-1';
let getPublicKeyCalls = 0;

class GetPublicKeyCommand {
  constructor(input) {
    this.input = input;
  }
}

class SignCommand {
  constructor(input) {
    this.input = input;
  }
}

class KMSClient {
  constructor(options) {
    assert.equal(options.region, region);
  }

  async send(command) {
    assert.equal(command.input.KeyId, keyArn);
    if (command instanceof GetPublicKeyCommand) {
      getPublicKeyCalls += 1;
      if (getPublicKeyCalls === 1) {
        const error = new Error('new KMS key is still propagating');
        error.name = 'NotFoundException';
        throw error;
      }
      return { PublicKey: await signer.getPublicKey() };
    }
    assert.ok(command instanceof SignCommand);
    assert.equal(command.input.MessageType, 'RAW');
    assert.equal(command.input.SigningAlgorithm, 'ECDSA_SHA_256');
    return { Signature: await signer.sign(command.input.Message) };
  }
}

function loadProvider(serialized) {
  // The source is Pulumi's serialization of this test's own provider.
  const providerModule = { exports: {} };
  const run = compileFunction(serialized, ['exports', 'require']);
  run(providerModule.exports, (name) =>
    name === '@aws-sdk/client-kms'
      ? { KMSClient, GetPublicKeyCommand, SignCommand }
      : require(name)
  );
  return providerModule.exports.handler();
}

pulumi.runtime.setMocks(
  {
    newResource({ name, inputs, type }) {
      if (type === 'pulumi-nodejs:dynamic:Resource') {
        assert.ok(inputs.__provider);
        providers.set(name, loadProvider(inputs.__provider));
      }
      return {
        id: name,
        state: { ...inputs, certPem: 'mock-certificate' },
      };
    },
    call() {
      throw new Error('unexpected provider call');
    },
  },
  'internal-pki',
  'dev',
  true
);

pulumi.runtime
  .runInPulumiStack(async () => {
    const caArgs = { keyArn, region, commonName: 'RPC test' };
    const identity = 'spiffe://macro.com/dev/authentication-service';
    const root = new KmsRootCaCert('rpc-ca', caArgs);
    const leaf = new KmsSignedLeafCert('auth-leaf', {
      keyArn,
      region,
      identity,
      caCertPem: root.certPem,
    });
    await leaf.certPem.promise();
    const issuedRoot = await providers.get('rpc-ca').create(caArgs);
    assert.equal(getPublicKeyCalls, 2);
    const ca = new X509Certificate(issuedRoot.outs.certPem);
    const leafProvider = providers.get('auth-leaf');
    const leafArgs = {
      keyArn,
      region,
      identity,
      caCertPem: issuedRoot.outs.certPem,
      evaluationDay: Math.floor(Date.now() / DAY_MS),
    };
    const { id, outs } = await leafProvider.create(leafArgs);
    assert.ok(new X509Certificate(outs.certPem).verify(ca.publicKey));

    const renewalDay = Math.ceil(outs.expiresAt / DAY_MS) - RENEWAL_DAYS;
    const beforeRenewal = await leafProvider.diff(id, outs, {
      ...leafArgs,
      evaluationDay: renewalDay - 1,
    });
    assert.equal(beforeRenewal.changes, false);
    const renewalArgs = { ...leafArgs, evaluationDay: renewalDay };
    const readyToRenew = await leafProvider.diff(id, outs, renewalArgs);
    assert.equal(readyToRenew.changes, true);
    const renewed = await leafProvider.update(id, outs, renewalArgs);
    const renewedCert = new X509Certificate(renewed.outs.certPem);
    assert.ok(renewedCert.verify(ca.publicKey));
    assert.ok(renewedCert.checkPrivateKey(createPrivateKey(outs.privateKeyPem)));
    console.log('Serialized Pulumi providers issued and verified a leaf with fake KMS');
  })
  .catch((error) => {
    console.error(error);
    process.exitCode = 1;
  });
