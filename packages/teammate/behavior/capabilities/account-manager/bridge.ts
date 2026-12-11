/**
 * Relay bridge between the agent's own process (which holds the agent's Macro
 * key and resolves account-manager grants) and capability scripts (which hold
 * neither).
 *
 * Control routes live at `/local/account-manager/<route>` (POST JSON).
 * Managed Macro SDK traffic flows through `/local/account-manager/as/<person>/<service>/<rest>`,
 * where the agent's own process swaps the relay capability for the agent's
 * own key plus the grant that lets it act for that person.
 */
import type { Macro, MacroOpts } from '@macro-inc/sdk';
import { match } from 'ts-pattern';
import { z } from 'zod';
import type { Trace } from '../../agent/trace.ts';
import { allServices, type Hosts } from '../../context/addresses.ts';
import { MacroUserId } from '../../context/user-id.ts';
import { routeName } from './config.ts';
import { type AccountManagerRuntime, scrubErrorText } from './runtime.ts';
import {
  type AccountManagerScope,
  checkPerson,
  type GrantTarget,
  GrantTargetSchema,
  type ManagedAccountGrant,
  ManagedAccountGrantSchema,
  type ManagedAccountSummary,
  ManagedAccountSummarySchema,
  type RevokedGrant,
  RevokedGrantSchema,
  ScopeListSchema,
} from './wire.ts';

/** What the capability functions use, whether running in the agent's process or a script's. */
export type AccountManagerPorts = {
  readonly request: (
    person: string,
    scopes?: readonly AccountManagerScope[]
  ) => Promise<ManagedAccountGrant>;
  readonly status: (target: GrantTarget) => Promise<ManagedAccountGrant | null>;
  readonly list: () => Promise<readonly ManagedAccountSummary[]>;
  readonly approve: (target: GrantTarget) => Promise<ManagedAccountGrant>;
  readonly claim: (target: GrantTarget) => Promise<ManagedAccountGrant>;
  readonly decline: (target: GrantTarget) => Promise<ManagedAccountGrant>;
  readonly revoke: (target: GrantTarget) => Promise<RevokedGrant>;
  readonly ready: (person: string) => Promise<boolean>;
  readonly macroFor: (person: string) => Promise<Macro>;
};

const ControlRoute = z.enum([
  'request',
  'status',
  'list',
  'approve',
  'claim',
  'decline',
  'revoke',
  'ready',
]);
type ControlRoute = z.infer<typeof ControlRoute>;

const proxyPrefix = 'as';
const traceparentHeader = 'traceparent';

const json = (status: number, body: unknown): Response =>
  Response.json(body, { status });

const failed = (error: unknown): Response => {
  const message = error instanceof Error ? error.message : String(error);
  return json(200, { ok: false, error: scrubErrorText(message) });
};

/** Builds SDK service host URLs pointing every Macro service through this agent's managed-account proxy. */
export const managedRelayHosts = (relayUrl: string, person: string): Hosts => {
  const encoded = encodeURIComponent(person);
  const base = relayUrl.replace(/\/+$/, '');
  return Object.fromEntries(
    allServices.map((service) => [
      service,
      `${base}/local/${routeName}/${proxyPrefix}/${encoded}/${service}`,
    ])
  );
};

const decodeSegment = (segment: string): string | undefined => {
  try {
    return decodeURIComponent(segment);
  } catch {
    return undefined;
  }
};

/** Agent-side handler served on `/local/account-manager/...`. */
export const accountManagerHandler =
  (runtime: AccountManagerRuntime) =>
  async (request: Request): Promise<Response> => {
    const url = new URL(request.url);
    const segments = url.pathname.split('/').slice(3);
    const [head = '', ...tail] = segments;

    // `/local/account-manager/as/<encodedPerson>/<service>/<rest...>`
    if (head === proxyPrefix) {
      const [encodedPerson = '', service = '', ...rest] = tail;
      const person = decodeSegment(encodedPerson);
      if (person === undefined || service === '')
        return json(400, { message: 'expected /as/<person>/<service>/...' });
      return runtime.proxy({
        person,
        service,
        rest,
        search: url.search,
        request,
      });
    }

    const route = ControlRoute.safeParse(segments.join('/'));
    if (!route.success)
      return json(404, { ok: false, error: 'no such account-manager route' });
    if (request.method !== 'POST')
      return json(405, {
        ok: false,
        error: 'an account-manager control route takes POST',
      });
    const body: unknown = await request.json().catch(() => undefined);
    const parent = request.headers.get(traceparentHeader) ?? undefined;
    try {
      return await match(route.data)
        .with('request', async () => {
          const parsed = z
            .object({ person: MacroUserId, scopes: ScopeListSchema.optional() })
            .parse(body);
          return json(200, {
            ok: true,
            grant: await runtime.request(parsed.person, parsed.scopes, parent),
          });
        })
        .with('status', async () => {
          const parsed = GrantTargetSchema.parse(body);
          return json(200, {
            ok: true,
            grant: await runtime.status(parsed, parent),
          });
        })
        .with('list', async () =>
          json(200, { ok: true, accounts: await runtime.list() })
        )
        .with('approve', async () => {
          const parsed = GrantTargetSchema.parse(body);
          return json(200, {
            ok: true,
            grant: await runtime.approve(parsed, parent),
          });
        })
        .with('claim', async () => {
          const parsed = GrantTargetSchema.parse(body);
          return json(200, {
            ok: true,
            grant: await runtime.claim(parsed, parent),
          });
        })
        .with('decline', async () => {
          const parsed = GrantTargetSchema.parse(body);
          return json(200, {
            ok: true,
            grant: await runtime.decline(parsed, parent),
          });
        })
        .with('revoke', async () => {
          const parsed = GrantTargetSchema.parse(body);
          return json(200, {
            ok: true,
            revoked: await runtime.revoke(parsed, parent),
          });
        })
        .with('ready', async () => {
          const parsed = z.object({ person: MacroUserId }).parse(body);
          return json(200, {
            ok: true,
            ready: await runtime.ready(parsed.person),
          });
        })
        .exhaustive();
    } catch (error) {
      return failed(error);
    }
  };

const Failure = z.object({ ok: z.literal(false), error: z.string() });
const GrantAnswer = z.object({
  ok: z.literal(true),
  grant: ManagedAccountGrantSchema,
});
const NullableGrantAnswer = z.object({
  ok: z.literal(true),
  grant: ManagedAccountGrantSchema.nullable(),
});
const ListAnswer = z.object({
  ok: z.literal(true),
  accounts: z.array(ManagedAccountSummarySchema),
});
const RevokedAnswer = z.object({
  ok: z.literal(true),
  revoked: RevokedGrantSchema,
});
const ReadyAnswer = z.object({
  ok: z.literal(true),
  ready: z.boolean(),
});

/** Builds a `Macro` SDK client pointing at the agent relay's managed-account proxy for `person`. */
export const createManagedMacro = async ({
  person,
  ready,
  relay,
  webAppUrl,
  makeMacro,
}: {
  readonly person: string;
  readonly ready: (person: string) => Promise<boolean>;
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  readonly webAppUrl: () => Promise<string | undefined>;
  readonly makeMacro: (opts: MacroOpts) => Macro;
}): Promise<Macro> => {
  const checked = checkPerson(person);
  if (!(await ready(checked)))
    throw new Error(
      `no active account-manager access for ${checked}: check accountAccessStatus or ask them with requestAccountAccess`
    );
  const [{ url, token }, app] = await Promise.all([relay(), webAppUrl()]);
  return makeMacro({
    auth: { type: 'user', apiKey: token },
    hosts: managedRelayHosts(url, checked),
    ...(app === undefined ? {} : { webAppUrl: app }),
    traceContext: true,
  });
};

/** Script-side client: calls the agent's process over the relay; never holds the agent's key. */
export const accountManagerClient = ({
  relay,
  webAppUrl,
  keyHeader,
  send,
  trace,
  makeMacro,
}: {
  readonly relay: () => Promise<{
    readonly url: string;
    readonly token: string;
  }>;
  readonly webAppUrl: () => Promise<string | undefined>;
  readonly keyHeader: string;
  readonly send: (request: Request) => Promise<Response>;
  readonly trace: Trace;
  readonly makeMacro: (opts: MacroOpts) => Macro;
}): AccountManagerPorts => {
  const call = <Value>(
    route: ControlRoute,
    body: unknown,
    schema: z.ZodType<Value>
  ): Promise<Value> =>
    trace('account_manager.relay', async (span) => {
      span.set('account_manager.route', route);
      const { url, token } = await relay();
      const parent = span.traceparent();
      const response = await send(
        new Request(`${url}/local/${routeName}/${route}`, {
          method: 'POST',
          headers: {
            'content-type': 'application/json',
            [keyHeader]: token,
            ...(parent === undefined ? {} : { [traceparentHeader]: parent }),
          },
          body: JSON.stringify(body),
        })
      );
      const raw: unknown = await response.json().catch(() => undefined);
      const refused = Failure.safeParse(raw);
      if (refused.success) throw new Error(refused.data.error);
      const parsed = schema.safeParse(raw);
      if (!parsed.success)
        throw new Error(
          `your agent's process didn't answer (HTTP ${response.status})`
        );
      return parsed.data;
    });

  const ready = (person: string): Promise<boolean> =>
    call('ready', { person: checkPerson(person) }, ReadyAnswer).then(
      ({ ready }) => ready
    );

  return {
    request: (person, scopes) =>
      call(
        'request',
        { person: checkPerson(person), scopes },
        GrantAnswer
      ).then(({ grant }) => grant),
    status: (target) =>
      call('status', target, NullableGrantAnswer).then(({ grant }) => grant),
    list: () => call('list', {}, ListAnswer).then(({ accounts }) => accounts),
    approve: (target) =>
      call('approve', target, GrantAnswer).then(({ grant }) => grant),
    claim: (target) =>
      call('claim', target, GrantAnswer).then(({ grant }) => grant),
    decline: (target) =>
      call('decline', target, GrantAnswer).then(({ grant }) => grant),
    revoke: (target) =>
      call('revoke', target, RevokedAnswer).then(({ revoked }) => revoked),
    ready,
    macroFor: (person) =>
      createManagedMacro({ person, ready, relay, webAppUrl, makeMacro }),
  };
};
