/**
 * A flow's cookie jar: the cookies your own signed-in browser holds for the
 * flow's hosts, taken so a run can sign in a context of its own without a
 * password (headless password logins meet human checks). A jar is a
 * credential: kept encrypted in the `run` bucket (never committed), with
 * its expiry, and never logged. Pure: what to keep and until when.
 */
import { z } from 'zod';

/** A cookie as Playwright's storage state has it. */
export type JarCookie = {
  readonly name: string;
  readonly value: string;
  readonly domain: string;
  readonly path: string;
  /** Seconds since the epoch; -1 for a session cookie. */
  readonly expires: number;
  readonly httpOnly: boolean;
  readonly secure: boolean;
  readonly sameSite: 'Strict' | 'Lax' | 'None';
};

export const JarCookieSchema: z.ZodType<JarCookie> = z.object({
  name: z.string(),
  value: z.string(),
  domain: z.string(),
  path: z.string(),
  expires: z.number(),
  httpOnly: z.boolean(),
  secure: z.boolean(),
  sameSite: z.enum(['Strict', 'Lax', 'None']),
});

/** A jar as it is kept, before encryption. */
export type Jar = {
  readonly cookies: readonly JarCookie[];
  /** When the first cookie with an expiry runs out. */
  readonly expiresAt?: string;
};

export const JarSchema: z.ZodType<Jar> = z.object({
  cookies: z.array(JarCookieSchema),
  expiresAt: z.string().optional(),
});

/** Whether a cookie's domain is one of the hosts or a parent of one (`.example.com` for `app.example.com`). */
const covers = (domain: string, host: string): boolean => {
  const bare = domain.replace(/^\./, '');
  return host === bare || host.endsWith(`.${bare}`);
};

/** The cookies a flow's jar keeps: only those its hosts are sent. */
export const jarOf = (
  cookies: readonly JarCookie[],
  hosts: readonly string[]
): Jar => {
  const kept = cookies.filter((cookie) =>
    hosts.some((host) => covers(cookie.domain, host))
  );
  const expiring = kept
    .map(({ expires }) => expires)
    .filter((expires) => expires > 0);
  const first = expiring.length === 0 ? undefined : Math.min(...expiring);
  return {
    cookies: kept,
    ...(first === undefined
      ? {}
      : {
          expiresAt: Temporal.Instant.fromEpochMilliseconds(
            Math.floor(first * 1000)
          ).toString(),
        }),
  };
};

/** Whether a jar can still sign a run in at `now`. */
export const jarFresh = (jar: Jar, now: Temporal.Instant): boolean =>
  jar.cookies.length > 0 &&
  (jar.expiresAt === undefined ||
    Temporal.Instant.compare(Temporal.Instant.from(jar.expiresAt), now) > 0);

/** Whether a page's URL is the flow's login page: same origin and path, any query. */
export const atLoginUrl = (url: string, loginUrl: string): boolean => {
  if (!URL.canParse(url) || !URL.canParse(loginUrl)) return false;
  const page = new URL(url);
  const login = new URL(loginUrl);
  return page.origin === login.origin && page.pathname === login.pathname;
};
