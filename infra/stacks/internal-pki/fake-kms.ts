import { generateKeyPairSync, sign } from 'node:crypto';
import type { CertificateSigner } from './certificates';

/** In-memory stand-in for the KMS GetPublicKey and Sign results. */
export class FakeKmsSigner implements CertificateSigner {
  private readonly key = generateKeyPairSync('ec', { namedCurve: 'P-256' });

  async getPublicKey(): Promise<Uint8Array> {
    return this.key.publicKey.export({ type: 'spki', format: 'der' });
  }

  async sign(tbs: Uint8Array): Promise<Uint8Array> {
    return sign('sha256', tbs, this.key.privateKey);
  }
}
