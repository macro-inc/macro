/**
 * The account manager area's context: in the agent's own process, holds the
 * private token store, serves `/local/account-manager/...` on the relay, and
 * talks directly to Macro with the agent's own API key; in a script's process,
 * talks to that route through the relay without ever touching a managed token.
 * The only file of the area that touches `node:crypto` or `fetch`.
 */
import { createHash } from 'node:crypto';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import {
  type AccountManagerGrant,
  Macro,
  type MacroOpts,
} from '@macro-inc/sdk';
import type { KnownSecret } from '../../agent/pi/scrub.ts';
import type { Base } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import {
  type AccountManagerPorts,
  accountManagerClient,
  accountManagerHandler,
  createManagedMacro,
} from './bridge.ts';
import { logStream, owner, routeName, tokensDirectory } from './config.ts';
import {
  type AccountManagerBackend,
  type AccountManagerLogEntry,
  accountManagerRuntime,
  type GrantSnapshot,
} from './runtime.ts';
import { type TokenStore, tokenStore } from './store.ts';
import { SdkApiErrorSchema } from './wire.ts';

const sha256 = (value: string): string =>
  createHash('sha256').update(value).digest('hex');

const statusOf = (error: unknown): number | undefined => {
  const parsed = SdkApiErrorSchema.safeParse(error);
  return parsed.success ? parsed.data.status : undefined;
};

const snapshotOf = async (
  grant: AccountManagerGrant
): Promise<GrantSnapshot> => {
  const [
    managed,
    manager,
    status,
    requestedBy,
    createdAt,
    expiresAt,
    claimedAt,
    lastUsedAt,
  ] = await Promise.all([
    grant.managed(),
    grant.manager(),
    grant.status(),
    grant.requestedBy(),
    grant.createdAt(),
    grant.expiresAt(),
    grant.claimedAt(),
    grant.lastUsedAt(),
  ]);
  return {
    id: grant.id,
    managedUserId: managed.id,
    managerUserId: manager.id,
    status,
    requestedBy,
    createdAt,
    expiresAt: expiresAt ?? null,
    claimedAt: claimedAt ?? null,
    lastUsedAt: lastUsedAt ?? null,
  };
};

/** Thin adapter over `@macro-inc/sdk`'s `macro.accountManagers`. */
export const sdkAccountManagerBackend = (
  macro: () => Promise<Macro>
): AccountManagerBackend => ({
  askToManage: async (person) => {
    const client = await macro();
    return snapshotOf(
      await client.accountManagers.askToManage(client.users.byId(person))
    );
  },
  between: async (person) => {
    const client = await macro();
    const grant = await client.accountManagers.between(
      client.users.byId(person)
    );
    return grant === undefined ? undefined : snapshotOf(grant);
  },
  byId: async (grantId) => {
    const client = await macro();
    try {
      return await snapshotOf(client.accountManagers.byId(grantId));
    } catch (error) {
      if (statusOf(error) === 404) return undefined;
      throw error;
    }
  },
  approve: async (grantId) => {
    const client = await macro();
    const grant = client.accountManagers.byId(grantId);
    await grant.approve();
    return snapshotOf(grant);
  },
  decline: async (grantId) => {
    const client = await macro();
    const grant = client.accountManagers.byId(grantId);
    await grant.decline();
    return snapshotOf(grant);
  },
  claimToken: async (grantId) => {
    const client = await macro();
    const grant = client.accountManagers.byId(grantId);
    const token = await grant.claimToken();
    const snapshot = await snapshotOf(grant);
    return { grant: snapshot, token };
  },
  revoke: async (grantId) => {
    const client = await macro();
    const grant = client.accountManagers.byId(grantId);
    try {
      await grant.revoke();
      return await snapshotOf(grant);
    } catch (error) {
      if (statusOf(error) === 409) return 'already_ended';
      throw error;
    }
  },
});

/** The private directory holding claimed tokens under `state/run/account-manager/tokens`. */
export const tokensDirectoryOf = ({
  state,
  join,
}: Pick<Base, 'state' | 'join'>): string =>
  join(state.run(owner), tokensDirectory);

/** Builds the agent-side token store for `base`. */
const makeStore = (base: Base): TokenStore =>
  tokenStore({
    disk: base.disk,
    directory: tokensDirectoryOf(base),
    join: base.join,
    hash: sha256,
  });

/** Every claimed account-manager token held by this process, for transcript scrubbing (`heldSecrets`). */
export const accountManagerSecrets = async (
  base: Base
): Promise<readonly KnownSecret[]> =>
  base.side.kind === 'agent' ? makeStore(base).secrets() : [];

const makeMacro = (opts: MacroOpts): Macro => new Macro(opts);

const makePorts = (
  base: Base
): { readonly accountManager: AccountManagerPorts } => {
  const webAppUrl = async (): Promise<string | undefined> =>
    (await base.macro()).webAppUrl;
  const side = base.side;
  if (side.kind === 'script')
    return {
      accountManager: accountManagerClient({
        relay: base.relay,
        webAppUrl,
        keyHeader,
        send: (request) => fetch(request),
        trace: base.trace,
        makeMacro,
      }),
    };

  const log = (entry: AccountManagerLogEntry) => {
    base.log.event(logStream, entry).catch(() => undefined);
  };
  const store = makeStore(base);
  const runtime = accountManagerRuntime({
    backend: sdkAccountManagerBackend(base.macro),
    store,
    hosts: side.hosts,
    send: (request) => fetch(request),
    clock: base.clock,
    trace: base.trace,
    log,
  });
  side.serve(routeName, accountManagerHandler(runtime));
  return {
    accountManager: {
      request: (person) => runtime.request(person),
      status: (target) => runtime.status(target),
      list: () => runtime.list(),
      approve: (target) => runtime.approve(target),
      claim: (target) => runtime.claim(target),
      decline: (target) => runtime.decline(target),
      revoke: (target) => runtime.revoke(target),
      hasToken: (person) => runtime.hasToken(person),
      macroFor: (person) =>
        createManagedMacro({
          person,
          hasToken: runtime.hasToken,
          relay: base.relay,
          webAppUrl,
          makeMacro,
        }),
    },
  };
};

/** One set of ports per context, so the agent registers one relay handler per process. */
const made = new WeakMap<Base, ReturnType<typeof makePorts>>();

export const accountManagerPorts = (base: Base) => {
  const known = made.get(base);
  if (known !== undefined) return known;
  const ports = makePorts(base);
  made.set(base, ports);
  return ports;
};

/** What the account manager area adds to the agent's context. */
export const accountManagerContext = (base: Base) =>
  behavior<Base>().decorate(accountManagerPorts(base));

export type AccountManagerContext = ContextOf<
  ReturnType<typeof accountManagerContext>
>;
