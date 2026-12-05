/**
 * The agent's own MCP servers: remote ones (streamable HTTP, https) it added
 * itself, listed in its repository's `config/mcp.json`. The file names each
 * server's address and, when it needs one, the vault item whose field goes
 * in an auth header: never a value, and only an item whose site is the
 * server's. The agent's process reads the file on every request, so a
 * server added in a wake can be used in that wake.
 */
import { z } from 'zod';

/** A server's name: what `own` calls it by, and what the guards see. */
export const ownName = /^[a-z0-9][a-z0-9-]{0,39}$/;

/** Names the agent can't take: its own capability server and the computer's desktop server. */
export const reservedNames: readonly string[] = ['capabilities', 'desktop'];

export const OwnAuth = z.strictObject({
  /** The header the value goes in. */
  header: z.string().regex(/^[A-Za-z0-9-]{1,64}$/),
  /** Put before the value with a space: `Bearer`. */
  scheme: z
    .string()
    .regex(/^[A-Za-z]{1,32}$/)
    .optional(),
  /** The vault item's name: one usable to the agent. */
  item: z.string().min(1),
  /** Its field: a login's `password`, or an API credential's `secret` or `key`. */
  field: z.enum(['password', 'secret', 'key']),
});
export type OwnAuth = z.infer<typeof OwnAuth>;

export const OwnServer = z.strictObject({
  url: z.url({ protocol: /^https$/ }),
  /** What it is for, in a few words: what `servers` shows. */
  description: z.string().min(1).max(200),
  auth: OwnAuth.optional(),
});
export type OwnServer = z.infer<typeof OwnServer>;

export const OwnServers = z.strictObject({
  servers: z.record(z.string().regex(ownName), OwnServer),
});
export type OwnServers = z.infer<typeof OwnServers>;

/** The relay's list of the agent's own servers: names and what each is for. */
export const OwnServersListed = z.array(
  z.object({ name: z.string(), description: z.string() })
);

/** The file's servers; no file means none. A file that isn't one throws, naming it. */
export const parseOwnServers = (
  text: string | undefined,
  path: string
): OwnServers => {
  if (text === undefined || text.trim() === '') return { servers: {} };
  const wrong = (why: string) =>
    new Error(`${path} isn't a list of your MCP servers: ${why}`);
  let json: unknown;
  try {
    json = JSON.parse(text);
  } catch {
    throw wrong('not JSON');
  }
  const parsed = OwnServers.safeParse(json);
  if (!parsed.success)
    throw wrong(
      parsed.error.issues
        .map((issue) => `${issue.path.join('.')}: ${issue.message}`)
        .join('; ')
    );
  return parsed.data;
};

/** The file's text with the server added (or replaced). */
export const withServer = (
  current: OwnServers,
  name: string,
  server: OwnServer
): string =>
  `${JSON.stringify({ servers: { ...current.servers, [name]: server } }, null, 2)}\n`;

/** The file's text without the server. */
export const withoutServer = (current: OwnServers, name: string): string =>
  `${JSON.stringify(
    {
      servers: Object.fromEntries(
        Object.entries(current.servers).filter(([each]) => each !== name)
      ),
    },
    null,
    2
  )}\n`;

/** Why a name can't be the agent's own server's: badly formed, reserved, or one the owner's connections already use. */
export const nameProblem = (
  name: string,
  taken: readonly string[]
): string | undefined => {
  if (!ownName.test(name))
    return `name: "${name}" is lowercase letters, digits and dashes, at most 40`;
  if (reservedNames.includes(name)) return `name: "${name}" is reserved`;
  if (taken.includes(name))
    return `name: "${name}" is already one of your owner's connections or your computer's servers: use that one`;
  return undefined;
};

/** The header a server's auth makes from the vault's value. */
export const authHeader = (
  auth: OwnAuth,
  value: string
): Readonly<Record<string, string>> => ({
  [auth.header]: auth.scheme === undefined ? value : `${auth.scheme} ${value}`,
});

/** The vault, as far as reading an own server's auth value needs it. */
export type HeaderVault = {
  readonly team: () => Promise<string>;
  /** Items by name: id, name, kind, its site's address, and whether the agent may use it. */
  readonly find: (
    teamId: string,
    name: string
  ) => Promise<
    readonly {
      readonly id: string;
      readonly name: string;
      readonly kind: string;
      readonly url: string | null;
      readonly usable: boolean;
    }[]
  >;
  /** One field's value, disclosed for a request header; throws when refused. */
  readonly disclose: (
    teamId: string,
    itemId: string,
    kind: string,
    field: OwnAuth['field']
  ) => Promise<string>;
};

/** Whether `host` is an IP literal, which no vault item's site can vouch for. */
const isAddress = (host: string): boolean =>
  host.startsWith('[') || /^[\d.]+$/.test(host);

/**
 * Whether the server is the item's own site: its host, or a subdomain of
 * it (an item for `linear.app` serves `mcp.linear.app`; one for
 * `victim.vercel.app` never serves `evil.vercel.app`). The owner set the
 * item's address, so it is the one trusted; an IP address never matches.
 */
export const sameSite = (
  itemUrl: string | null,
  serverUrl: string
): boolean => {
  if (itemUrl === null || !URL.canParse(itemUrl) || !URL.canParse(serverUrl))
    return false;
  const item = new URL(itemUrl).hostname.toLowerCase();
  const server = new URL(serverUrl).hostname.toLowerCase();
  if (item === '' || isAddress(item) || isAddress(server)) return false;
  return server === item || server.endsWith(`.${item}`);
};

/**
 * The value an own server's auth header carries: the field of the one
 * usable vault item of exactly that name whose site is the server's. Each
 * refusal says what to fix.
 */
export const authValue = async (
  vault: HeaderVault,
  auth: OwnAuth,
  serverUrl: string
): Promise<string> => {
  const teamId = await vault.team();
  const named = (await vault.find(teamId, auth.item)).filter(
    (hit) => hit.name === auth.item
  );
  const [item, ...more] = named;
  if (item === undefined) throw new Error(`no vault item "${auth.item}"`);
  if (more.length > 0)
    throw new Error(
      `${named.length} vault items are named "${auth.item}": rename one so the name is the item`
    );
  if (!item.usable)
    throw new Error(
      `the vault item "${auth.item}" isn't usable yet: ask your owner with requestSecretAccess`
    );
  if (!sameSite(item.url, serverUrl))
    throw new Error(
      `the vault item "${auth.item}" is for ${item.url ?? 'no site'}, not this server's site: name an item whose address is the server's host or a parent of it`
    );
  return vault.disclose(teamId, item.id, item.kind, auth.field);
};
