import {
  createHash,
  createPrivateKey,
  createPublicKey,
  generateKeyPairSync,
  randomBytes,
  X509Certificate,
} from 'node:crypto';
import type {
  Certificate,
  Extension,
  PublicKeyInfo,
  RelativeDistinguishedNames,
} from 'pkijs';

// Load these by package name in the dynamic provider process. Capturing the
// modules' exports would ask Pulumi to serialize their package internals.
function asn1(): typeof import('asn1js') {
  return require('asn1js');
}

function x509(): typeof import('pkijs') {
  return require('pkijs');
}

const dayMillis = 24 * 60 * 60 * 1000;
const CLOCK_SKEW_MS = 5 * 60 * 1000;
const ROOT_DAYS = 5 * 365;
const LEAF_DAYS = 365;
const renewalDays = 60;
export { dayMillis as DAY_MS, renewalDays as RENEWAL_DAYS };
const ECDSA_SHA256 = '1.2.840.10045.4.3.2';

export interface CertificateSigner {
  /** The public key as DER SubjectPublicKeyInfo. */
  getPublicKey(): Promise<Uint8Array>;
  /** Sign the DER TBSCertificate with ECDSA and SHA-256. */
  sign(tbs: Uint8Array): Promise<Uint8Array>;
}

export interface IssuedLeaf {
  certPem: string;
  privateKeyPem: string;
  expiresAt: number;
}

function subject(commonName: string): RelativeDistinguishedNames {
  const { Utf8String } = asn1();
  const { AttributeTypeAndValue, RelativeDistinguishedNames } = x509();
  return new RelativeDistinguishedNames({
    typesAndValues: [
      new AttributeTypeAndValue({
        type: '2.5.4.3',
        value: new Utf8String({ value: commonName }),
      }),
    ],
  });
}

function extension(
  extnID: string,
  value: { toBER(sizeOnly?: boolean): ArrayBuffer },
  critical = false
): Extension {
  const { Extension } = x509();
  return new Extension({ extnID, critical, extnValue: value.toBER(false) });
}

function keyIdentifier(publicKey: PublicKeyInfo): ArrayBuffer {
  // RFC 5280 method 1 hashes the public-key bits, rather than the SPKI.
  return Uint8Array.from(
    createHash('sha1')
      .update(publicKey.subjectPublicKey.valueBlock.valueHexView)
      .digest()
  ).buffer;
}

async function signedCertificate(
  signer: CertificateSigner,
  fields: ConstructorParameters<typeof Certificate>[0],
  validFrom: number,
  validityDays: number
): Promise<X509Certificate> {
  const { BitString, Integer } = asn1();
  const { AlgorithmIdentifier, Certificate, Time } = x509();
  const algorithm = new AlgorithmIdentifier({ algorithmId: ECDSA_SHA256 });
  const serial = new Uint8Array(16);
  serial.set(randomBytes(15), 1);
  serial[0] = 1;
  const certificate = new Certificate({
    ...fields,
    version: 2,
    serialNumber: new Integer({ valueHex: serial.buffer }),
    signature: algorithm,
    signatureAlgorithm: algorithm,
    notBefore: new Time({ value: new Date(validFrom) }),
    notAfter: new Time({
      value: new Date(validFrom + validityDays * dayMillis),
    }),
  });

  const [tbs] = certificate.toSchema(true).valueBlock.value;
  const signature = Uint8Array.from(
    await signer.sign(new Uint8Array(tbs.toBER(false)))
  );
  certificate.signatureValue = new BitString({ valueHex: signature.buffer });
  return new X509Certificate(
    Buffer.from(certificate.toSchema(true).toBER(false))
  );
}

export async function issueRoot(
  signer: CertificateSigner,
  commonName: string,
  issuedAt: number
): Promise<string> {
  const { BitString, OctetString } = asn1();
  const { BasicConstraints, PublicKeyInfo } = x509();
  const name = subject(commonName);
  const publicKeyInfo = PublicKeyInfo.fromBER(await signer.getPublicKey());
  const certificate = await signedCertificate(
    signer,
    {
      issuer: name,
      subject: name,
      subjectPublicKeyInfo: publicKeyInfo,
      extensions: [
        extension(
          '2.5.29.19',
          new BasicConstraints({ cA: true, pathLenConstraint: 0 }).toSchema(),
          true
        ),
        // keyCertSign and cRLSign are bits 5 and 6 of the key-usage bit string.
        extension(
          '2.5.29.15',
          new BitString({
            valueHex: Uint8Array.of(0x06).buffer,
            unusedBits: 1,
          }),
          true
        ),
        extension(
          '2.5.29.14',
          new OctetString({ valueHex: keyIdentifier(publicKeyInfo) })
        ),
      ],
    },
    issuedAt - CLOCK_SKEW_MS,
    ROOT_DAYS
  );
  if (!certificate.verify(certificate.publicKey)) {
    throw new Error('KMS did not sign the root with its public key');
  }
  return certificate.toString();
}

export async function issueLeaf(
  signer: CertificateSigner,
  caCertPem: string,
  identity: string,
  issuedAt: number,
  existingPrivateKeyPem?: string
): Promise<IssuedLeaf> {
  const { BitString, OctetString } = asn1();
  const {
    AltName,
    AuthorityKeyIdentifier,
    BasicConstraints,
    Certificate,
    ExtKeyUsage,
    GeneralName,
    PublicKeyInfo,
  } = x509();
  const ca = new X509Certificate(caCertPem);
  const validFrom = issuedAt - CLOCK_SKEW_MS;
  if (
    validFrom < Date.parse(ca.validFrom) ||
    validFrom + LEAF_DAYS * dayMillis > Date.parse(ca.validTo)
  ) {
    throw new Error('the internal RPC CA cannot cover a full leaf lifetime');
  }
  const issuer = Certificate.fromBER(ca.raw);
  const privateKey = existingPrivateKeyPem
    ? createPrivateKey(existingPrivateKeyPem)
    : generateKeyPairSync('ec', { namedCurve: 'P-256' }).privateKey;
  const publicKeyInfo = PublicKeyInfo.fromBER(
    createPublicKey(privateKey).export({ type: 'spki', format: 'der' })
  );
  const certificate = await signedCertificate(
    signer,
    {
      issuer: issuer.subject,
      subject: subject(identity),
      subjectPublicKeyInfo: publicKeyInfo,
      extensions: [
        extension('2.5.29.19', new BasicConstraints({ cA: false }).toSchema()),
        // digitalSignature is bit 0 of the key-usage bit string.
        extension(
          '2.5.29.15',
          new BitString({
            valueHex: Uint8Array.of(0x80).buffer,
            unusedBits: 7,
          }),
          true
        ),
        extension(
          '2.5.29.17',
          new AltName({
            altNames: [new GeneralName({ type: 6, value: identity })],
          }).toSchema()
        ),
        extension(
          '2.5.29.37',
          new ExtKeyUsage({
            keyPurposes: ['1.3.6.1.5.5.7.3.1', '1.3.6.1.5.5.7.3.2'],
          }).toSchema()
        ),
        extension(
          '2.5.29.35',
          new AuthorityKeyIdentifier({
            keyIdentifier: new OctetString({
              valueHex: keyIdentifier(issuer.subjectPublicKeyInfo),
            }),
          }).toSchema()
        ),
      ],
    },
    validFrom,
    LEAF_DAYS
  );
  if (!certificate.verify(ca.publicKey)) {
    throw new Error('KMS did not sign the leaf with the configured CA key');
  }
  return {
    certPem: certificate.toString(),
    privateKeyPem: privateKey
      .export({ type: 'pkcs8', format: 'pem' })
      .toString(),
    expiresAt: Date.parse(certificate.validTo),
  };
}
