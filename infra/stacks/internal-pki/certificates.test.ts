import { expect, test } from 'bun:test';
import { createPrivateKey, X509Certificate } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { AltName, BasicConstraints, Certificate, ExtKeyUsage } from 'pkijs';
import { DAY_MS, issueLeaf, issueRoot } from './certificates';
import { dopplerProjects } from './doppler-projects';
import { FakeKmsSigner } from './fake-kms';
import { leafNeedsRenewal } from './kms-certificates';

const issuedAt = Date.parse('2030-01-01T00:00:00Z');
const identity = 'spiffe://macro.com/dev/authentication-service';

test('the KMS root and leaf have the required signatures and extensions', async () => {
  const signer = new FakeKmsSigner();
  const caCertPem = await issueRoot(signer, 'Internal RPC CA (dev)', issuedAt);
  const leaf = await issueLeaf(signer, caCertPem, identity, issuedAt);

  const root = new X509Certificate(caCertPem);
  const leafCert = new X509Certificate(leaf.certPem);
  expect(root.verify(root.publicKey)).toBe(true);
  expect(leafCert.issuer).toBe(root.subject);
  expect(leafCert.verify(root.publicKey)).toBe(true);
  expect(leafCert.checkPrivateKey(createPrivateKey(leaf.privateKeyPem))).toBe(
    true
  );
  const validFrom = issuedAt - 5 * 60 * 1000;
  expect(Date.parse(root.validFrom)).toBe(validFrom);
  expect(Date.parse(leafCert.validFrom)).toBe(validFrom);
  expect(Date.parse(root.validTo) - validFrom).toBe(5 * 365 * DAY_MS);
  expect(leaf.expiresAt - validFrom).toBe(365 * DAY_MS);

  const rootExtensions = Certificate.fromBER(root.raw).extensions;
  const constraints = rootExtensions?.find(
    ({ extnID }) => extnID === '2.5.29.19'
  );
  expect(constraints?.critical).toBe(true);
  const basicConstraints = constraints?.parsedValue;
  expect(basicConstraints).toBeInstanceOf(BasicConstraints);
  expect(basicConstraints?.cA).toBe(true);
  expect(basicConstraints?.pathLenConstraint).toBe(0);

  const leafExtensions = Certificate.fromBER(leafCert.raw).extensions;
  const san = leafExtensions?.find(
    ({ extnID }) => extnID === '2.5.29.17'
  )?.parsedValue;
  expect(san).toBeInstanceOf(AltName);
  expect(san?.altNames).toEqual([{ type: 6, value: identity }]);
  const eku = leafExtensions?.find(
    ({ extnID }) => extnID === '2.5.29.37'
  )?.parsedValue;
  expect(eku).toBeInstanceOf(ExtKeyUsage);
  expect(eku?.keyPurposes).toEqual(['1.3.6.1.5.5.7.3.1', '1.3.6.1.5.5.7.3.2']);
});

test('a leaf renews at 60 days with its existing key', async () => {
  const signer = new FakeKmsSigner();
  const ca = await issueRoot(signer, 'Internal RPC CA (dev)', issuedAt);
  const leaf = await issueLeaf(signer, ca, identity, issuedAt);
  const renewAt = leaf.expiresAt - 60 * DAY_MS;
  const renewalDay = Math.ceil(renewAt / DAY_MS);
  expect(leafNeedsRenewal(leaf.expiresAt, renewalDay - 1)).toBe(false);
  expect(leafNeedsRenewal(leaf.expiresAt, renewalDay)).toBe(true);

  const renewed = await issueLeaf(
    signer,
    ca,
    identity,
    renewAt,
    leaf.privateKeyPem
  );
  expect(renewed.expiresAt).toBe(renewAt - 5 * 60 * 1000 + 365 * DAY_MS);
  expect(renewed.certPem).not.toBe(leaf.certPem);
  expect(
    new X509Certificate(renewed.certPem).checkPrivateKey(
      createPrivateKey(leaf.privateKeyPem)
    )
  ).toBe(true);
});

test('a leaf requires the root signing key and enough remaining CA validity', async () => {
  const signer = new FakeKmsSigner();
  const ca = await issueRoot(signer, 'Internal RPC CA (dev)', issuedAt);
  await expect(
    issueLeaf(new FakeKmsSigner(), ca, identity, issuedAt)
  ).rejects.toThrow('configured CA key');
  await expect(
    issueLeaf(signer, ca, identity, issuedAt + 5 * 365 * DAY_MS - DAY_MS)
  ).rejects.toThrow('full leaf lifetime');
});

type InternalRpcOwner = {
  identity: string;
  doppler_project: string;
  binaries: string[];
};

type ServiceInventory = {
  services: Record<
    string,
    {
      bootstrap_pending?: string | null;
      deploy_enabled?: boolean;
      internal_rpc?: InternalRpcOwner[];
    }
  >;
};

test('PKI leaf identities and Doppler projects match active services-config.json declarations', () => {
  const inventoryPath = resolve(
    import.meta.dir,
    '../../../.github/services-config.json'
  );
  const inventory = JSON.parse(
    readFileSync(inventoryPath, 'utf8')
  ) as ServiceInventory;

  const inventoryPairs: [string, string][] = [];
  const seenIdentities = new Set<string>();
  for (const service of Object.values(inventory.services)) {
    if (service.bootstrap_pending != null || service.deploy_enabled === false) {
      continue;
    }
    for (const owner of service.internal_rpc ?? []) {
      expect(seenIdentities.has(owner.identity)).toBe(false);
      seenIdentities.add(owner.identity);
      inventoryPairs.push([owner.identity, owner.doppler_project]);
    }
  }

  const pkiPairs = Object.entries(dopplerProjects).sort(([a], [b]) =>
    a.localeCompare(b)
  );
  inventoryPairs.sort(([a], [b]) => a.localeCompare(b));

  expect(pkiPairs).toEqual(inventoryPairs);
});
