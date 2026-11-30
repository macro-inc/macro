import { v7 as uuidv7 } from 'uuid';
import type {
  ContractConvertedFrom,
  ContractDocumentSource,
  ContractRecipientRole,
  ContractSigningOrder,
  ImportContractDocumentData,
} from '../../../generated/storage/types.gen';
import {
  type IterationOptions,
  iterate,
  MacroError,
  paginate,
  unwrap,
} from '../../utils';
import type { MacroClient } from '../../utils/client';
import { rejectUnknownOptions } from '../../utils/options';
import { ContractDatabase } from './database';
import { ContractDocument } from './document';
import { Packet } from './packet';

/** Someone a new packet goes to. */
export interface NewPacketRecipient {
  /** Their name. */
  name: string;
  /**
   * The address their signing links are sent to. A recipient with the
   * sender's own address is the sender signing their own packet, such as a
   * countersigner: the server marks them `isSender`, emails them nothing,
   * and they sign from a link made with `packet.signingLink`.
   */
  email: string;
  /** `signer` signs; `copy` only receives the completed packet. Defaults to `signer`. */
  role?: ContractRecipientRole;
}

/** What `contracts.create` takes to start a draft packet. */
export interface CreatePacketOptions {
  /** The packet's title, as recipients see it. */
  title: string;
  /** PDFs from `contracts.importDocument()` that no packet holds yet, in signing order; 1 to 20. */
  documents: ContractDocument[];
  /** Who it goes to, at most 50. Signers sign in this order when `signingOrder` is `sequential`. */
  recipients: NewPacketRecipient[];
  /** The Contracts databases it lives in, from `contracts.databases()`; at least one. */
  databases: ContractDatabase[];
  /** `parallel` (the default) invites every signer at once; `sequential` invites each after the one before signed. */
  signingOrder?: ContractSigningOrder;
  /** The company it concerns. */
  company?: string;
  /** Days it stays open for signing once sent, at most 365. Thirty when left out. */
  expirationDays?: number;
  /** Days between automatic reminders to pending signers, at most 90. No reminders when left out. */
  reminderDays?: number;
}

/** A PDF to store for a packet, for `contracts.importDocument`. */
export interface ImportDocumentOptions {
  /** Its name as recipients see it, without an extension; at most 200 characters. */
  name: string;
  /** The PDF's bytes, at most 25 MiB. */
  bytes: Uint8Array<ArrayBuffer>;
  /** How many pages the PDF has; fields are placed by page, so it must be the real count. */
  pageCount: number;
  /** Where the PDF came from: `upload` (the default), or `drive` for a file already in Macro. */
  source?: ContractDocumentSource;
  /** The format it was converted from before import, if any. */
  convertedFrom?: ContractConvertedFrom;
}

/** The user's packets that changed after a mark, as `contracts.changes` returns them. */
export interface PacketChanges {
  /** The changed packets, oldest change first; at most 100 per read. */
  packets: Packet[];
  /** The mark to pass as `since` next time (RFC 3339). */
  asOf: string;
}

// The spec types this request body as a JSON array of byte values, but the
// route reads the raw `application/pdf` bytes: sent with `bodySerializer:
// null`, as the generated `uploadFile` sends its octet-stream body.
function pdfBody(
  bytes: Uint8Array<ArrayBuffer>,
): ImportContractDocumentData['body'] {
  const body: unknown = new Blob([bytes]);

  return body as ImportContractDocumentData['body'];
}

/**
 * Contracts: signing packets sent to people for e-signature, tracked from
 * draft to signed.
 *
 * @routing Use when preparing, sending or tracking a contract, agreement or other PDF for e-signature: creating a signing packet, placing signature fields, sending it, reminding or checking on signers, or voiding it; not editing a document's text or sending ordinary email.
 *
 * @agent
 * ## Signing packets
 *
 * - A packet holds the PDFs to sign, its recipients (signers and people who only get a copy), the fields placed on pages for them, and an audit log. `packet.status()` reads `draft`, then `sent`, `partially_signed` and `signed`, or `declined`, `voided` or `expired`.
 * - To prepare one: store each PDF with `importDocument`, pick a database from `databases()`, `create` the draft, then `saveFields` with at least one `signature` field for every signer. Nothing is sent until `packet.send`.
 * - A recipient signs on a public page from the link in their email; they need no Macro account. `packet.signingLink(recipient)` makes such a link to hand over yourself: anyone holding it can sign as that recipient.
 * - To see who signed since you last looked, read `changes(since)` and keep its `asOf` for the next read, instead of listing every packet again.
 * - A refusal is a `MacroApiError` whose `data.code` says why, such as `cannot_send`, `not_draft`, `not_in_flight` or `rate_limited`. A 404 on every call means Contracts is not enabled for the user.
 *
 * ## Sending needs the user's approval
 *
 * - Nothing reaches a recipient without the user seeing it. `packet.send`, `remind`, `void`, `merge` and `replaceDocument` email people outside the workspace, and each takes the user's reply approving that action, quoted verbatim in `userConfirmation`.
 * - Write the packet out in your reply first (title, documents, each recipient's name, address and role, signing order, expiry), ask whether to go ahead, and stop. Only once the user replies approving it, make the call with their reply quoted. Being asked to send a contract is a request to prepare the draft, never the approval.
 * - A sent packet cannot be unsent, only voided, and a void or a signed-offline mark cannot be undone.
 */
export class ContractsNamespace {
  constructor(private readonly client: MacroClient) {}

  /** A handle to a signing packet by id. Details load on first access. */
  byId(id: string): Packet {
    return Packet.byId(this.client, id);
  }

  /**
   * A handle to a stored PDF by id, such as one imported earlier that no packet holds yet.
   *
   * @readonly
   */
  documentById(id: string): ContractDocument {
    return ContractDocument.byId(this.client, id);
  }

  /**
   * The user's Contracts databases, oldest first; every packet lives in at least one.
   *
   * The first read sets up the starter databases (Customer Agreements,
   * Vendor MSAs, NDAs, Offer Letters).
   *
   * @readonly
   */
  async databases(): Promise<ContractDatabase[]> {
    const { databases } = unwrap(
      await this.client.storage.getContractsWorkspace(),
    );

    return databases.map((record) => ContractDatabase.from(record));
  }

  /**
   * Add a Contracts database, named in 1 to 100 characters.
   *
   * @write
   */
  async createDatabase(name: string): Promise<ContractDatabase> {
    const record = unwrap(
      await this.client.storage.createContractDatabase({ body: { name } }),
    );

    return ContractDatabase.from(record);
  }

  /**
   * The user's signing packets, newest first, auto-paginated; `maxItems` caps the total.
   *
   * Each handle already holds its packet, so `status()`, `title()` and the
   * other reads cost no request. Signature images are left out of a listing
   * and load with the first `recipients()` or `fields()` read that needs
   * them.
   *
   * @readonly
   */
  list(opts?: IterationOptions): AsyncGenerator<Packet> {
    return iterate('contracts.list', opts, {}, () =>
      paginate(async (before?: string) => {
        const page = unwrap(
          await this.client.storage.listContractPackets({ query: { before } }),
        );

        return {
          items: page.packets.map((record) => Packet.from(this.client, record)),
          nextCursor: page.next,
        };
      }),
    );
  }

  /**
   * The user's packets that changed after `since`, oldest change first, at most 100 per read; pass the returned `asOf` as the next `since`.
   *
   * For checking back on signers without listing every packet again. Start
   * from a time you choose, such as when you last looked, as a Date or an
   * RFC 3339 string; afterwards pass each read's `asOf` unchanged. A read
   * that returns 100 packets may have more behind it: read again from its
   * `asOf`. A change from the last half minute can be reported again by the
   * next read, and a packet deleted or merged away is not reported. Each
   * handle already holds its packet, as from `list`.
   *
   * @readonly
   */
  async changes(since: Date | string): Promise<PacketChanges> {
    const { packets, asOf } = unwrap(
      await this.client.storage.listContractPacketChanges({
        query: {
          since: since instanceof Date ? since.toISOString() : since,
        },
      }),
    );

    return {
      packets: packets.map((record) => Packet.from(this.client, record)),
      asOf,
    };
  }

  /**
   * Start a signing packet as a draft; nothing is sent until `packet.send`.
   *
   * Next, place fields with `packet.saveFields`: every signer needs at least
   * one `signature` field before the packet can be sent.
   *
   * @example Prepare a one-signer packet from a PDF in Macro, ready to show the user.
   * ```js
   * const stored = await macro.contracts.importDocument({
   *   name: 'Mutual NDA',
   *   bytes: await file.bytes(),
   *   pageCount: 3,
   *   source: 'drive',
   * });
   * const [database] = await macro.contracts.databases();
   * const packet = await macro.contracts.create({
   *   title: 'Mutual NDA',
   *   documents: [stored],
   *   recipients: [{ name: 'Grace Hopper', email: 'grace@example.com' }],
   *   databases: [database],
   * });
   * const [signer] = await packet.recipients();
   * await packet.saveFields([
   *   {
   *     recipient: signer,
   *     document: stored,
   *     page: 2,
   *     kind: 'signature',
   *     box: { xPct: 0.1, yPct: 0.8, widthPct: 0.3, heightPct: 0.05 },
   *   },
   * ]);
   * ```
   *
   * @write
   */
  async create(opts: CreatePacketOptions): Promise<Packet> {
    if (typeof opts !== 'object' || opts === null)
      throw new MacroError(
        'contracts.create takes an options object, { title, documents, recipients, databases }.',
      );
    rejectUnknownOptions('contracts.create', opts, {
      title: true,
      documents: true,
      recipients: true,
      databases: true,
      signingOrder: true,
      company: true,
      expirationDays: true,
      reminderDays: true,
    });

    const created = unwrap(
      await this.client.storage.createContractPacket({
        body: {
          title: opts.title,
          documents: opts.documents.map((document) => document.id),
          // Fields refer to a recipient by an id the creator supplies. The
          // server decides `isSender` from the address and ignores this value.
          recipients: opts.recipients.map((recipient) => ({
            id: uuidv7(),
            name: recipient.name,
            email: recipient.email,
            role: recipient.role ?? 'signer',
            isSender: false,
          })),
          databaseIds: opts.databases.map((database) => database.id),
          signingOrder: opts.signingOrder ?? 'parallel',
          company: opts.company,
          expirationDays: opts.expirationDays,
          reminderDays: opts.reminderDays,
        },
      }),
    );

    return Packet.from(this.client, { ...created, marksElided: false });
  }

  /**
   * Store a PDF for a packet, up to 25 MiB; pass the result to `create` or `packet.replaceDocument`.
   *
   * Only PDFs are taken (415, code `not_pdf`, for anything else). A stored
   * PDF that no packet takes is removed on its own after a day, or at once
   * with `document.discard()`.
   *
   * @write
   * @mcp-exclude Takes raw PDF bytes; MCP calls carry JSON only.
   */
  async importDocument(opts: ImportDocumentOptions): Promise<ContractDocument> {
    if (typeof opts !== 'object' || opts === null)
      throw new MacroError(
        'contracts.importDocument takes an options object, { name, bytes, pageCount }.',
      );
    rejectUnknownOptions('contracts.importDocument', opts, {
      name: true,
      bytes: true,
      pageCount: true,
      source: true,
      convertedFrom: true,
    });

    const record = unwrap(
      await this.client.storage.importContractDocument({
        query: {
          pageCount: opts.pageCount,
          source: opts.source,
          convertedFrom: opts.convertedFrom,
        },
        // The name travels percent-encoded in a header, which can hold any
        // UTF-8 name and keeps it out of the URL.
        headers: { 'x-macro-document-name': encodeURIComponent(opts.name) },
        body: pdfBody(opts.bytes),
        bodySerializer: null,
      }),
    );

    return ContractDocument.from(this.client, record);
  }
}
