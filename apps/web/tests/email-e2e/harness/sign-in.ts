/**
 * What the authentication service's link callback leaves for a finished
 * sign-in, for stand-ins that record one in its stead.
 */
import { createHash, randomBytes } from 'node:crypto';

/**
 * A token for the browser that consented, as the callback returns it in the
 * `token` query parameter, and the SQL value of the digest it stores on the
 * attempt (`completion_digest`). `/email/init` refuses the attempt without
 * the token.
 */
export function signInCompletion(): { token: string; digestSql: string } {
  const secret = randomBytes(32);
  const digest = createHash('sha256').update(secret).digest('hex');
  return {
    token: secret.toString('base64url'),
    digestSql: `'\\x${digest}'::bytea`,
  };
}
