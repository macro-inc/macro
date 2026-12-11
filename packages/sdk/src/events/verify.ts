/**
 * Verify a Macro webhook signature.
 *
 * Macro signs deliveries as `X-Macro-Signature: v1=<hex>` where the digest is
 * HMAC-SHA256 over `"{timestamp}.{rawBody}"` keyed by the webhook's signing
 * secret (see the `X-Macro-Timestamp` header).
 */
export async function verifySignature(opts: {
  secret: string;
  timestamp: string;
  rawBody: string;
  signature: string;
}): Promise<boolean> {
  const presented = signatureBytes(opts.signature);
  if (!presented) return false;

  const enc = new TextEncoder();
  const key = await crypto.subtle.importKey(
    'raw',
    enc.encode(opts.secret),
    { name: 'HMAC', hash: 'SHA-256' },
    false,
    ['verify'],
  );

  // `verify` compares in constant time; comparing hex strings would not.
  return crypto.subtle.verify(
    'HMAC',
    key,
    presented,
    enc.encode(`${opts.timestamp}.${opts.rawBody}`),
  );
}

/** The 32 digest bytes of a `v1=<64 hex>` header, or undefined if malformed. */
function signatureBytes(
  signature: string,
): Uint8Array<ArrayBuffer> | undefined {
  const hex = /^v1=([0-9a-f]{64})$/.exec(signature)?.[1];
  if (!hex) return undefined;
  const bytes = new Uint8Array(32);
  for (let index = 0; index < bytes.length; index++)
    bytes[index] = Number.parseInt(hex.slice(index * 2, index * 2 + 2), 16);
  return bytes;
}
