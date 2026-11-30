import type { ContractListedPacket } from '@service-storage/generated/schemas/contractListedPacket';
import type { ContractsErrorCode } from '@service-storage/generated/schemas/contractsErrorCode';
import { errAsync, okAsync, ResultAsync } from 'neverthrow';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { CertificateSheet } from '../core/certificate-sheet';
import { markSignedOffline, sendPacket } from '../core/lifecycle';
import { findRecipient, MAX_DOCUMENT_BYTES, type Packet } from '../core/packet';
import {
  ACME_DRAFT,
  ACME_FIELDS,
  AVERY,
  acmeDraft,
  SARAH,
  TYPED_SIGNATURE,
  testContext,
} from '../tests/packets';
import {
  fakeServerDeps,
  fakeSigningDeps,
  NETWORK_FAILURE,
  pdfBlob,
  refusal,
  when,
} from '../tests/server-store';
import { contractsKeys } from './keys';
import { createServerContracts, createServerSigning } from './server-contracts';

const VIEWER = () => ({
  id: 'owner',
  name: 'Avery Lee',
  email: 'avery.lee@macro.example',
});

const DATABASES = [
  { id: 'customer-agreements', name: 'Customer Agreements', color: 'green' },
] as const;

const EMPTY_SHEET: CertificateSheet = {
  title: '',
  subtitle: '',
  facts: [],
  wideFacts: [],
  signersHeading: '',
  signers: [],
  hashesHeading: '',
  hashes: [],
  eventsHeading: '',
  events: [],
  footer: '',
};

const disposers: (() => void)[] = [];
afterEach(() => {
  for (const dispose of disposers.splice(0)) dispose();
});

function rooted<T>(create: () => T): T {
  return createRoot((dispose) => {
    disposers.push(dispose);
    return create();
  });
}

/** A draft with this id and title, as the service would hold it. */
function draft(id: string, title = id): Packet {
  return { ...acmeDraft(testContext()), id, title };
}

/** A packet out for signature. */
function sent(id: string): Packet {
  const context = testContext();
  return sendPacket({ ...acmeDraft(context), id }, context)._unsafeUnwrap();
}

const listed = (packet: Packet, marksElided = false): ContractListedPacket => ({
  ...packet,
  marksElided,
});

/** A signed packet whose signer drew their signature. */
function drawn(id: string, dataUrl: string): Packet {
  const packet = sent(id);
  return {
    ...packet,
    recipients: packet.recipients.map((recipient) =>
      recipient.id === SARAH
        ? {
            ...recipient,
            signedAt: '2026-11-10T19:26:47.000Z',
            signature: { kind: 'drawn', dataUrl },
            initials: { kind: 'typed', text: 'SC', style: 'script-1' },
          }
        : recipient
    ),
  };
}

/** The moment the workspace is read at, and two later ones. */
const OPENED_AT = '2026-11-09T21:02:11.000Z';
const LATER = '2026-11-09T21:02:41.000Z';
const LATER_STILL = '2026-11-09T21:03:11.000Z';

/** A workspace opened on a service that holds these packets on one page. */
async function openWorkspace(packets: ContractListedPacket[] = []) {
  const deps = fakeServerDeps();
  deps.client.workspace.mockReturnValue(
    okAsync({ databases: [...DATABASES], packets, asOf: OPENED_AT })
  );
  const contracts = rooted(() => createServerContracts(deps, VIEWER));
  await when(() => !contracts.loading());
  return { deps, contracts };
}

/** Ask what changed, as the half-minute timer and a focused window do. */
const refresh = (deps: ReturnType<typeof fakeServerDeps>) =>
  deps.queryClient.refetchQueries();

const titles = (packets: readonly Packet[]) =>
  packets.map((packet) => packet.title);

// jsdom's File has no arrayBuffer(), which browsers provide.
const pdfFile = (text: string, name: string) =>
  Object.assign(new File([text], name), {
    arrayBuffer: async () => new TextEncoder().encode(text).buffer,
  });

describe('the workspace', () => {
  it('reads every page of packets before it shows any', async () => {
    const deps = fakeServerDeps();
    deps.client.workspace.mockReturnValue(
      okAsync({
        databases: [...DATABASES],
        packets: [listed(draft('c'))],
        next: 'c',
        asOf: OPENED_AT,
      })
    );
    deps.client.listPackets.mockImplementation(({ before }) =>
      okAsync(
        before === 'c'
          ? { packets: [listed(draft('b'))], next: 'b' }
          : { packets: [listed(draft('a'))] }
      )
    );

    const contracts = rooted(() => createServerContracts(deps, VIEWER));
    expect(contracts.loading()).toBe(true);
    expect(contracts.packets()).toEqual([]);
    await when(() => !contracts.loading());

    expect(titles(contracts.packets())).toEqual(['c', 'b', 'a']);
    expect(contracts.databases().map((database) => database.name)).toEqual([
      'Customer Agreements',
    ]);
    expect(deps.client.listPackets.mock.calls).toEqual([
      [{ before: 'c' }],
      [{ before: 'b' }],
    ]);
    expect(contracts.loadFailed()).toBe(false);
  });

  it('says so when the first load fails', async () => {
    const deps = fakeServerDeps();
    const contracts = rooted(() => createServerContracts(deps, VIEWER));
    await when(() => !contracts.loading());

    expect(contracts.loadFailed()).toBe(true);
    expect(contracts.packets()).toEqual([]);
    expect(contracts.databases()).toEqual([]);
  });

  it('stops reading pages at two thousand packets', async () => {
    const deps = fakeServerDeps();
    deps.client.workspace.mockReturnValue(
      okAsync({
        databases: [...DATABASES],
        packets: [],
        next: 'page-1',
        asOf: OPENED_AT,
      })
    );
    // A service that always has another page.
    deps.client.listPackets.mockImplementation(({ before }) =>
      okAsync({ packets: [], next: `${before}+` })
    );

    const contracts = rooted(() => createServerContracts(deps, VIEWER));
    await when(() => !contracts.loading());

    // Forty pages of fifty: the workspace's own, and thirty-nine more.
    expect(deps.client.listPackets).toHaveBeenCalledTimes(39);
    expect(contracts.loadFailed()).toBe(false);
    // The sender is told older packets are not listed.
    expect(contracts.packetsCapped()).toBe(true);
  });

  it('does not say packets are missing when it read them all', async () => {
    const { contracts } = await openWorkspace([listed(draft('a'))]);
    expect(contracts.packetsCapped()).toBe(false);
  });

  it('leaves out a packet it cannot read and keeps the rest', async () => {
    const { contracts } = await openWorkspace([
      listed(draft('a')),
      { ...listed(draft('b')), signingOrder: 'in a circle' as never },
    ]);
    expect(titles(contracts.packets())).toEqual(['a']);
  });

  it('shows a packet whose log has an entry of a kind it does not know', async () => {
    const packet = draft('a');
    const { contracts } = await openWorkspace([
      listed({
        ...packet,
        events: [
          ...packet.events,
          {
            ...packet.events[0],
            id: 'later',
            type: 'audit.notarized' as never,
          },
        ],
      }),
    ]);

    expect(titles(contracts.packets())).toEqual(['a']);
    expect(contracts.packets()[0].events.map((event) => event.type)).toEqual([
      'contract.created',
    ]);
  });
});

describe('following the service', () => {
  it('asks only what changed, and puts it in place by id', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(draft('b')),
      listed(draft('a')),
    ]);
    deps.client.listChanges.mockReturnValueOnce(
      okAsync({
        packets: [listed(draft('a', 'a, signed')), listed(draft('c'))],
        asOf: LATER,
      })
    );

    await refresh(deps);
    await when(() => contracts.packets().length === 3);

    // The changed packet keeps its place; the new one is the newest.
    expect(titles(contracts.packets())).toEqual(['c', 'b', 'a, signed']);
    expect(deps.client.listChanges).toHaveBeenCalledWith({ since: OPENED_AT });
    // Nothing is read page by page again.
    expect(deps.client.workspace).toHaveBeenCalledTimes(1);
    expect(deps.client.listPackets).not.toHaveBeenCalled();

    // The next question starts from where the last answer ended.
    deps.client.listChanges.mockReturnValueOnce(
      okAsync({ packets: [], asOf: LATER_STILL })
    );
    await refresh(deps);
    expect(deps.client.listChanges).toHaveBeenLastCalledWith({ since: LATER });
    expect(titles(contracts.packets())).toEqual(['c', 'b', 'a, signed']);
  });

  it('keeps asking while the answers come back full', async () => {
    const { deps, contracts } = await openWorkspace([listed(draft('a'))]);
    const hundred = Array.from({ length: 100 }, (_, index) =>
      listed(draft(`new-${index}`))
    );
    deps.client.listChanges
      .mockReturnValueOnce(okAsync({ packets: hundred, asOf: LATER }))
      .mockReturnValueOnce(
        okAsync({
          packets: [listed(draft('a', 'a, last'))],
          asOf: LATER_STILL,
        })
      );

    await refresh(deps);
    await when(() => contracts.packets().length === 101);

    expect(deps.client.listChanges.mock.calls).toEqual([
      [{ since: OPENED_AT }],
      [{ since: LATER }],
    ]);
    expect(contracts.packets().at(-1)?.title).toBe('a, last');
    expect(contracts.packets()[0]?.title).toBe('new-99');
  });

  it('keeps what it shows when the service cannot be asked', async () => {
    const { deps, contracts } = await openWorkspace([listed(draft('a'))]);

    await refresh(deps);

    expect(deps.client.listChanges).toHaveBeenCalledTimes(1);
    expect(titles(contracts.packets())).toEqual(['a']);
    expect(contracts.loadFailed()).toBe(false);
  });

  it('reads everything once more when the workspace is opened again', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(draft('a')),
      listed(draft('b')),
    ]);
    // Another tab deleted a draft: the change feed never says so.
    deps.client.workspace.mockReturnValue(
      okAsync({
        databases: [...DATABASES],
        packets: [listed(draft('a'))],
        asOf: LATER,
      })
    );

    const reopened = rooted(() => createServerContracts(deps, VIEWER));
    // What the earlier visit held is shown until the read answers.
    expect(reopened.loading()).toBe(false);
    await when(() => reopened.packets().length === 1);

    expect(titles(reopened.packets())).toEqual(['a']);
    expect(titles(contracts.packets())).toEqual(['a']);
    expect(deps.client.workspace).toHaveBeenCalledTimes(2);
    expect(deps.client.listChanges).not.toHaveBeenCalled();
  });
});

describe('changes', () => {
  it('puts a new draft first without reading the workspace again', async () => {
    const { deps, contracts } = await openWorkspace([listed(draft('a'))]);
    deps.client.createPacket.mockReturnValue(okAsync(draft('b')));

    const created = await contracts.createDraft({
      ...ACME_DRAFT,
      reminderDays: undefined,
    });

    expect(created._unsafeUnwrap().id).toBe('b');
    await when(() => contracts.packets().length === 2);
    expect(titles(contracts.packets())).toEqual(['b', 'a']);
    expect(deps.client.workspace).toHaveBeenCalledTimes(1);
    // Documents go by id, and the cadence a draft defaults to is spelled out.
    expect(deps.client.createPacket).toHaveBeenCalledWith(
      expect.objectContaining({
        documents: ['order-form', 'msa'],
        expirationDays: 30,
        reminderDays: 3,
      })
    );
  });

  it('keeps each changed packet in its place', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(draft('a')),
      listed(draft('b')),
    ]);
    const { client } = deps;
    client.saveFields.mockReturnValue(okAsync(draft('b', 'placed')));
    client.send.mockReturnValue(okAsync(draft('b', 'sent')));
    client.remind.mockReturnValue(okAsync(draft('b', 'reminded')));
    client.voidPacket.mockReturnValue(okAsync(draft('b', 'voided')));
    client.markSignedOffline.mockReturnValue(okAsync(draft('b', 'offline')));
    client.replaceDocument.mockReturnValue(okAsync(draft('b', 'replaced')));
    const second = () => contracts.packets()[1]?.title;

    (await contracts.saveFields('b', ACME_FIELDS))._unsafeUnwrap();
    await when(() => second() === 'placed');
    (await contracts.send('b'))._unsafeUnwrap();
    await when(() => second() === 'sent');
    (await contracts.remind('b'))._unsafeUnwrap();
    await when(() => second() === 'reminded');
    (await contracts.voidPacket('b', 'Superseded'))._unsafeUnwrap();
    await when(() => second() === 'voided');
    (await contracts.markSignedOffline('b'))._unsafeUnwrap();
    await when(() => second() === 'offline');
    (
      await contracts.replaceDocument('b', 'msa', ACME_DRAFT.documents[0])
    )._unsafeUnwrap();
    await when(() => second() === 'replaced');

    expect(titles(contracts.packets())).toEqual(['a', 'replaced']);
    expect(client.saveFields).toHaveBeenCalledWith({
      packetId: 'b',
      fields: ACME_FIELDS,
    });
    expect(client.voidPacket).toHaveBeenCalledWith({
      packetId: 'b',
      reason: 'Superseded',
    });
    expect(client.replaceDocument).toHaveBeenCalledWith({
      packetId: 'b',
      documentId: 'msa',
      replacementId: 'order-form',
    });
    expect(client.workspace).toHaveBeenCalledTimes(1);
  });

  it('removes the packet a merge folded in', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(draft('source')),
      listed(draft('target')),
    ]);
    deps.client.merge.mockReturnValue(okAsync(draft('target', 'merged')));

    (await contracts.mergePackets('target', 'source'))._unsafeUnwrap();

    await when(() => contracts.packets().length === 1);
    expect(titles(contracts.packets())).toEqual(['merged']);
    expect(deps.client.merge).toHaveBeenCalledWith({
      packetId: 'target',
      sourceId: 'source',
    });
  });

  it('removes a deleted draft, and keeps one the service would not delete', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(draft('a')),
      listed(draft('b')),
    ]);
    deps.client.deleteDraft.mockReturnValueOnce(errAsync(refusal('not_draft')));

    expect((await contracts.deleteDraft('a'))._unsafeUnwrapErr()).toEqual({
      kind: 'not_draft',
    });
    expect(titles(contracts.packets())).toEqual(['a', 'b']);

    deps.client.deleteDraft.mockReturnValueOnce(okAsync(null));
    (await contracts.deleteDraft('a'))._unsafeUnwrap();
    await when(() => contracts.packets().length === 1);
    expect(titles(contracts.packets())).toEqual(['b']);
  });

  it('lists a new database after the ones it had', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.createDatabase.mockReturnValue(
      okAsync({ id: 'ndas', name: 'NDAs', color: 'amber' })
    );

    (await contracts.createDatabase('NDAs'))._unsafeUnwrap();

    await when(() => contracts.databases().length === 2);
    expect(contracts.databases().map((database) => database.name)).toEqual([
      'Customer Agreements',
      'NDAs',
    ]);
  });

  it('does not let a list read begun before a change undo it', async () => {
    const { deps, contracts } = await openWorkspace([listed(draft('a'))]);
    // A refresh is on its way, and will answer with the packet as it was.
    let answerRefresh = () => {};
    const asked = new Promise<void>((resolve) => {
      answerRefresh = resolve;
    });
    deps.client.listChanges.mockReturnValue(
      ResultAsync.fromSafePromise(asked).map(() => ({
        packets: [listed(draft('a'))],
        asOf: LATER,
      }))
    );
    const refreshed = refresh(deps);

    deps.client.send.mockReturnValue(okAsync(draft('a', 'sent')));
    (await contracts.send('a'))._unsafeUnwrap();
    answerRefresh();
    await refreshed;

    await when(() => contracts.packets()[0]?.title === 'sent');
    expect(titles(contracts.packets())).toEqual(['sent']);
    expect(
      deps.queryClient.getQueryData(contractsKeys.workspace('owner').queryKey)
    ).toMatchObject({ packets: [{ title: 'sent' }] });
  });
});

describe('refusals', () => {
  const SAME_KIND: ContractsErrorCode[] = [
    'not_draft',
    'not_in_flight',
    'cannot_send',
    'cannot_merge',
    'no_database',
    'not_your_turn',
    'disclosure_required',
    'signature_field_lost',
    'signature_missing',
    'signature_too_large',
    'fields_misplaced',
    'unknown_recipient',
    'not_found',
    'rate_limited',
    'invalid',
  ];

  it.each(SAME_KIND)('reports %s by its own name', async (code) => {
    const { deps, contracts } = await openWorkspace();
    deps.client.send.mockReturnValue(errAsync(refusal(code)));
    expect((await contracts.send('a'))._unsafeUnwrapErr()).toEqual({
      kind: code,
    });
  });

  it('names the fields still to complete', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.send.mockReturnValue(
      errAsync(refusal('fields_incomplete', ['sarah-title']))
    );
    expect((await contracts.send('a'))._unsafeUnwrapErr()).toEqual({
      kind: 'fields_incomplete',
      fieldIds: ['sarah-title'],
    });
  });

  it('reports a server fault and a lost connection as a failure to store', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.send.mockReturnValueOnce(errAsync(refusal('internal')));
    expect((await contracts.send('a'))._unsafeUnwrapErr()).toEqual({
      kind: 'storage_failed',
    });
    deps.client.send.mockReturnValueOnce(errAsync(NETWORK_FAILURE));
    expect((await contracts.send('a'))._unsafeUnwrapErr()).toEqual({
      kind: 'storage_failed',
    });
  });

  it('reports an answer it cannot read as a failure to store', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.send.mockReturnValue(
      okAsync({ ...draft('a'), recipients: 'nobody' as never })
    );
    expect((await contracts.send('a'))._unsafeUnwrapErr()).toEqual({
      kind: 'storage_failed',
    });
  });
});

describe('signature images', () => {
  it('loads a packet whole once, and keeps its images through a refresh', async () => {
    const whole = drawn('a', 'data:image/png;base64,SIGNATURE');
    const { deps, contracts } = await openWorkspace([
      listed(drawn('a', ''), true),
    ]);
    deps.client.getPacket.mockReturnValue(okAsync(listed(whole)));
    const signature = () =>
      findRecipient(contracts.packets()[0], SARAH)?.signature;

    const loaded = (await contracts.loadPacket('a'))._unsafeUnwrap();
    expect(findRecipient(loaded, SARAH)?.signature).toEqual({
      kind: 'drawn',
      dataUrl: 'data:image/png;base64,SIGNATURE',
    });
    await when(() => {
      const mark = signature();
      return mark?.kind === 'drawn' && mark.dataUrl !== '';
    });

    // Opening it again asks nobody.
    (await contracts.loadPacket('a'))._unsafeUnwrap();
    expect(deps.client.getPacket).toHaveBeenCalledTimes(1);

    // The change feed answers as a list does: its copy has no image, and
    // does not take the one the workspace holds.
    deps.client.listChanges.mockReturnValue(
      okAsync({
        packets: [listed({ ...drawn('a', ''), title: 'renamed' }, true)],
        asOf: LATER,
      })
    );
    await refresh(deps);
    await when(() => contracts.packets()[0]?.title === 'renamed');

    expect(signature()).toEqual({
      kind: 'drawn',
      dataUrl: 'data:image/png;base64,SIGNATURE',
    });
    expect(deps.client.getPacket).toHaveBeenCalledTimes(1);
  });

  it('reads a packet held whole again when a change brings a new signature', async () => {
    // Nobody has signed with an image yet, so the listed packet is whole.
    const { deps, contracts } = await openWorkspace([listed(sent('a'))]);
    const signed = drawn('a', 'data:image/png;base64,NEW');
    deps.client.listChanges.mockReturnValue(
      okAsync({ packets: [listed(drawn('a', ''), true)], asOf: LATER })
    );
    deps.client.getPacket.mockReturnValue(okAsync(listed(signed)));

    await refresh(deps);
    await when(() => !!findRecipient(contracts.packets()[0], SARAH)?.signedAt);

    expect(findRecipient(contracts.packets()[0], SARAH)?.signature).toEqual({
      kind: 'drawn',
      dataUrl: 'data:image/png;base64,NEW',
    });
    expect(deps.client.getPacket).toHaveBeenCalledWith({ packetId: 'a' });
  });

  it('leaves a packet that was never loaded whole as the feed lists it', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(drawn('a', ''), true),
    ]);
    deps.client.listChanges.mockReturnValue(
      okAsync({
        packets: [listed({ ...drawn('a', ''), title: 'renamed' }, true)],
        asOf: LATER,
      })
    );

    await refresh(deps);
    await when(() => contracts.packets()[0]?.title === 'renamed');

    expect(deps.client.getPacket).not.toHaveBeenCalled();
  });

  it('does not keep an image for a signer who has signed again', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(drawn('a', ''), true),
    ]);
    deps.client.getPacket.mockReturnValue(
      okAsync(listed(drawn('a', 'data:image/png;base64,FIRST')))
    );
    (await contracts.loadPacket('a'))._unsafeUnwrap();

    // The document was replaced and the signer signed the new one.
    const again = drawn('a', '');
    const resigned = {
      ...again,
      recipients: again.recipients.map((recipient) =>
        recipient.id === SARAH
          ? { ...recipient, signedAt: '2026-11-12T08:00:00.000Z' }
          : recipient
      ),
    };
    deps.client.listChanges.mockReturnValue(
      okAsync({ packets: [listed(resigned, true)], asOf: LATER })
    );
    // Reading it whole again fails this time; it is read when it is opened.
    deps.client.getPacket.mockReturnValue(errAsync(NETWORK_FAILURE));
    await refresh(deps);
    await when(
      () =>
        findRecipient(contracts.packets()[0], SARAH)?.signedAt ===
        '2026-11-12T08:00:00.000Z'
    );

    expect(findRecipient(contracts.packets()[0], SARAH)?.signature).toEqual({
      kind: 'drawn',
      dataUrl: '',
    });
  });

  it('keeps a change made while a whole read was on its way', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(drawn('a', ''), true),
    ]);
    // The whole read answers with the packet as it was before the void.
    let answerRead = () => {};
    const asked = new Promise<void>((resolve) => {
      answerRead = resolve;
    });
    deps.client.getPacket.mockReturnValue(
      ResultAsync.fromSafePromise(asked).map(() =>
        listed(drawn('a', 'data:image/png;base64,SIGNATURE'))
      )
    );
    const loading = contracts.loadPacket('a');

    const before = drawn('a', 'data:image/png;base64,SIGNATURE');
    const voided: Packet = {
      ...before,
      voidedAt: LATER,
      events: [
        ...before.events,
        { ...before.events[0], id: 'voided', type: 'contract.voided' },
      ],
    };
    deps.client.voidPacket.mockReturnValue(okAsync(voided));
    (await contracts.voidPacket('a', ''))._unsafeUnwrap();
    answerRead();
    const loaded = (await loading)._unsafeUnwrap();

    // The newer packet stands, and it is the one the caller is given.
    expect(loaded.voidedAt).toBe(LATER);
    await when(() => contracts.packets()[0]?.voidedAt === LATER);
    expect(
      deps.queryClient.getQueryData(contractsKeys.workspace('owner').queryKey)
    ).toMatchObject({ packets: [{ voidedAt: LATER }] });
  });

  it('reports a packet that cannot be loaded', async () => {
    const { deps, contracts } = await openWorkspace([
      listed(drawn('a', ''), true),
    ]);
    deps.client.getPacket.mockReturnValue(errAsync(refusal('not_found')));
    expect((await contracts.loadPacket('a'))._unsafeUnwrapErr()).toEqual({
      kind: 'not_found',
    });
  });
});

describe('documents', () => {
  it('counts a PDF’s pages here and says where it came from', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.importDocument.mockReturnValue(
      okAsync({
        id: 'stored',
        name: 'Master Services Agreement',
        pageCount: 3,
        source: 'drive',
        convertedFrom: 'docx',
        sha256: 'c'.repeat(64),
      })
    );
    const file = pdfFile('%PDF-1.7 agreement', 'Master Services Agreement.pdf');

    const document = (
      await contracts.importDocument(file, {
        source: 'drive',
        convertedFrom: 'docx',
      })
    )._unsafeUnwrap();

    expect(document.id).toBe('stored');
    expect(deps.client.importDocument).toHaveBeenCalledWith(file, {
      name: 'Master Services Agreement',
      pageCount: 3,
      source: 'drive',
      convertedFrom: 'docx',
    });
    // It is already open here, so showing it fetches nothing.
    (await contracts.openDocument('stored'))._unsafeUnwrap();
    expect(deps.client.getDocument).not.toHaveBeenCalled();
  });

  it('refuses a file that is not a PDF without sending it', async () => {
    const { deps, contracts } = await openWorkspace();
    const imported = await contracts.importDocument(
      pdfFile('PK docx', 'Agreement.docx')
    );
    expect(imported._unsafeUnwrapErr()).toEqual({ kind: 'not_pdf' });
    expect(deps.client.importDocument).not.toHaveBeenCalled();
  });

  it('refuses a PDF over the limit without sending it', async () => {
    const { deps, contracts } = await openWorkspace();
    const huge = Object.defineProperty(
      pdfFile('%PDF-1.7', 'Huge.pdf'),
      'size',
      {
        value: MAX_DOCUMENT_BYTES + 1,
      }
    );

    const imported = await contracts.importDocument(huge);

    expect(imported._unsafeUnwrapErr()).toEqual({ kind: 'too_large' });
    expect(deps.client.importDocument).not.toHaveBeenCalled();
    expect(deps.openPdf).not.toHaveBeenCalled();
  });

  it('takes a PDF whose header is not at the very start', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.importDocument.mockReturnValue(
      okAsync({
        id: 'stored',
        name: 'Scan',
        pageCount: 3,
        source: 'upload',
        sha256: 'c'.repeat(64),
      })
    );
    const imported = await contracts.importDocument(
      pdfFile(`${' '.repeat(600)}%PDF-1.4`, 'Scan.pdf')
    );
    expect(imported._unsafeUnwrap().id).toBe('stored');
  });

  it('keeps eight documents open, and opens a closed one again when it is used', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.getDocument.mockImplementation(() => okAsync(pdfBlob()));
    const ids = Array.from({ length: 9 }, (_, index) => `doc-${index}`);

    const handles = [];
    for (const documentId of ids) {
      handles.push((await contracts.openDocument(documentId))._unsafeUnwrap());
    }

    // The ninth pushed out the one used longest ago, which was closed.
    await vi.waitFor(() =>
      expect(deps.opened[0].release).toHaveBeenCalledTimes(1)
    );
    const closed = deps.opened.filter((pdf) => pdf.release.mock.calls.length);
    expect(closed).toHaveLength(1);

    // A view still holding the first document can go on using it.
    expect(await handles[0].pageText(0)).toBe('Order Form');
    expect(deps.client.getDocument).toHaveBeenCalledTimes(10);
    expect(deps.client.getDocument).toHaveBeenLastCalledWith({
      documentId: 'doc-0',
    });
  });

  it('closes its documents when the workspace goes', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.getDocument.mockReturnValue(okAsync(pdfBlob()));
    (await contracts.openDocument('msa'))._unsafeUnwrap();

    for (const dispose of disposers.splice(0)) dispose();

    await vi.waitFor(() =>
      expect(deps.opened[0].release).toHaveBeenCalledTimes(1)
    );
    expect(deps.opened).toHaveLength(1);
  });

  it('reports a PDF the service finds too large', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.importDocument.mockReturnValue(errAsync(refusal('too_large')));
    const imported = await contracts.importDocument(
      pdfFile('%PDF-1.7', 'Huge.pdf')
    );
    expect(imported._unsafeUnwrapErr()).toEqual({ kind: 'too_large' });
  });

  it('fetches a document once, and again after a failed try', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.getDocument.mockReturnValueOnce(errAsync(NETWORK_FAILURE));
    expect((await contracts.openDocument('msa'))._unsafeUnwrapErr()).toEqual({
      kind: 'storage_failed',
    });

    deps.client.getDocument.mockReturnValue(okAsync(pdfBlob()));
    (await contracts.openDocument('msa'))._unsafeUnwrap();
    (await contracts.openDocument('msa'))._unsafeUnwrap();
    expect(deps.client.getDocument).toHaveBeenCalledTimes(2);
    expect(deps.openPdf).toHaveBeenCalledTimes(1);
  });

  it('draws the PDF from every document of the packet', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.getDocument.mockReturnValue(okAsync(pdfBlob()));

    const pdf = await contracts.executedPdf({
      packet: draft('a'),
      sheet: EMPTY_SHEET,
      formatDate: (iso) => iso,
    });

    expect(pdf._unsafeUnwrap().size).toBe(2);
    expect(deps.client.getDocument.mock.calls).toEqual([
      [{ documentId: 'order-form' }],
      [{ documentId: 'msa' }],
    ]);
  });
});

describe('signing links and the audit log', () => {
  it('asks for a link and builds the address to open', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.createSigningLink.mockReturnValue(
      okAsync({ token: 'fresh-secret' })
    );

    const link = await contracts.signingLink('a', SARAH);

    expect(link._unsafeUnwrap()).toBe('https://app.example/sign#fresh-secret');
    expect(deps.client.createSigningLink).toHaveBeenCalledWith({
      packetId: 'a',
      recipientId: SARAH,
    });
  });

  it('reads the packet again after taking a link for another signer', async () => {
    const packet = sent('a');
    const { deps, contracts } = await openWorkspace([listed(packet)]);
    deps.client.createSigningLink.mockReturnValue(
      okAsync({ token: 'fresh-secret' })
    );
    // The service logged the link it handed out.
    deps.client.getPacket.mockReturnValue(
      okAsync(
        listed({
          ...packet,
          events: [
            ...packet.events,
            {
              ...packet.events[0],
              id: 'issued',
              type: 'audit.link_issued',
              recipientId: SARAH,
            },
          ],
        })
      )
    );

    (await contracts.signingLink('a', SARAH))._unsafeUnwrap();

    await when(
      () => contracts.packets()[0].events.at(-1)?.type === 'audit.link_issued'
    );
    expect(deps.client.getPacket).toHaveBeenCalledWith({ packetId: 'a' });
  });

  it('reads nothing again after the sender takes their own link', async () => {
    const { deps, contracts } = await openWorkspace([listed(sent('a'))]);
    deps.client.createSigningLink.mockReturnValue(
      okAsync({ token: 'fresh-secret' })
    );

    (await contracts.signingLink('a', AVERY))._unsafeUnwrap();

    expect(deps.client.getPacket).not.toHaveBeenCalled();
  });

  it('answers the audit check from the service, and rejects when it cannot ask', async () => {
    const { deps, contracts } = await openWorkspace();
    deps.client.checkAuditLog.mockReturnValueOnce(okAsync({ intact: false }));
    expect(await contracts.verifyLog(draft('a'))).toBe(false);

    deps.client.checkAuditLog.mockReturnValueOnce(errAsync(NETWORK_FAILURE));
    await expect(contracts.verifyLog(draft('a'))).rejects.toThrow();
  });
});

describe('a signing link', () => {
  const LINK = 'link-secret-0123456789';

  function openLink(deps = fakeSigningDeps()) {
    const signing = rooted(() => createServerSigning(deps, LINK));
    return { deps, signing };
  }

  it('opens the packet for the signer it belongs to', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    const { signing } = openLink(deps);
    expect(signing.session()).toEqual({ t: 'loading' });
    await when(() => signing.session().t !== 'loading');

    const session = signing.session();
    expect(session.t === 'ready' && session.recipient.name).toBe('Sarah Chen');
    expect(deps.client.session).toHaveBeenCalledWith(LINK);
  });

  it('opens a completed packet for a party to read, not to sign', async () => {
    const context = testContext();
    const completed = markSignedOffline(
      sent('a'),
      'Avery Lee',
      context
    )._unsafeUnwrap();
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'view', recipientId: SARAH, packet: completed })
    );
    deps.client.getDocument.mockReturnValue(okAsync(pdfBlob()));
    const { signing } = openLink(deps);
    await when(() => signing.session().t !== 'loading');

    const session = signing.session();
    expect(session.t === 'completed' && session.packet.completedAt).toBe(
      context.now
    );
    // A party downloads the packet through their link.
    const pdf = await signing.executedPdf({
      packet: completed,
      sheet: EMPTY_SHEET,
      formatDate: (iso) => iso,
    });
    expect(pdf._unsafeUnwrap().size).toBe(2);
    expect(deps.client.getDocument).toHaveBeenCalledWith(LINK, {
      documentId: 'msa',
    });
  });

  it('opens nothing for a link the service refuses', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(errAsync(refusal('link_unavailable')));
    const { signing } = openLink(deps);
    await when(() => signing.session().t !== 'loading');
    expect(signing.session()).toEqual({ t: 'unavailable' });
  });

  it('opens nothing for a recipient who is not on the packet', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: 'stranger', packet: sent('a') })
    );
    const { signing } = openLink(deps);
    await when(() => signing.session().t !== 'loading');
    expect(signing.session()).toEqual({ t: 'unavailable' });
  });

  it('sends the link’s secret with every step and keeps it out of the cache key', async () => {
    const deps = fakeSigningDeps();
    const { client } = deps;
    const packet = sent('a');
    client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet })
    );
    client.recordView.mockReturnValue(okAsync(null));
    client.acceptDisclosure.mockReturnValue(okAsync(null));
    client.sign.mockReturnValue(
      okAsync({
        mode: 'sign',
        recipientId: SARAH,
        packet: { ...packet, completedAt: '2026-11-10T19:26:47.000Z' },
      })
    );
    client.decline.mockReturnValue(okAsync(null));
    const { signing } = openLink(deps);
    await when(() => signing.session().t === 'ready');

    (await signing.recordView('Safari'))._unsafeUnwrap();
    (await signing.acceptDisclosure())._unsafeUnwrap();
    const input = { ...TYPED_SIGNATURE, values: { 'sarah-title': 'VP' } };
    const signed = (await signing.sign(input))._unsafeUnwrap();
    (await signing.decline('Changed my mind'))._unsafeUnwrap();

    expect(signed.completedAt).toBe('2026-11-10T19:26:47.000Z');
    // The service records the browser itself; none is sent.
    expect(client.recordView).toHaveBeenCalledWith(LINK);
    expect(client.acceptDisclosure).toHaveBeenCalledWith(LINK);
    expect(client.sign).toHaveBeenCalledWith(LINK, input);
    expect(client.decline).toHaveBeenCalledWith(LINK, {
      reason: 'Changed my mind',
    });
    const keys = deps.queryClient
      .getQueryCache()
      .getAll()
      .map((query) => JSON.stringify(query.queryKey));
    expect(keys).toHaveLength(1);
    expect(keys[0]).not.toContain(LINK);
  });

  it('closes the page when a step finds the link no longer works', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    deps.client.acceptDisclosure.mockReturnValue(
      errAsync(refusal('link_unavailable'))
    );
    const { signing } = openLink(deps);
    await when(() => signing.session().t === 'ready');

    const accepted = await signing.acceptDisclosure();

    expect(accepted._unsafeUnwrapErr()).toEqual({ kind: 'not_found' });
    await when(() => signing.session().t === 'unavailable');
  });

  it('says the link may have signed when it dies after a sign that was never answered', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    deps.client.acceptDisclosure.mockReturnValue(okAsync(null));
    // The signature is recorded, but the answer is lost on the way back.
    deps.client.sign.mockReturnValue(errAsync(NETWORK_FAILURE));
    const { signing } = openLink(deps);
    await when(() => signing.session().t === 'ready');
    const input = { ...TYPED_SIGNATURE, values: { 'sarah-title': 'VP' } };

    const first = await signing
      .acceptDisclosure()
      .andThen(() => signing.sign(input));
    expect(first._unsafeUnwrapErr()).toEqual({ kind: 'storage_failed' });
    expect(signing.session().t).toBe('ready');

    // Finish is pressed again; the link stopped working when it signed.
    deps.client.acceptDisclosure.mockReturnValue(
      errAsync(refusal('link_unavailable'))
    );
    await signing.acceptDisclosure();

    await when(() => signing.session().t === 'possibly_signed');
  });

  it('gives up on a link the service keeps failing to open, and opens it when asked again', async () => {
    vi.useFakeTimers();
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(errAsync(refusal('internal')));
    const { signing } = openLink(deps);
    const failed = when(() => signing.session().t === 'failed');

    // Each try waits longer than the one before.
    await vi.advanceTimersByTimeAsync(60_000);
    await failed;
    // The first try, and two more.
    expect(deps.client.session).toHaveBeenCalledTimes(3);

    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    signing.reload();
    const ready = when(() => signing.session().t === 'ready');
    await vi.advanceTimersByTimeAsync(1_000);
    await ready;
    vi.useRealTimers();
  });

  it('waits out a lost connection longer than a failing service', async () => {
    vi.useFakeTimers();
    const deps = fakeSigningDeps();
    const { signing } = openLink(deps);
    const failed = when(() => signing.session().t === 'failed');

    await vi.advanceTimersByTimeAsync(60_000);
    await failed;
    // The first try, and four more.
    expect(deps.client.session).toHaveBeenCalledTimes(5);
    vi.useRealTimers();
  });

  it('keeps the signer’s place when a step merely fails', async () => {
    const deps = fakeSigningDeps();
    deps.client.session.mockReturnValue(
      okAsync({ mode: 'sign', recipientId: SARAH, packet: sent('a') })
    );
    const { signing } = openLink(deps);
    await when(() => signing.session().t === 'ready');

    const accepted = await signing.acceptDisclosure();

    expect(accepted._unsafeUnwrapErr()).toEqual({ kind: 'storage_failed' });
    expect(signing.session().t).toBe('ready');
  });
});
