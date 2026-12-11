/**
 * Whether a presented secret equals the expected one, in time that does not
 * depend on where they differ. Web Crypto only: the worker runs without
 * `nodejs_compat`. Hashing first gives equal lengths without leaking the
 * secret's length.
 */
export async function sameSecret(
  given: string,
  expected: string
): Promise<boolean> {
  const digest = async (value: string) =>
    new Uint8Array(
      await crypto.subtle.digest('SHA-256', new TextEncoder().encode(value))
    );
  const [a, b] = await Promise.all([digest(given), digest(expected)]);
  let difference = 0;
  for (let index = 0; index < a.length; index++)
    difference |= a[index]! ^ b[index]!;
  return difference === 0;
}
