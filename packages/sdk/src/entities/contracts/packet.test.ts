import { describe, expect, test } from 'bun:test';
import type {
  ContractAdoptedSignature,
  ContractListedPacket,
  ContractPacketField,
} from '../../../generated/storage/types.gen';
import type { MacroClient } from '../../utils/client';
import { ContractDocument } from './document';
import { Packet } from './packet';
import { PacketRecipient } from './recipient';

const PACKET = '0198a4cc-e138-7670-a308-a6b766602710';
const OTHER_PACKET = '0198a4cc-e138-7670-a308-a6b766602711';
const SIGNER = '0198a4cc-e138-7670-a308-a6b766602720';
const DOCUMENT = '0198a4cc-e138-7670-a308-a6b766602730';
const REVISION = '0198a4cc-e138-7670-a308-a6b766602731';
const APPROVAL = { userConfirmation: 'yes, go ahead' };

function listed(
  overrides: Partial<ContractListedPacket> = {},
): ContractListedPacket {
  return {
    id: PACKET,
    title: 'Mutual NDA',
    owner: { id: 'macro|ada@example.com', name: 'Ada Lovelace' },
    createdAt: '2026-11-01T08:00:00Z',
    sentAt: '2026-11-01T09:00:00Z',
    expiresAt: '2099-12-01T09:00:00Z',
    expirationDays: 30,
    signingOrder: 'parallel',
    databaseIds: ['0198a4cc-e138-7670-a308-a6b766602740'],
    documents: [
      {
        id: DOCUMENT,
        name: 'Mutual NDA',
        pageCount: 3,
        sha256: 'ab12',
        source: 'upload',
      },
    ],
    recipients: [
      {
        id: SIGNER,
        name: 'Grace Hopper',
        email: 'grace@example.com',
        role: 'signer',
        isSender: false,
        access: {
          tokenId: '0198a4cc-e138-7670-a308-a6b766602750',
          issuedAt: '2026-11-01T09:00:00Z',
        },
      },
    ],
    fields: [],
    events: [],
    marksElided: false,
    ...overrides,
  };
}

type Call = { method: string; options: unknown };

/** A client whose storage methods record their calls and answer `data`. */
function fakeClient(answers: Record<string, unknown> = {}) {
  const calls: Call[] = [];
  const storage = new Proxy(
    {},
    {
      get: (_target, method: string) => async (options: unknown) => {
        calls.push({ method, options });
        return { data: answers[method] ?? listed() };
      },
    },
  );
  const client = {
    webAppUrl: 'https://app.example.test',
    storage,
  } as unknown as MacroClient;

  return { client, calls };
}

describe('a packet seeded from a listing', () => {
  test('derives its status without a request', async () => {
    const { client, calls } = fakeClient();
    const packet = Packet.from(client, listed({ marksElided: true }));

    expect(await packet.status()).toBe('sent');
    expect(await packet.title()).toBe('Mutual NDA');
    expect(calls).toEqual([]);
  });

  test('reloads once for recipients when signature images were left out', async () => {
    const drawn: ContractAdoptedSignature = {
      kind: 'drawn',
      dataUrl: 'data:image/png;base64,AAAA',
    };
    const whole = listed();
    const [signer] = whole.recipients;
    if (!signer) throw new Error('the fixture has a signer');
    const { client, calls } = fakeClient({
      getContractPacket: {
        ...whole,
        recipients: [{ ...signer, signature: drawn }],
      },
    });
    const packet = Packet.from(client, listed({ marksElided: true }));

    const [first] = await packet.recipients();
    const [again] = await packet.recipients();

    expect(first?.signature).toEqual(drawn);
    expect(again?.signature).toEqual(drawn);
    expect(first?.awaitingSignature).toBe(true);
    expect(calls).toEqual([
      { method: 'getContractPacket', options: { path: { packet: PACKET } } },
    ]);
  });

  test('serializes with the Contracts link and no client', () => {
    const { client } = fakeClient();
    const packet = Packet.from(client, listed());

    expect(JSON.parse(JSON.stringify(packet))).toEqual({
      id: PACKET,
      detail: listed(),
      url: 'https://app.example.test/app/contracts',
    });
  });
});

describe('packet sends carry the quoted approval', () => {
  test('send, remind and void call their routes for this packet', async () => {
    const { client, calls } = fakeClient();
    const packet = Packet.byId(client, PACKET);

    await packet.send(APPROVAL);
    await packet.remind(APPROVAL);
    await packet.void('Wrong counterparty', APPROVAL);

    expect(calls).toEqual([
      { method: 'sendContractPacket', options: { path: { packet: PACKET } } },
      {
        method: 'remindContractPacketSigners',
        options: { path: { packet: PACKET } },
      },
      {
        method: 'voidContractPacket',
        options: {
          path: { packet: PACKET },
          body: { reason: 'Wrong counterparty' },
        },
      },
    ]);
  });

  test('a missing or blank approval is refused before any request', async () => {
    const { client, calls } = fakeClient();
    const packet = Packet.byId(client, PACKET);
    const source = Packet.byId(client, OTHER_PACKET);
    const document = ContractDocument.byId(client, DOCUMENT);
    const blank = { userConfirmation: '  ' };
    const missing = {} as { userConfirmation: string };

    await expect(packet.send(blank)).rejects.toThrow('userConfirmation');
    await expect(packet.send(missing)).rejects.toThrow('userConfirmation');
    await expect(packet.remind(blank)).rejects.toThrow('userConfirmation');
    await expect(packet.void('Mistake', blank)).rejects.toThrow(
      'userConfirmation',
    );
    await expect(packet.merge(source, blank)).rejects.toThrow(
      'userConfirmation',
    );
    await expect(
      packet.replaceDocument(document, document, blank),
    ).rejects.toThrow('userConfirmation');
    expect(calls).toEqual([]);
  });

  test('a write drops the cached packet so the next read refetches', async () => {
    const { client, calls } = fakeClient({
      getContractPacket: listed({ voidedAt: '2026-11-05T09:00:00Z' }),
    });
    const packet = Packet.from(client, listed());

    await packet.void('Wrong counterparty', APPROVAL);

    expect(await packet.status()).toBe('voided');
    expect(calls.map((call) => call.method)).toEqual([
      'voidContractPacket',
      'getContractPacket',
    ]);
  });
});

describe('packet changes', () => {
  test('merge takes the source packet as a handle and forgets it', async () => {
    const { client, calls } = fakeClient();
    const packet = Packet.byId(client, PACKET);
    const source = Packet.from(client, listed({ id: OTHER_PACKET }));

    const merged = await packet.merge(source, APPROVAL);
    await source.title();

    expect(merged).toBe(packet);
    expect(calls).toEqual([
      {
        method: 'mergeContractPackets',
        options: {
          path: { packet: PACKET },
          body: { sourceId: OTHER_PACKET },
        },
      },
      {
        method: 'getContractPacket',
        options: { path: { packet: OTHER_PACKET } },
      },
    ]);
  });

  test('replaceDocument names the document and its replacement by handle', async () => {
    const { client, calls } = fakeClient();
    const packet = Packet.byId(client, PACKET);

    await packet.replaceDocument(
      ContractDocument.byId(client, DOCUMENT),
      ContractDocument.byId(client, REVISION),
      APPROVAL,
    );

    expect(calls).toEqual([
      {
        method: 'replaceContractPacketDocument',
        options: {
          path: { packet: PACKET, document: DOCUMENT },
          body: { replacementId: REVISION },
        },
      },
    ]);
  });

  test('delete and markSignedOffline call their routes for this packet', async () => {
    const { client, calls } = fakeClient();
    const packet = Packet.byId(client, PACKET);

    await packet.markSignedOffline();
    await packet.delete();

    expect(calls).toEqual([
      {
        method: 'markContractPacketSignedOffline',
        options: { path: { packet: PACKET } },
      },
      { method: 'deleteContractDraft', options: { path: { packet: PACKET } } },
    ]);
  });

  test('saveFields sends handles as ids, mints field ids and defaults required', async () => {
    const { client, calls } = fakeClient();
    const packet = Packet.byId(client, PACKET);
    const recipient = PacketRecipient.byId(packet, SIGNER);
    const document = ContractDocument.byId(client, DOCUMENT);
    const box = { xPct: 0.1, yPct: 0.8, widthPct: 0.3, heightPct: 0.05 };

    await packet.saveFields([
      { recipient, document, page: 2, kind: 'signature', box },
      { recipient, document, page: 0, kind: 'text', box, required: false },
    ]);

    const [call] = calls;
    const { path, body } = call?.options as {
      path: unknown;
      body: { fields: ContractPacketField[] };
    };
    expect(call?.method).toBe('saveContractPacketFields');
    expect(path).toEqual({ packet: PACKET });
    expect(body.fields.map(({ id: _id, ...field }) => field)).toEqual([
      {
        recipientId: SIGNER,
        documentId: DOCUMENT,
        page: 2,
        kind: 'signature',
        box,
        required: true,
      },
      {
        recipientId: SIGNER,
        documentId: DOCUMENT,
        page: 0,
        kind: 'text',
        box,
        required: false,
      },
    ]);
    const ids = body.fields.map((field) => field.id);
    expect(new Set(ids).size).toBe(2);
    for (const id of ids) expect(id).toMatch(/^[0-9a-f-]{36}$/);
  });

  test('saveFields refuses a recipient of another packet before any request', async () => {
    const { client, calls } = fakeClient();
    const packet = Packet.byId(client, PACKET);
    const stranger = PacketRecipient.byId(
      Packet.byId(client, OTHER_PACKET),
      SIGNER,
    );

    await expect(
      packet.saveFields([
        {
          recipient: stranger,
          document: ContractDocument.byId(client, DOCUMENT),
          page: 0,
          kind: 'signature',
          box: { xPct: 0, yPct: 0, widthPct: 0.2, heightPct: 0.05 },
        },
      ]),
    ).rejects.toThrow('another packet');
    expect(calls).toEqual([]);
  });

  test('fields come back with recipient and document handles', async () => {
    const { client } = fakeClient();
    const packet = Packet.from(
      client,
      listed({
        fields: [
          {
            id: '0198a4cc-e138-7670-a308-a6b766602760',
            recipientId: SIGNER,
            documentId: DOCUMENT,
            page: 2,
            kind: 'full_name',
            box: { xPct: 0.1, yPct: 0.8, widthPct: 0.3, heightPct: 0.05 },
            required: true,
            value: 'Grace Hopper',
          },
        ],
      }),
    );

    const [field] = await packet.fields();

    expect(field?.recipient.id).toBe(SIGNER);
    expect(field?.recipient.name).toBe('Grace Hopper');
    expect(field?.document.id).toBe(DOCUMENT);
    expect(field?.document.pageCount).toBe(3);
    expect(field?.value).toBe('Grace Hopper');
  });
});

describe('packet reads', () => {
  test('signingLink puts the secret in the fragment of the signing page URL', async () => {
    const { client, calls } = fakeClient({
      createContractSigningLink: { token: 'secret-token' },
    });
    const packet = Packet.byId(client, PACKET);

    const link = await packet.signingLink(PacketRecipient.byId(packet, SIGNER));

    expect(link).toBe('https://app.example.test/app/sign#secret-token');
    expect(calls).toEqual([
      {
        method: 'createContractSigningLink',
        options: { path: { packet: PACKET, recipient: SIGNER } },
      },
    ]);
  });

  test('auditCheck reads whether the log is intact', async () => {
    const { client, calls } = fakeClient({
      checkContractPacketAuditLog: { intact: true },
    });

    const check = await Packet.byId(client, PACKET).auditCheck();

    expect(check).toEqual({ intact: true });
    expect(calls).toEqual([
      {
        method: 'checkContractPacketAuditLog',
        options: { path: { packet: PACKET } },
      },
    ]);
  });

  test('download returns each document with its name and bytes', async () => {
    const { client, calls } = fakeClient({
      getContractDocument: new Blob([new Uint8Array([37, 80, 68, 70])]),
    });
    const packet = Packet.from(client, listed());

    const files = await packet.download();

    expect(files).toEqual([
      { name: 'Mutual NDA', bytes: new Uint8Array([37, 80, 68, 70]) },
    ]);
    expect(calls).toEqual([
      {
        method: 'getContractDocument',
        options: { path: { document: DOCUMENT }, parseAs: 'blob' },
      },
    ]);
  });
});
