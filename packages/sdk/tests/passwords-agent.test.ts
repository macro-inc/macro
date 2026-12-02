import { afterEach, describe, expect, test } from 'bun:test';
import { PasswordItem } from '../src/entities/passwords/item';
import { Macro } from '../src/macro';
import { MacroApiError } from '../src/utils';

const originalFetch = globalThis.fetch;
afterEach(() => {
  globalThis.fetch = originalFetch;
});

const TEAM = '0198a4cc-e138-7670-a308-a6b766602701';
const ITEM = '0198a4cc-e138-7670-a308-a6b766602702';
const WAKE = '0198a4cc-e138-7670-a308-a6b766602703';
const RUN = '0198a4cc-e138-7670-a308-a6b766602704';
const OPERATION = '0198a4cc-e138-7670-a308-a6b766602705';

type Sent = {
  method: string;
  url: string;
  headers: Record<string, string>;
  body: unknown;
};

function macroAnswering(status: number, answer: unknown) {
  const sent: Sent[] = [];
  globalThis.fetch = (async (input) => {
    const request = input instanceof Request ? input : new Request(input);
    const text = await request.clone().text();
    const headers: Record<string, string> = {};
    request.headers.forEach((value, name) => {
      headers[name] = value;
    });
    sent.push({
      method: request.method,
      url: request.url,
      headers,
      body: text === '' ? undefined : JSON.parse(text),
    });
    return Response.json(answer, { status });
  }) as typeof fetch;
  const macro = new Macro({
    auth: { type: 'user', apiKey: 'agent-key' },
    hosts: { storage: 'https://storage.example.test' },
  });
  return { macro, sent };
}

const access = {
  status: 'usable',
  useBasis: 'creator_grant',
  canUpdate: true,
  canSetTotp: true,
  permissionRevision: 1,
  pendingRequestId: null,
};

describe('agent vault credentials', () => {
  test('fetches a credential for a wake with the delivery header', async () => {
    const { macro, sent } = macroAnswering(200, {
      value: 'xoxb-1',
      version: 3,
      use: { hosts: ['slack.com'], scheme: 'bearer' },
    });
    const team = macro.teams.byId(TEAM);
    const vault = macro.passwords.forAgent(team, { wake: WAKE });
    const item = PasswordItem.byId(macro._client, team, { wake: WAKE }, ITEM);

    const fetched = await vault.fetchCredential(
      item,
      { kind: 'api', field: 'secret' },
      { hosts: ['slack.com'], scheme: 'bearer' },
    );

    expect(fetched).toEqual({
      value: 'xoxb-1',
      version: 3,
      use: { hosts: ['slack.com'], scheme: 'bearer' },
    });
    expect(sent).toHaveLength(1);
    expect(sent[0]?.method).toBe('POST');
    expect(sent[0]?.url).toBe(
      `https://storage.example.test/passwords/agent/teams/${TEAM}/items/${ITEM}/credential`,
    );
    expect(sent[0]?.headers['x-macro-credential-delivery']).toBe('1');
    expect(sent[0]?.headers['x-macro-passwords']).toBe('1');
    expect(sent[0]?.headers['x-macro-agent-session-id']).toBe(WAKE);
    expect(sent[0]?.headers['x-macro-agent-run-id']).toBeUndefined();
    expect(sent[0]?.body).toEqual({
      field: { kind: 'api', field: 'secret' },
      use: { hosts: ['slack.com'], scheme: 'bearer' },
    });
  });

  test('fetches a credential between wakes under the run id only', async () => {
    const { macro, sent } = macroAnswering(200, {
      value: 'k',
      version: 1,
      use: { hosts: ['api.example.com'], scheme: { header: 'X-Api-Key' } },
    });
    const team = macro.teams.byId(TEAM);
    const vault = macro.passwords.forAgent(team, { runId: RUN });
    const item = PasswordItem.byId(macro._client, team, { runId: RUN }, ITEM);

    await vault.fetchCredential(item, { kind: 'login', field: 'password' });

    expect(sent[0]?.headers['x-macro-agent-run-id']).toBe(RUN);
    expect(sent[0]?.headers['x-macro-agent-session-id']).toBeUndefined();
    expect(sent[0]?.headers['x-macro-credential-delivery']).toBe('1');
    expect(sent[0]?.body).toEqual({
      field: { kind: 'login', field: 'password' },
      use: null,
    });
  });

  test('surfaces the vault refusal code and retry hint', async () => {
    const { macro } = macroAnswering(429, {
      code: 'rate_limited',
      retryAfterMs: 5000,
    });
    const team = macro.teams.byId(TEAM);
    const vault = macro.passwords.forAgent(team, { runId: RUN });
    const item = PasswordItem.byId(macro._client, team, { runId: RUN }, ITEM);

    const refused = await vault
      .fetchCredential(item, { kind: 'api', field: 'secret' })
      .catch((error: unknown) => error);

    expect(refused).toBeInstanceOf(MacroApiError);
    expect(refused instanceof MacroApiError && refused.status).toBe(429);
    expect(refused instanceof MacroApiError && refused.data).toEqual({
      code: 'rate_limited',
      retryAfterMs: 5000,
    });
  });

  test('a run-attributed item has no wake-only methods', () => {
    const { macro } = macroAnswering(200, {});
    const team = macro.teams.byId(TEAM);
    const item = PasswordItem.byId(macro._client, team, { runId: RUN }, ITEM);

    // @ts-expect-error A run id attributes only credential fetches.
    const refused = () => item.disclose({ kind: 'api', field: 'secret' });
    const vault = macro.passwords.forAgent(team, { runId: RUN });
    // @ts-expect-error The run-attributed vault has no search.
    const search = () => vault.search();

    // `bun run check` enforces the expected errors; these are never called.
    void refused;
    void search;
  });

  test('pins a use on create and reads it back from the hit', async () => {
    const { macro, sent } = macroAnswering(201, {
      item: {
        id: ITEM,
        name: 'Slack bot token',
        kind: 'api',
        url: null,
        version: 1,
        access,
        credentialUse: { hosts: ['slack.com'], scheme: 'bearer' },
      },
      version: 1,
    });
    const vault = macro.passwords.forAgent(macro.teams.byId(TEAM), {
      wake: WAKE,
    });

    const item = await vault.create({
      name: 'Slack bot token',
      secret: { kind: 'api', secret: 'xoxb-1' },
      use: { hosts: ['slack.com'], scheme: 'bearer' },
      operationId: OPERATION,
    });

    expect(item.credentialUse).toEqual({
      hosts: ['slack.com'],
      scheme: 'bearer',
    });
    expect(sent[0]?.headers['x-macro-credential-delivery']).toBeUndefined();
    expect(sent[0]?.body).toEqual({
      operationId: OPERATION,
      name: 'Slack bot token',
      url: null,
      secret: { kind: 'api', secret: 'xoxb-1' },
      use: { hosts: ['slack.com'], scheme: 'bearer' },
    });
  });

  test('an unpinned hit reads null; a handle by id does not know', async () => {
    const { macro } = macroAnswering(200, {
      item: {
        id: ITEM,
        name: 'Key',
        kind: 'api',
        url: null,
        version: 2,
        access,
        credentialUse: null,
      },
      version: 2,
    });
    const team = macro.teams.byId(TEAM);
    const item = PasswordItem.byId(macro._client, team, { wake: WAKE }, ITEM);

    expect(item.credentialUse).toBeUndefined();
    await item.update({
      expectedVersion: 1,
      name: 'Key',
      operationId: OPERATION,
    });
    expect(item.credentialUse).toBeNull();
  });

  test('pins a use alone on update', async () => {
    const { macro, sent } = macroAnswering(200, {
      item: {
        id: ITEM,
        name: 'Key',
        kind: 'api',
        url: null,
        version: 2,
        access,
        credentialUse: { hosts: ['*.example.com'], scheme: 'bearer' },
      },
      version: 2,
    });
    const team = macro.teams.byId(TEAM);
    const item = PasswordItem.byId(macro._client, team, { wake: WAKE }, ITEM);

    await item.update({
      expectedVersion: 1,
      use: { hosts: ['*.example.com'], scheme: 'bearer' },
      operationId: OPERATION,
    });

    expect(sent[0]?.method).toBe('PATCH');
    expect(sent[0]?.body).toEqual({
      operationId: OPERATION,
      expectedVersion: 1,
      secretPatch: null,
      metadataPatch: null,
      use: { hosts: ['*.example.com'], scheme: 'bearer' },
    });
  });
});
