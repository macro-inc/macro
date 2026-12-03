import { afterEach, describe, expect, test } from 'bun:test';
import type {
  ContractDatabase as ContractDatabaseRecord,
  ContractDraftRecipient,
  ContractListedPacket,
  ContractNewPacket,
} from '../../../generated/storage/types.gen';
import { Macro } from '../../macro';
import type { MacroClient } from '../../utils/client';
import { ContractDatabase } from './database';
import { ContractDocument } from './document';
import { ContractsNamespace } from './namespace';

const DATABASE = '0198a4cc-e138-7670-a308-a6b766602740';
const DOCUMENT = '0198a4cc-e138-7670-a308-a6b766602730';
const PDF = new Uint8Array([37, 80, 68, 70, 45, 49, 46, 55]);
const originalFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = originalFetch;
});

function listed(id: string): ContractListedPacket {
  return {
    id,
    title: `Packet ${id}`,
    owner: { id: 'macro|ada@example.com', name: 'Ada Lovelace' },
    createdAt: '2026-11-01T08:00:00Z',
    expirationDays: 30,
    signingOrder: 'parallel',
    databaseIds: [DATABASE],
    documents: [],
    recipients: [],
    fields: [],
    events: [],
    marksElided: true,
  };
}

type Call = { method: string; options: unknown };

/** A client whose storage methods record their calls and answer from `answer`. */
function fakeClient(answer: (call: Call) => unknown) {
  const calls: Call[] = [];
  const storage = new Proxy(
    {},
    {
      get: (_target, method: string) => async (options: unknown) => {
        const call = { method, options };
        calls.push(call);
        return { data: answer(call) };
      },
    },
  );
  const client = {
    webAppUrl: 'https://app.example.test',
    storage,
  } as unknown as MacroClient;

  return { client, calls };
}

/** A real SDK whose requests are answered by the scripted responses, in order. */
function serve(...responses: Response[]) {
  const requests: Request[] = [];
  globalThis.fetch = (async (input, init) => {
    const request = input instanceof Request ? input : new Request(input, init);
    requests.push(request.clone());
    const response = responses.shift();
    if (!response) throw new Error(`unexpected request ${request.url}`);
    return response;
  }) as typeof fetch;
  const macro = new Macro({
    token: 'user-token',
    hosts: { storage: 'https://storage.example.test' },
  });

  return { macro, requests };
}

describe('contracts.list', () => {
  const pages: Record<string, unknown> = {
    first: { packets: [listed('a'), listed('b')], next: 'b' },
    b: { packets: [listed('c')] },
  };
  const page = ({ options }: Call) => {
    const { before } = (options as { query: { before?: string } }).query;
    return pages[before ?? 'first'];
  };

  test('follows `next` as `before` until the last page', async () => {
    const { client, calls } = fakeClient(page);

    const ids: string[] = [];
    for await (const packet of new ContractsNamespace(client).list())
      ids.push(packet.id);

    expect(ids).toEqual(['a', 'b', 'c']);
    expect(calls).toEqual([
      { method: 'listContractPackets', options: { query: {} } },
      { method: 'listContractPackets', options: { query: { before: 'b' } } },
    ]);
  });

  test('`maxItems` stops without fetching the next page, and handles hold their packet', async () => {
    const { client, calls } = fakeClient(page);

    const statuses: string[] = [];
    for await (const packet of new ContractsNamespace(client).list({
      maxItems: 2,
    }))
      statuses.push(`${await packet.title()}: ${await packet.status()}`);

    expect(statuses).toEqual(['Packet a: draft', 'Packet b: draft']);
    expect(calls.map((call) => call.method)).toEqual(['listContractPackets']);
  });

  test('an option it does not take is refused before any request', () => {
    const { client, calls } = fakeClient(page);
    const options = { status: 'sent' } as { maxItems?: number };

    expect(() => new ContractsNamespace(client).list(options)).toThrow(
      'contracts.list does not take `status`',
    );
    expect(calls).toEqual([]);
  });
});

describe('contracts.changes', () => {
  test('reads packets changed since a mark and returns the next mark', async () => {
    const { client, calls } = fakeClient(() => ({
      packets: [listed('a')],
      asOf: '2026-11-12T18:00:30.123456Z',
    }));
    const contracts = new ContractsNamespace(client);

    const first = await contracts.changes(new Date('2026-11-12T17:00:00Z'));
    await contracts.changes(first.asOf);

    expect(first.packets.map((packet) => packet.id)).toEqual(['a']);
    expect(await first.packets[0]?.status()).toBe('draft');
    expect(first.asOf).toBe('2026-11-12T18:00:30.123456Z');
    expect(calls).toEqual([
      {
        method: 'listContractPacketChanges',
        options: { query: { since: '2026-11-12T17:00:00.000Z' } },
      },
      {
        method: 'listContractPacketChanges',
        options: { query: { since: '2026-11-12T18:00:30.123456Z' } },
      },
    ]);
  });
});

describe('contracts databases', () => {
  test('databases reads the workspace and createDatabase adds one', async () => {
    const nda: ContractDatabaseRecord = {
      id: DATABASE,
      name: 'NDAs',
      color: 'amber',
    };
    const leases: ContractDatabaseRecord = {
      id: 'leases',
      name: 'Leases',
      color: 'blue',
    };
    const { client, calls } = fakeClient(({ method }) =>
      method === 'getContractsWorkspace'
        ? { databases: [nda], packets: [] }
        : leases,
    );
    const contracts = new ContractsNamespace(client);

    const [database] = await contracts.databases();
    const created = await contracts.createDatabase('Leases');

    expect(database?.toJSON()).toEqual(nda);
    expect(created.toJSON()).toEqual(leases);
    expect(calls).toEqual([
      { method: 'getContractsWorkspace', options: undefined },
      {
        method: 'createContractDatabase',
        options: { body: { name: 'Leases' } },
      },
    ]);
  });
});

describe('contracts.create', () => {
  test('sends handles as ids, mints recipient ids and applies the defaults', async () => {
    const { client, calls } = fakeClient(() => ({
      ...listed('created'),
      marksElided: undefined,
    }));

    const packet = await new ContractsNamespace(client).create({
      title: 'Mutual NDA',
      documents: [ContractDocument.byId(client, DOCUMENT)],
      recipients: [
        { name: 'Grace Hopper', email: 'grace@example.com' },
        { name: 'Alan Turing', email: 'alan@example.com', role: 'copy' },
        { name: 'Ada Lovelace', email: 'ada@example.com' },
      ],
      databases: [ContractDatabase.byId(DATABASE)],
      reminderDays: 3,
    });

    const [call] = calls;
    const { body } = call?.options as { body: ContractNewPacket };
    const withoutId = ({ id: _id, ...recipient }: ContractDraftRecipient) =>
      recipient;
    expect(call?.method).toBe('createContractPacket');
    expect({ ...body, recipients: body.recipients.map(withoutId) }).toEqual({
      title: 'Mutual NDA',
      documents: [DOCUMENT],
      recipients: [
        {
          name: 'Grace Hopper',
          email: 'grace@example.com',
          role: 'signer',
          isSender: false,
        },
        {
          name: 'Alan Turing',
          email: 'alan@example.com',
          role: 'copy',
          isSender: false,
        },
        {
          name: 'Ada Lovelace',
          email: 'ada@example.com',
          role: 'signer',
          isSender: false,
        },
      ],
      databaseIds: [DATABASE],
      signingOrder: 'parallel',
      company: undefined,
      expirationDays: undefined,
      reminderDays: 3,
    });
    expect(new Set(body.recipients.map((recipient) => recipient.id)).size).toBe(
      3,
    );
    expect(packet.id).toBe('created');
    expect(await packet.status()).toBe('draft');
    expect(calls).toHaveLength(1);
  });

  test('a mistyped option is refused before any request', async () => {
    const { client, calls } = fakeClient(() => listed('created'));
    const options = {
      title: 'Mutual NDA',
      documents: [],
      recipients: [],
      databases: [],
      signers: [],
    };

    await expect(
      new ContractsNamespace(client).create(options),
    ).rejects.toThrow('contracts.create does not take `signers`');
    expect(calls).toEqual([]);
  });
});

describe('contract documents', () => {
  test('importDocument posts the raw PDF bytes, not JSON, with its name percent-encoded in a header', async () => {
    const { macro, requests } = serve(
      Response.json({
        id: DOCUMENT,
        name: 'Mutual NDA',
        pageCount: 3,
        sha256: 'ab12',
        source: 'drive',
      }),
    );

    const document = await macro.contracts.importDocument({
      name: 'Accord mutuel – NDA',
      bytes: PDF,
      pageCount: 3,
      source: 'drive',
    });

    const [request] = requests;
    if (!request) throw new Error('no request was made');
    const url = new URL(request.url);
    expect(request.method).toBe('POST');
    expect(url.pathname).toBe('/contracts/documents');
    expect(Object.fromEntries(url.searchParams)).toEqual({
      pageCount: '3',
      source: 'drive',
    });
    expect(request.headers.get('x-macro-document-name')).toBe(
      'Accord%20mutuel%20%E2%80%93%20NDA',
    );
    expect(request.headers.get('content-type')).toBe('application/pdf');
    expect(new Uint8Array(await request.arrayBuffer())).toEqual(PDF);
    expect(document.toJSON()).toEqual({
      id: DOCUMENT,
      name: 'Mutual NDA',
      pageCount: 3,
      sha256: 'ab12',
      source: 'drive',
      convertedFrom: undefined,
    });
  });

  test('bytes reads the stored PDF and discard removes an unused one', async () => {
    const { macro, requests } = serve(
      new Response(PDF, { headers: { 'content-type': 'application/pdf' } }),
      new Response(null, { status: 204 }),
    );
    const document = macro.contracts.documentById(DOCUMENT);

    const bytes = await document.bytes();
    await document.discard();

    expect(bytes).toEqual(PDF);
    expect(
      requests.map((request) => `${request.method} ${request.url}`),
    ).toEqual([
      `GET https://storage.example.test/contracts/documents/${DOCUMENT}`,
      `DELETE https://storage.example.test/contracts/documents/${DOCUMENT}`,
    ]);
  });
});
