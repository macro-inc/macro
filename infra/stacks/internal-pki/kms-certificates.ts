import { setTimeout } from 'node:timers/promises';
import type { KMSClient } from '@aws-sdk/client-kms';
import * as pulumi from '@pulumi/pulumi';
import {
  type CertificateSigner,
  DAY_MS,
  type IssuedLeaf,
  issueLeaf,
  issueRoot,
  RENEWAL_DAYS,
} from './certificates';

const signingAlgorithm = 'ECDSA_SHA_256';
export { signingAlgorithm as KMS_SIGNING_ALGORITHM };

/** How long a key policy change may take to reach every KMS replica. */
const POLICY_PROPAGATION_MS = 5 * 60_000;

async function retryKeyPropagation<T>(request: () => Promise<T>): Promise<T> {
  // A new KMS key may not be visible to every API replica yet, and a key
  // policy that just granted this principal signing (the same deploy can
  // update it) may not have reached them either.
  const keyDelays = [250, 500, 1_000, 2_000, 4_000];
  const policyDeadline = Date.now() + POLICY_PROPAGATION_MS;
  for (;;) {
    try {
      return await request();
    } catch (error) {
      if (!(error instanceof Error)) {
        throw error;
      }
      if (error.name === 'NotFoundException' && keyDelays.length > 0) {
        await setTimeout(keyDelays.shift());
        continue;
      }
      if (
        error.name === 'AccessDeniedException' &&
        Date.now() < policyDeadline
      ) {
        await setTimeout(10_000);
        continue;
      }
      throw error;
    }
  }
}

interface KmsKey {
  keyArn: string;
  region: string;
}

class KmsSigner implements CertificateSigner {
  private readonly client: KMSClient;
  private readonly keyArn: string;

  constructor({ keyArn, region }: KmsKey) {
    const {
      KMSClient,
    }: typeof import('@aws-sdk/client-kms') = require('@aws-sdk/client-kms');
    this.client = new KMSClient({ region });
    this.keyArn = keyArn;
  }

  async getPublicKey(): Promise<Uint8Array> {
    const {
      GetPublicKeyCommand,
    }: typeof import('@aws-sdk/client-kms') = require('@aws-sdk/client-kms');
    const command = new GetPublicKeyCommand({ KeyId: this.keyArn });
    const result = await retryKeyPropagation(() => this.client.send(command));
    if (!result.PublicKey) {
      throw new Error('KMS did not return the CA public key');
    }
    return result.PublicKey;
  }

  async sign(tbs: Uint8Array): Promise<Uint8Array> {
    const {
      SignCommand,
    }: typeof import('@aws-sdk/client-kms') = require('@aws-sdk/client-kms');
    const command = new SignCommand({
      KeyId: this.keyArn,
      Message: tbs,
      MessageType: 'RAW',
      SigningAlgorithm: signingAlgorithm,
    });
    const result = await retryKeyPropagation(() => this.client.send(command));
    if (!result.Signature) {
      throw new Error('KMS did not return a certificate signature');
    }
    return result.Signature;
  }
}

interface RootInputs extends KmsKey {
  commonName: string;
}

export class KmsRootCaCert extends pulumi.dynamic.Resource {
  declare readonly certPem: pulumi.Output<string>;

  constructor(
    name: string,
    args: pulumi.Inputs & {
      keyArn: pulumi.Input<string>;
      region: pulumi.Input<string>;
      commonName: pulumi.Input<string>;
    },
    opts?: pulumi.CustomResourceOptions
  ) {
    super(
      {
        async create(inputs: RootInputs) {
          const certPem = await issueRoot(
            new KmsSigner(inputs),
            inputs.commonName,
            Date.now()
          );
          return { id: inputs.keyArn, outs: { ...inputs, certPem } };
        },
        async diff(_id: string, olds: RootInputs, news: RootInputs) {
          const replaces = (['keyArn', 'region', 'commonName'] as const).filter(
            (key) => olds[key] !== news[key]
          );
          return { changes: replaces.length > 0, replaces };
        },
      },
      name,
      { certPem: undefined, ...args },
      opts
    );
  }
}

interface LeafInputs extends KmsKey {
  identity: string;
  caCertPem: string;
  evaluationDay: number;
}

type LeafOutputs = LeafInputs & IssuedLeaf;

export function leafNeedsRenewal(expiresAt: number, evaluationDay: number) {
  return evaluationDay * DAY_MS >= expiresAt - RENEWAL_DAYS * DAY_MS;
}

const leafProvider: pulumi.dynamic.ResourceProvider = {
  async create(inputs: LeafInputs) {
    const leaf = await issueLeaf(
      new KmsSigner(inputs),
      inputs.caCertPem,
      inputs.identity,
      Date.now()
    );
    return { id: inputs.identity, outs: { ...inputs, ...leaf } };
  },
  async diff(_id: string, olds: LeafOutputs, news: LeafInputs) {
    if (olds.identity !== news.identity) {
      return { changes: true, replaces: ['identity'] };
    }
    return {
      changes:
        olds.keyArn !== news.keyArn ||
        olds.region !== news.region ||
        olds.caCertPem !== news.caCertPem ||
        leafNeedsRenewal(olds.expiresAt, news.evaluationDay),
    };
  },
  async update(_id: string, olds: LeafOutputs, news: LeafInputs) {
    // Keep the key on renewal so the certificate and key never need to be
    // changed in separate Doppler writes.
    const leaf = await issueLeaf(
      new KmsSigner(news),
      news.caCertPem,
      news.identity,
      Date.now(),
      olds.privateKeyPem
    );
    return { outs: { ...news, ...leaf } };
  },
};

export class KmsSignedLeafCert extends pulumi.dynamic.Resource {
  declare readonly certPem: pulumi.Output<string>;
  declare readonly privateKeyPem: pulumi.Output<string>;

  constructor(
    name: string,
    args: {
      keyArn: pulumi.Input<string>;
      region: pulumi.Input<string>;
      caCertPem: pulumi.Input<string>;
      identity: pulumi.Input<string>;
    }
  ) {
    super(
      leafProvider,
      name,
      {
        ...args,
        // A daily input makes Pulumi evaluate the renewal date even when all
        // certificate settings are the same.
        evaluationDay: Math.floor(Date.now() / DAY_MS),
        certPem: undefined,
        privateKeyPem: undefined,
        expiresAt: undefined,
      },
      { additionalSecretOutputs: ['privateKeyPem'] }
    );
  }
}
