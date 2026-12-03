import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { ContractsData } from '../context/contracts-context';
import type { CertificateSheet } from '../core/certificate-sheet';
import { findRecipient, MAX_DOCUMENT_BYTES } from '../core/packet';
import { packetStatus } from '../core/status';
import { fakeBrowser, TEST_STORAGE_KEY, VIEWER } from '../tests/local-store';
import {
  ACME_DRAFT,
  ACME_FIELDS,
  AVERY,
  DANA,
  SARAH,
  TYPED_SIGNATURE,
} from '../tests/packets';
import { localCompletionToken } from './local-contracts';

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

function open(browser: ReturnType<typeof fakeBrowser>, scope?: string) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    return browser.open(scope);
  });
}

// jsdom's File has no arrayBuffer(), which browsers provide.
const pdf = (text: string, name: string) =>
  Object.assign(new File([text], name), {
    arrayBuffer: async () => new TextEncoder().encode(text).buffer,
  });

async function sendAcme(contracts: ContractsData) {
  const draft = (await contracts.createDraft(ACME_DRAFT))._unsafeUnwrap();
  (await contracts.saveFields(draft.id, ACME_FIELDS))._unsafeUnwrap();
  return (await contracts.send(draft.id))._unsafeUnwrap();
}

describe('createLocalContracts', () => {
  it('starts with the starter databases and no packets', () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    expect(contracts.databases().map((database) => database.name)).toEqual([
      'Customer Agreements',
      'Vendor MSAs',
      'NDAs',
      'Offer Letters',
    ]);
    expect(contracts.packets()).toEqual([]);
  });

  it('seals every event it stores', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const sent = await sendAcme(contracts);

    expect(sent.events.map((event) => event.type)).toEqual([
      'contract.created',
      'contract.sent',
    ]);
    expect(sent.events.every((event) => event.hash?.length === 64)).toBe(true);
    expect(contracts.packets()).toEqual([sent]);
  });

  it('keeps a packet across a reload', async () => {
    const browser = fakeBrowser();
    const sent = await sendAcme(open(browser).context(VIEWER));

    const reopened = open(browser).context(VIEWER);
    expect(reopened.packets()).toEqual([sent]);
  });

  it('leaves a stored snapshot it cannot read untouched', async () => {
    const browser = fakeBrowser();
    browser.items.set(TEST_STORAGE_KEY, '{"packets":"nope"}');
    const contracts = open(browser).context(VIEWER);

    expect(contracts.loadFailed()).toBe(true);
    expect(contracts.packets()).toEqual([]);
    expect(
      (await contracts.createDraft(ACME_DRAFT))._unsafeUnwrapErr()
    ).toEqual({ kind: 'storage_failed' });
    expect(browser.items.get(TEST_STORAGE_KEY)).toBe('{"packets":"nope"}');
  });

  it('reports a write the browser refuses and keeps showing what is stored', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const draft = (await contracts.createDraft(ACME_DRAFT))._unsafeUnwrap();
    const other = open(browser).context(VIEWER);

    browser.setFull(true);
    const saved = await contracts.saveFields(draft.id, ACME_FIELDS);

    expect(saved._unsafeUnwrapErr()).toEqual({ kind: 'storage_failed' });
    expect(contracts.packets()[0].fields).toEqual([]);
    expect(other.packets()[0].fields).toEqual([]);
  });

  it('starts a change from what another tab stored, not from its own copy', async () => {
    const browser = fakeBrowser();
    const first = open(browser).context(VIEWER);
    const second = open(browser).context(VIEWER);

    // Both tabs write at once; each must build on the other's result.
    const [one, two] = await Promise.all([
      first.createDraft({ ...ACME_DRAFT, title: 'From the first tab' }),
      second.createDraft({ ...ACME_DRAFT, title: 'From the second tab' }),
    ]);

    expect(one.isOk() && two.isOk()).toBe(true);
    const titles = (contracts: ContractsData) =>
      contracts
        .packets()
        .map((packet) => packet.title)
        .sort();
    expect(titles(first)).toEqual([
      'From the first tab',
      'From the second tab',
    ]);
    expect(titles(second)).toEqual(titles(first));
  });

  it('loses no write between tabs in a browser without Web Locks', async () => {
    const browser = fakeBrowser({ locks: false });
    const first = open(browser).context(VIEWER);
    const second = open(browser).context(VIEWER);

    // Each tab only queues its own writes here, so both start from the same
    // snapshot; the slower one must notice and redo its change.
    const [one, two] = await Promise.all([
      first.createDraft({ ...ACME_DRAFT, title: 'From the first tab' }),
      second.createDraft({ ...ACME_DRAFT, title: 'From the second tab' }),
    ]);

    expect(one.isOk() && two.isOk()).toBe(true);
    const stored = open(browser).context(VIEWER);
    expect(
      stored
        .packets()
        .map((packet) => packet.title)
        .sort()
    ).toEqual(['From the first tab', 'From the second tab']);
  });

  it('keeps one account from seeing packets of another', async () => {
    const browser = fakeBrowser();
    await sendAcme(open(browser, 'owner').context(VIEWER));

    const other = open(browser, 'someone-else').context(VIEWER);
    expect(other.packets()).toEqual([]);
  });

  it('refuses a write once its store has closed', async () => {
    const browser = fakeBrowser();
    const contracts = createRoot((dispose) => {
      const opened = browser.open().context(VIEWER);
      // The account signs out: the workspace and its store go away.
      dispose();
      return opened;
    });

    const late = await contracts.createDraft(ACME_DRAFT);

    expect(late._unsafeUnwrapErr()).toEqual({ kind: 'storage_failed' });
    expect(browser.items.size).toBe(0);
  });

  it('drops a write that was in flight when its store closed', async () => {
    const browser = fakeBrowser();
    let signOut = () => {};
    const contracts = createRoot((dispose) => {
      signOut = dispose;
      return browser.open().context(VIEWER);
    });

    // The write has read storage and is sealing its events when the
    // account signs out; it must not be stored afterwards.
    const resume = browser.pauseWrites();
    const creating = contracts.createDraft(ACME_DRAFT);
    const importing = contracts.importDocument(
      pdf('%PDF-1.7 body', 'Order Form.pdf')
    );
    signOut();
    resume();

    expect((await creating)._unsafeUnwrapErr()).toEqual({
      kind: 'storage_failed',
    });
    expect((await importing)._unsafeUnwrapErr()).toEqual({
      kind: 'storage_failed',
    });
    expect(browser.items.size).toBe(0);
    expect(browser.documents.size).toBe(0);
  });

  it('keeps a packet in place when it changes', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const first = (
      await contracts.createDraft({ ...ACME_DRAFT, title: 'First' })
    )._unsafeUnwrap();
    await contracts.createDraft({ ...ACME_DRAFT, title: 'Second' });
    (await contracts.saveFields(first.id, ACME_FIELDS))._unsafeUnwrap();

    expect(contracts.packets().map((packet) => packet.title)).toEqual([
      'First',
      'Second',
    ]);
  });

  it('refuses a transition on a packet that does not exist', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    expect((await contracts.send('missing'))._unsafeUnwrapErr()).toEqual({
      kind: 'not_found',
    });
  });

  it('runs overlapping writes in turn so neither is lost', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const [first, second] = await Promise.all([
      contracts.createDraft({ ...ACME_DRAFT, title: 'First' }),
      contracts.createDraft({ ...ACME_DRAFT, title: 'Second' }),
    ]);

    expect(first.isOk() && second.isOk()).toBe(true);
    expect(
      contracts
        .packets()
        .map((packet) => packet.title)
        .sort()
    ).toEqual(['First', 'Second']);
  });

  it('gives a signing link only to a signer whose turn it is', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const sent = await sendAcme(contracts);
    const token = findRecipient(sent, SARAH)?.access?.token ?? '';

    const link = await contracts.signingLink(sent.id, SARAH);
    expect(link._unsafeUnwrap()).toBe(`https://app.example/sign#${token}`);
    // A link taken for someone else goes on the record, once per link.
    const issued = contracts
      .packets()[0]
      .events.filter((event) => event.type === 'audit.link_issued');
    expect(issued).toMatchObject([{ actor: 'Avery Lee', recipientId: SARAH }]);

    // Signing is in order: the second signer has no link yet.
    const early = await contracts.signingLink(sent.id, AVERY);
    expect(early._unsafeUnwrapErr()).toEqual({ kind: 'not_your_turn' });
    const unknown = await contracts.signingLink('missing', SARAH);
    expect(unknown._unsafeUnwrapErr()).toEqual({ kind: 'not_found' });
  });

  it('does not record the sender taking their own link', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const sent = await sendAcme(contracts);
    const token = findRecipient(sent, SARAH)?.access?.token ?? '';
    const signing = open(browser).signing(() => token);
    (await signing.acceptDisclosure())._unsafeUnwrap();
    (
      await signing.sign({
        ...TYPED_SIGNATURE,
        values: { 'sarah-title': 'VP, Operations' },
      })
    )._unsafeUnwrap();

    // It is now the sender's turn to countersign.
    (await contracts.signingLink(sent.id, AVERY))._unsafeUnwrap();

    const types = contracts.packets()[0].events.map((event) => event.type);
    expect(types).not.toContain('audit.link_issued');
  });

  it('marks the sender by their address, whatever the draft says', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const draft = (
      await contracts.createDraft({
        ...ACME_DRAFT,
        recipients: ACME_DRAFT.recipients.map((recipient) => ({
          ...recipient,
          email: recipient.email.toUpperCase(),
          isSender: !recipient.isSender,
        })),
      })
    )._unsafeUnwrap();

    expect(
      draft.recipients.map((recipient) => [recipient.id, recipient.isSender])
    ).toEqual([
      [SARAH, false],
      [AVERY, true],
      [DANA, false],
    ]);
  });

  it('loads a packet whole, and reports one that is not there', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const sent = await sendAcme(contracts);

    expect((await contracts.loadPacket(sent.id))._unsafeUnwrap()).toEqual(sent);
    expect((await contracts.loadPacket('missing'))._unsafeUnwrapErr()).toEqual({
      kind: 'not_found',
    });
  });
});

describe('deleteDraft', () => {
  it('removes a draft and the documents only it used', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const document = (
      await contracts.importDocument(pdf('%PDF-1.7 body', 'Order Form.pdf'))
    )._unsafeUnwrap();
    const draft = (
      await contracts.createDraft({ ...ACME_DRAFT, documents: [document] })
    )._unsafeUnwrap();
    expect(browser.documents.has(document.id)).toBe(true);

    (await contracts.deleteDraft(draft.id))._unsafeUnwrap();

    expect(contracts.packets()).toEqual([]);
    expect(browser.documents.has(document.id)).toBe(false);
  });

  it('refuses to delete a packet that was sent', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const sent = await sendAcme(contracts);

    expect((await contracts.deleteDraft(sent.id))._unsafeUnwrapErr()).toEqual({
      kind: 'not_draft',
    });
    expect(contracts.packets()).toEqual([sent]);
  });

  it('reports a packet that is not there', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    expect((await contracts.deleteDraft('missing'))._unsafeUnwrapErr()).toEqual(
      { kind: 'not_found' }
    );
  });
});

describe('mergePackets', () => {
  it('folds one packet into another and removes the one folded in', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const target = (await contracts.createDraft(ACME_DRAFT))._unsafeUnwrap();
    const source = (
      await contracts.createDraft({
        ...ACME_DRAFT,
        title: 'Acme MSA, second copy',
        databaseIds: ['ndas'],
      })
    )._unsafeUnwrap();

    const merged = (
      await contracts.mergePackets(target.id, source.id)
    )._unsafeUnwrap();

    expect(contracts.packets().map((packet) => packet.id)).toEqual([target.id]);
    expect(merged.databaseIds).toEqual(['customer-agreements', 'ndas']);
    // The merge is sealed into the target's log like any other entry.
    expect(merged.events.at(-1)?.type).toBe('audit.packets_merged');
    expect(await contracts.verifyLog(merged)).toBe(true);
    expect(merged.merged?.[0].id).toBe(source.id);
  });

  it('reports a packet that is not there', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const target = (await contracts.createDraft(ACME_DRAFT))._unsafeUnwrap();
    expect(
      (await contracts.mergePackets(target.id, 'missing'))._unsafeUnwrapErr()
    ).toEqual({ kind: 'not_found' });
  });

  it('drops the stored copy of a document both packets held', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    // The same PDF uploaded twice: two stored copies, one set of bytes.
    const first = (
      await contracts.importDocument(pdf('%PDF-1.7 body', 'MSA.pdf'))
    )._unsafeUnwrap();
    const again = (
      await contracts.importDocument(pdf('%PDF-1.7 body', 'MSA.pdf'))
    )._unsafeUnwrap();
    const target = (
      await contracts.createDraft({ ...ACME_DRAFT, documents: [first] })
    )._unsafeUnwrap();
    const source = (
      await contracts.createDraft({ ...ACME_DRAFT, documents: [again] })
    )._unsafeUnwrap();

    const merged = (
      await contracts.mergePackets(target.id, source.id)
    )._unsafeUnwrap();

    expect(merged.documents.map((document) => document.id)).toEqual([first.id]);
    expect(browser.documents.has(first.id)).toBe(true);
    expect(browser.documents.has(again.id)).toBe(false);
  });
});

describe('scheduled reminders', () => {
  it('records a reminder when a store opens after the cadence has passed', async () => {
    const browser = fakeBrowser();
    const sent = await sendAcme(open(browser).context(VIEWER));

    browser.setNow('2026-11-13T09:00:00.000Z');
    const later = open(browser).context(VIEWER);
    await vi.waitFor(() =>
      expect(later.packets()[0].events.at(-1)).toMatchObject({
        type: 'audit.reminder_sent',
        actor: 'Macro',
        recipientId: SARAH,
      })
    );
    expect(later.packets()[0].lastReminderAt).toBe('2026-11-13T09:00:00.000Z');
    expect(later.packets()[0].id).toBe(sent.id);
  });
});

describe('executedPdf', () => {
  it('builds the PDF from every document of the packet, opened', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const first = (
      await contracts.importDocument(pdf('%PDF-1.7 one', 'Order Form.pdf'))
    )._unsafeUnwrap();
    const second = (
      await contracts.importDocument(pdf('%PDF-1.7 two', 'MSA.pdf'))
    )._unsafeUnwrap();
    const draft = (
      await contracts.createDraft({ ...ACME_DRAFT, documents: [first, second] })
    )._unsafeUnwrap();

    const file = (
      await contracts.executedPdf({
        packet: draft,
        sheet: EMPTY_SHEET,
        formatDate: (iso) => iso,
      })
    )._unsafeUnwrap();

    expect(file.type).toBe('application/pdf');
    // The stand-in builder writes one byte per opened document.
    expect(file.size).toBe(2);
  });

  it('reports a packet whose document bytes are gone', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const draft = (await contracts.createDraft(ACME_DRAFT))._unsafeUnwrap();

    const file = await contracts.executedPdf({
      packet: draft,
      sheet: EMPTY_SHEET,
      formatDate: (iso) => iso,
    });
    expect(file._unsafeUnwrapErr()).toEqual({ kind: 'missing' });
  });
});

describe('verifyLog', () => {
  it('accepts a log as stored and rejects one with an entry changed', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const sent = await sendAcme(contracts);
    expect(await contracts.verifyLog(sent)).toBe(true);

    const [created, ...rest] = sent.events;
    const edited = {
      ...sent,
      events: [{ ...created, at: '2020-01-01T00:00:00.000Z' }, ...rest],
    };
    expect(await contracts.verifyLog(edited)).toBe(false);
  });
});

describe('importDocument', () => {
  it('describes a PDF and stores it for opening', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const document = (
      await contracts.importDocument(pdf('%PDF-1.7 body', 'Order Form.pdf'))
    )._unsafeUnwrap();

    expect(document).toMatchObject({
      name: 'Order Form',
      pageCount: 3,
      source: 'upload',
      sha256: 'f'.repeat(64),
    });
    expect((await contracts.openDocument(document.id)).isOk()).toBe(true);
  });

  it('refuses a file that is not a PDF', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    const result = await contracts.importDocument(
      pdf('PK zip bytes', 'Agreement.docx')
    );
    expect(result._unsafeUnwrapErr()).toEqual({ kind: 'not_pdf' });
  });

  it('refuses a PDF larger than a packet may hold', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const huge = Object.defineProperty(pdf('%PDF-1.7', 'Huge.pdf'), 'size', {
      value: MAX_DOCUMENT_BYTES + 1,
    });

    expect((await contracts.importDocument(huge))._unsafeUnwrapErr()).toEqual({
      kind: 'too_large',
    });
    expect(browser.documents.size).toBe(0);
  });

  it('forgets an imported document no packet used', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const document = (
      await contracts.importDocument(pdf('%PDF-1.7 body', 'Order Form.pdf'))
    )._unsafeUnwrap();

    await contracts.discardDocument(document.id);

    expect(browser.documents.has(document.id)).toBe(false);
  });

  it('keeps a document whose packet is still being stored', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const document = (
      await contracts.importDocument(pdf('%PDF-1.7 body', 'Order Form.pdf'))
    )._unsafeUnwrap();

    // The dialog is cancelled while Create is still in flight.
    const creating = contracts.createDraft({
      ...ACME_DRAFT,
      documents: [document],
    });
    await contracts.discardDocument(document.id);
    (await creating)._unsafeUnwrap();

    expect(browser.documents.has(document.id)).toBe(true);
  });

  it('keeps a document a packet uses when asked to forget it', async () => {
    const browser = fakeBrowser();
    const contracts = open(browser).context(VIEWER);
    const document = (
      await contracts.importDocument(pdf('%PDF-1.7 body', 'Order Form.pdf'))
    )._unsafeUnwrap();
    await contracts.createDraft({ ...ACME_DRAFT, documents: [document] });

    await contracts.discardDocument(document.id);

    expect(browser.documents.has(document.id)).toBe(true);
  });

  it('reports a document whose bytes are gone', async () => {
    const contracts = open(fakeBrowser()).context(VIEWER);
    expect(
      (await contracts.openDocument('never-stored'))._unsafeUnwrapErr()
    ).toEqual({ kind: 'missing' });
  });
});

describe('signing', () => {
  it('lets the invited signer sign from another tab, and the sender sees it', async () => {
    const browser = fakeBrowser();
    const workspace = open(browser).context(VIEWER);
    const sent = await sendAcme(workspace);
    const token = findRecipient(sent, SARAH)?.access?.token ?? '';

    const signing = open(browser).signing(() => token);
    const session = signing.session();
    expect(session.t === 'ready' && session.recipient.name).toBe('Sarah Chen');

    browser.setNow('2026-11-10T19:26:47.000Z');
    (await signing.acceptDisclosure())._unsafeUnwrap();
    (
      await signing.sign({
        ...TYPED_SIGNATURE,
        values: { 'sarah-title': 'VP, Operations' },
      })
    )._unsafeUnwrap();

    const updated = workspace.packets()[0];
    expect(packetStatus(updated, workspace.now())).toBe('partially_signed');
    expect(findRecipient(updated, SARAH)?.signedAt).toBe(
      '2026-11-10T19:26:47.000Z'
    );
    // A used link no longer opens the packet.
    expect(signing.session()).toEqual({ t: 'unavailable' });
  });

  it('records no signature when consent cannot be stored', async () => {
    const browser = fakeBrowser();
    const workspace = open(browser).context(VIEWER);
    const sent = await sendAcme(workspace);
    const token = findRecipient(sent, SARAH)?.access?.token ?? '';
    const signing = open(browser).signing(() => token);

    // The page chains the two steps exactly like this on Finish.
    browser.setFull(true);
    const finished = await signing.acceptDisclosure().andThen(() =>
      signing.sign({
        ...TYPED_SIGNATURE,
        values: { 'sarah-title': 'VP, Operations' },
      })
    );
    browser.setFull(false);

    expect(finished._unsafeUnwrapErr()).toEqual({ kind: 'storage_failed' });
    const stored = open(browser).context(VIEWER).packets()[0];
    expect(findRecipient(stored, SARAH)?.disclosureAcceptedAt).toBeUndefined();
    expect(findRecipient(stored, SARAH)?.signedAt).toBeUndefined();
    // The link still works, so the signer can try again.
    expect(signing.session().t).toBe('ready');
  });

  it('opens a completed packet for its parties, and for nobody before then', async () => {
    const browser = fakeBrowser();
    const workspace = open(browser).context(VIEWER);
    const sent = await sendAcme(workspace);
    // A party who only receives a copy holds a completion link too.
    const party = open(browser).signing(() =>
      localCompletionToken(sent.id, DANA)
    );
    expect(party.session()).toEqual({ t: 'unavailable' });

    (await workspace.markSignedOffline(sent.id))._unsafeUnwrap();

    const session = party.session();
    expect(session.t === 'completed' && session.recipient.name).toBe(
      'Dana Whitfield'
    );
    expect(session.t === 'completed' && session.packet.id).toBe(sent.id);
    // Completed means read-only: the link signs nothing.
    expect((await party.acceptDisclosure())._unsafeUnwrapErr()).toEqual({
      kind: 'not_in_flight',
    });
    const stranger = open(browser).signing(() =>
      localCompletionToken(sent.id, 'nobody')
    );
    expect(stranger.session()).toEqual({ t: 'unavailable' });
  });

  it('does not open a packet for an unknown token', () => {
    const signing = open(fakeBrowser()).signing(() => 'not-a-token');
    expect(signing.session()).toEqual({ t: 'unavailable' });
  });

  it('closes the link once the signing window has passed', async () => {
    const browser = fakeBrowser();
    const sent = await sendAcme(open(browser).context(VIEWER));
    const token = findRecipient(sent, SARAH)?.access?.token ?? '';

    browser.setNow('2026-12-20T00:00:00.000Z');
    const signing = open(browser).signing(() => token);
    expect(signing.session()).toEqual({ t: 'unavailable' });
  });
});
