/**
 * The account manager area's context: in the agent's own process, serves
 * `/local/account-manager/...` on the relay and talks directly to Macro with
 * the agent's own API key (acting for a managed person by naming the grant);
 * in a script's process, talks to that route through the relay without ever
 * touching the agent's key. The only file of the area that touches `fetch`.
 */
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import {
  type AccountManagerGrant,
  Macro,
  type MacroOpts,
} from '@macro-inc/sdk';
import { type Base, macroKey } from '../../context/index.ts';
import { errorClass } from '../../context/log.ts';
import { keyHeader } from '../../context/relay.ts';
import {
  type AccountManagerPorts,
  accountManagerClient,
  accountManagerHandler,
  createManagedMacro,
} from './bridge.ts';
import {
  legacyTokensDirectory,
  logStream,
  owner,
  routeName,
} from './config.ts';
import {
  type AccountManagerBackend,
  type AccountManagerLogEntry,
  accountManagerRuntime,
  type GrantSnapshot,
} from './runtime.ts';
import { SdkApiErrorSchema } from './wire.ts';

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
    scopes,
  ] = await Promise.all([
    grant.managed(),
    grant.manager(),
    grant.status(),
    grant.requestedBy(),
    grant.createdAt(),
    grant.expiresAt(),
    grant.claimedAt(),
    grant.lastUsedAt(),
    grant.scopes(),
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
    scopes,
  };
};

/** Thin adapter over `@macro-inc/sdk`'s `macro.accountManagers`. */
export const sdkAccountManagerBackend = (
  macro: () => Promise<Macro>
): AccountManagerBackend => ({
  me: async () => (await (await macro()).users.me()).id,
  askToManage: async (person, scopes) => {
    const client = await macro();
    return snapshotOf(
      await client.accountManagers.askToManage(client.users.byId(person), {
        scopes,
      })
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
    await client.accountManagers.byId(grantId).approve();
  },
  decline: async (grantId) => {
    const client = await macro();
    await client.accountManagers.byId(grantId).decline();
  },
  accept: async (grantId) => {
    const client = await macro();
    await client.accountManagers.byId(grantId).accept();
  },
  revoke: async (grantId) => {
    const client = await macro();
    try {
      await client.accountManagers.byId(grantId).revoke();
      return 'revoked';
    } catch (error) {
      if (statusOf(error) === 409) return 'already_ended';
      throw error;
    }
  },
});

/**
 * Deletes `state/run/account-manager/tokens`, where runtimes before delegation
 * kept claimed tokens. The process holds no token now. `state/run` is never
 * committed, so this is a runtime cleanup, not a brain migration.
 */
export const removeLegacyTokens = ({
  disk,
  state,
  join,
}: Pick<Base, 'disk' | 'state' | 'join'>): Promise<void> =>
  disk.remove(join(state.run(owner), legacyTokensDirectory));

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
  const cleanUp = async (): Promise<void> => {
    try {
      await removeLegacyTokens(base);
    } catch (error) {
      log({ op: 'cleanup', outcome: 'failed', error: errorClass(error) });
    }
  };
  void cleanUp();
  const runtime = accountManagerRuntime({
    backend: sdkAccountManagerBackend(base.macro),
    apiKey: () => base.credentials.get(macroKey),
    hosts: side.hosts,
    send: (request) => fetch(request),
    trace: base.trace,
    log,
  });
  side.serve(routeName, accountManagerHandler(runtime));
  return {
    accountManager: {
      request: (person, scopes) => runtime.request(person, scopes),
      status: (target) => runtime.status(target),
      list: () => runtime.list(),
      approve: (target) => runtime.approve(target),
      claim: (target) => runtime.claim(target),
      decline: (target) => runtime.decline(target),
      revoke: (target) => runtime.revoke(target),
      ready: (person) => runtime.ready(person),
      macroFor: (person) =>
        createManagedMacro({
          person,
          ready: runtime.ready,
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
