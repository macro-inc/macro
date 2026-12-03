import { v7 as uuidv7 } from 'uuid';
import type {
  ContractFieldBox,
  ContractFieldKind,
  ContractFieldValue,
  ContractListedPacket,
  ContractsAuditCheck,
} from '../../../generated/storage/types.gen';
import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { forgetCachedDetail, MacroEntity } from '../entity';
import { User } from '../users/user';
import { ContractDatabase } from './database';
import { ContractDocument } from './document';
import { PacketRecipient } from './recipient';
import { type PacketStatus, packetStatus } from './status';

/** A field placed on a page of a packet's document for one recipient to complete. */
export interface PacketField {
  /** Who completes it; one of this packet's `recipients()`. */
  recipient: PacketRecipient;
  /** The document it is on; one of this packet's `documents()`. */
  document: ContractDocument;
  /** Zero-based page index within the document. */
  page: number;
  /** What it collects. A signer needs at least one `signature` field. */
  kind: ContractFieldKind;
  /** Its box as fractions of the page, each from 0 to 1, measured from the top left. */
  box: ContractFieldBox;
  /** Whether signing waits for it; `true` when left out. */
  required?: boolean;
  /** What the signer entered, once they signed. `saveFields` ignores it. */
  value?: ContractFieldValue;
}

/** The user's approval that every packet call emailing people outside the workspace carries. */
export interface PacketConfirmation {
  /**
   * The user's own reply approving this specific action on this packet,
   * quoted verbatim, such as their "yes, send it" after you wrote the packet
   * out for them. Never the request that asked for it, and never your own
   * words.
   */
  userConfirmation: string;
}

/** One of a packet's PDFs, as `packet.download()` returns it. */
export interface PacketDownload {
  /** The document's name as recipients see it, without an extension. */
  name: string;
  /** The PDF's bytes as imported. */
  bytes: Uint8Array<ArrayBuffer>;
}

/** Throws unless the call carries the user's quoted approval. */
function requireConfirmation(
  method: string,
  options: PacketConfirmation | undefined,
): void {
  const quoted = options?.userConfirmation;
  if (typeof quoted === 'string' && quoted.trim()) return;

  throw new MacroError(
    `${method} needs \`userConfirmation\`: the user's own reply approving it, quoted verbatim.`,
  );
}

/**
 * A signing packet (a contract out for e-signature): the PDFs to sign, the
 * people they go to, the fields placed on pages for them, and an audit log.
 * A packet is a draft until sent; {@link status} says where it stands.
 */
export class Packet extends MacroEntity<ContractListedPacket> {
  /** A handle to a packet by id. Details load on first access. */
  static byId(client: MacroClient, id: string): Packet {
    return new Packet(client, id);
  }

  /**
   * @internal A packet the API returned. One from a listing has
   * `marksElided` set when its signature images were left out; those load
   * with the first read that needs them.
   */
  static from(client: MacroClient, record: ContractListedPacket): Packet {
    return new Packet(client, record.id, record);
  }

  protected async fetch(): Promise<ContractListedPacket> {
    return unwrap(
      await this.client.storage.getContractPacket({
        path: { packet: this.id },
      }),
    );
  }

  /**
   * The packet with its signature images. A listing leaves drawn and
   * uploaded signatures out, so a handle seeded from one reloads once.
   */
  private async withSignatures(): Promise<ContractListedPacket> {
    const detail = await this.detail.get();
    if (!detail.marksElided) return detail;

    this.detail.clear();
    return this.detail.get();
  }

  /** Throws unless `recipient` is on this packet. */
  private own(method: string, recipient: PacketRecipient): PacketRecipient {
    if (recipient.packet.id === this.id) return recipient;

    throw new MacroError(
      `${method}: the recipient belongs to another packet; use one of this packet's recipients().`,
    );
  }

  /** The packet's title, as recipients see it. */
  readonly title = this.field('title');

  /** The company it concerns, if set. */
  readonly company = this.field('company');

  /** Who sent it. */
  readonly owner = this.mappedField('owner', (owner) =>
    User.byId(this.client, owner.id),
  );

  /** The Contracts databases it lives in; never empty. */
  readonly databases = this.mappedField('databaseIds', (ids) =>
    ids.map((id) => ContractDatabase.byId(id)),
  );

  /** `parallel` invites every signer at once; `sequential` invites them in list order. */
  readonly signingOrder = this.field('signingOrder');

  /** Days it stays open for signing once sent. */
  readonly expirationDays = this.field('expirationDays');

  /** Days between automatic reminders to pending signers, if any. */
  readonly reminderDays = this.field('reminderDays');

  /** When it was created (RFC 3339). */
  readonly createdAt = this.field('createdAt');

  /** When it was sent (RFC 3339); unset on a draft. */
  readonly sentAt = this.field('sentAt');

  /** When its signing window closes (RFC 3339); unset on a draft. */
  readonly expiresAt = this.field('expiresAt');

  /** When the last signer signed, or it was marked signed offline (RFC 3339). */
  readonly completedAt = this.field('completedAt');

  /** When pending signers were last reminded (RFC 3339). */
  readonly lastReminderAt = this.field('lastReminderAt');

  /** When the sender voided it (RFC 3339). */
  readonly voidedAt = this.field('voidedAt');

  /** Why the sender voided it. */
  readonly voidReason = this.field('voidReason');

  /** Who marked it signed offline and when, if the sender did. */
  readonly statusOverride = this.field('statusOverride');

  /** Its audit log, oldest first: created, sent, viewed, signed and the rest. */
  readonly events = this.field('events');

  /** Packets merged into this one, oldest first, each with the log it had. */
  readonly merged = this.field('merged');

  /**
   * Where the packet stands now: `draft`, `sent`, `partially_signed`, `signed`, `declined`, `voided` or `expired`.
   *
   * Derived from the packet as the server and the app derive it; the server
   * stores no status. A packet marked signed offline reads `signed`.
   *
   * @readonly
   */
  async status(): Promise<PacketStatus> {
    return packetStatus(await this.detail.get(), new Date());
  }

  /**
   * Who the packet goes to, signers in signing order, each with what they have done and their adopted signature.
   *
   * @readonly
   */
  async recipients(): Promise<PacketRecipient[]> {
    const { recipients } = await this.withSignatures();

    return recipients.map((record) => PacketRecipient.from(this, record));
  }

  /**
   * The PDFs to sign, in order.
   *
   * @readonly
   */
  async documents(): Promise<ContractDocument[]> {
    const { documents } = await this.detail.get();

    return documents.map((record) =>
      ContractDocument.from(this.client, record),
    );
  }

  /**
   * The fields placed on its documents, each with its recipient, document, page and box, and what the signer entered.
   *
   * @readonly
   */
  async fields(): Promise<PacketField[]> {
    const detail = await this.withSignatures();
    const recipients = new Map(
      detail.recipients.map((record) => [
        record.id,
        PacketRecipient.from(this, record),
      ]),
    );
    const documents = new Map(
      detail.documents.map((record) => [
        record.id,
        ContractDocument.from(this.client, record),
      ]),
    );

    return detail.fields.map((field) => ({
      recipient:
        recipients.get(field.recipientId) ??
        PacketRecipient.byId(this, field.recipientId),
      document:
        documents.get(field.documentId) ??
        ContractDocument.byId(this.client, field.documentId),
      page: field.page,
      kind: field.kind,
      box: field.box,
      required: field.required,
      value: field.value ?? undefined,
    }));
  }

  /**
   * Replace every field of this draft with `fields`; a field left out is removed. Only a draft's fields can change.
   *
   * To add one, pass `[...(await packet.fields()), added]`. Every signer
   * needs at least one `signature` field before the packet can be sent.
   * Each `box` must lie on its page. Refused (409, code `not_draft`) once
   * the packet was sent. Returns this handle.
   *
   * @write
   * @idempotent
   */
  async saveFields(fields: PacketField[]): Promise<this> {
    if (!Array.isArray(fields))
      throw new MacroError(
        'packet.saveFields takes an array of fields, [{ recipient, document, page, kind, box }].',
      );

    // The draft's fields are replaced whole and nothing refers to a draft
    // field by id, so each save mints fresh ids instead of exposing them.
    const placed = fields.map((field) => ({
      id: uuidv7(),
      recipientId: this.own('packet.saveFields', field.recipient).id,
      documentId: field.document.id,
      page: field.page,
      kind: field.kind,
      box: field.box,
      required: field.required ?? true,
    }));
    await this.mutate((client) =>
      client.storage.saveContractPacketFields({
        path: { packet: this.id },
        body: { fields: placed },
      }),
    );

    return this;
  }

  /**
   * Send this draft for signature only after the user replied approving it, quoting that reply in `userConfirmation`; never on the request that asked for it.
   *
   * Sending emails a signing link to every signer whose turn it is (all of
   * them, or the first when the order is `sequential`) and opens the signing
   * window. Write the packet out for the user first: title, documents, each
   * recipient's name, address and role, signing order and expiry; ask
   * whether to send it, and stop. Call this in a later turn on their
   * approving reply; a blank `userConfirmation` is refused. The send takes
   * effect at once and cannot be unsent, only voided. Refused with code
   * `cannot_send` (409) until every signer has a signature field, and
   * `rate_limited` (429) when the sender's mail allowance is spent. Returns
   * this handle.
   *
   * @send
   * @openworld
   */
  async send(options: PacketConfirmation): Promise<this> {
    requireConfirmation('packet.send', options);
    await this.mutate((client) =>
      client.storage.sendContractPacket({ path: { packet: this.id } }),
    );

    return this;
  }

  /**
   * Email a reminder to the signers whose turn it is, only after the user replied approving it, quoting that reply in `userConfirmation`.
   *
   * Only a packet out for signature (`sent` or `partially_signed`) can be
   * reminded; otherwise it is refused with code `not_in_flight` (409), and
   * with `rate_limited` (429) when the sender's mail allowance is spent. A
   * packet with `reminderDays` set is already reminded on its own. Returns
   * this handle.
   *
   * @send
   * @openworld
   */
  async remind(options: PacketConfirmation): Promise<this> {
    requireConfirmation('packet.remind', options);
    await this.mutate((client) =>
      client.storage.remindContractPacketSigners({
        path: { packet: this.id },
      }),
    );

    return this;
  }

  /**
   * Withdraw a packet that is out for signature, only after the user replied approving it, quoting that reply in `userConfirmation`. It cannot be undone.
   *
   * Every signing link stops working, and everyone already asked to sign,
   * or who has signed, is emailed that it was voided with `reason` (at most
   * 1000 characters, shown to them). Only a `sent` or `partially_signed`
   * packet can be voided (409, code `not_in_flight`); delete a draft with
   * {@link delete} instead. Returns this handle.
   *
   * @destructive
   * @openworld
   */
  async void(reason: string, options: PacketConfirmation): Promise<this> {
    requireConfirmation('packet.void', options);
    await this.mutate((client) =>
      client.storage.voidContractPacket({
        path: { packet: this.id },
        body: { reason },
      }),
    );

    return this;
  }

  /**
   * Delete this draft for good; only a packet that was never sent can be deleted, so void a sent one instead.
   *
   * Its documents are removed with it. Refused (409, code `not_draft`) once
   * the packet was sent.
   *
   * @destructive
   */
  async delete(): Promise<void> {
    await this.mutate((client) =>
      client.storage.deleteContractDraft({ path: { packet: this.id } }),
    );
  }

  /**
   * Record that the packet was signed outside Macro (in wet ink, say), only when the user asks; it cannot be undone.
   *
   * The packet reads `signed` from then on with an offline tag, every
   * signing link stops working, and nobody is emailed. Only a packet that
   * was sent and is not already signed or voided can be marked (409, code
   * `not_in_flight`). Returns this handle.
   *
   * @destructive
   */
  async markSignedOffline(): Promise<this> {
    await this.mutate((client) =>
      client.storage.markContractPacketSignedOffline({
        path: { packet: this.id },
      }),
    );

    return this;
  }

  /**
   * Fold `source` into this packet and delete `source`, only after the user replied approving the merge, quoting that reply in `userConfirmation`.
   *
   * For a packet created by mistake instead of updating this one. This
   * packet gains the source's documents, recipients, fields and databases; a
   * document with the same bytes and a recipient with the same address are
   * kept once. The source is removed: its signatures are discarded and its
   * signing links stop working, while its log stays readable under
   * {@link merged}. When this packet is already out for signature, its own
   * signatures are cleared too and its signers are emailed new links. Both
   * packets must be a draft or out for signature (409, code `cannot_merge`).
   * Returns this handle; the `source` handle no longer resolves.
   *
   * @destructive
   * @openworld
   */
  async merge(source: Packet, options: PacketConfirmation): Promise<this> {
    requireConfirmation('packet.merge', options);
    await this.mutate((client) =>
      client.storage.mergeContractPackets({
        path: { packet: this.id },
        body: { sourceId: source.id },
      }),
    );
    forgetCachedDetail([source]);

    return this;
  }

  /**
   * Swap one document of a packet out for signature for a revised PDF, only after the user replied approving it, quoting that reply in `userConfirmation`.
   *
   * Signing starts over: every signature and entered value is cleared, every
   * signing link stops working, and the first signers are emailed new links.
   * `replacement` is a PDF from `contracts.importDocument()` that no packet
   * holds yet. Fields stay where they were placed, except on pages the
   * revision no longer has; a revision that would leave a signer with no
   * signature field is refused (409, code `signature_field_lost`). Only a
   * `sent` or `partially_signed` packet can take one (409, code
   * `not_in_flight`). Returns this handle.
   *
   * @destructive
   * @openworld
   */
  async replaceDocument(
    document: ContractDocument,
    replacement: ContractDocument,
    options: PacketConfirmation,
  ): Promise<this> {
    requireConfirmation('packet.replaceDocument', options);
    await this.mutate((client) =>
      client.storage.replaceContractPacketDocument({
        path: { packet: this.id, document: document.id },
        body: { replacementId: replacement.id },
      }),
    );

    return this;
  }

  /**
   * A fresh signing link for a signer whose turn it is; anyone holding it can sign as that recipient, so give it only to them or to the user.
   *
   * The link opens the public signing page, which needs no account, and
   * carries its secret after the `#`. It works until the recipient signs or
   * the packet is voided, replaced or expires. Taking a link for someone
   * other than the sender is recorded in the packet's audit log
   * (`audit.link_issued`). For the sender's own signature (`isSender`), hand
   * the link to the user. Refused (409) with code `not_in_flight` unless the
   * packet is out for signature, and `not_your_turn` for a recipient who is
   * waiting, has signed or only receives a copy (see `awaitingSignature`);
   * links count against the sender's mail allowance (429, `rate_limited`).
   *
   * @write
   */
  async signingLink(recipient: PacketRecipient): Promise<string> {
    const signer = this.own('packet.signingLink', recipient);
    // The packet's audit log records a link taken for another signer.
    const { token } = await this.mutate((client) =>
      client.storage.createContractSigningLink({
        path: { packet: this.id, recipient: signer.id },
      }),
    );

    // The secret rides in the fragment, which browsers never send to a
    // server, so it stays out of access logs and traces.
    return `${this.client.webAppUrl}/app/sign#${token}`;
  }

  /**
   * Whether the packet's audit log is intact: every stored entry follows from the one before it.
   *
   * It shows the stored entries are consistent with each other, not that
   * nobody with database access rewrote them.
   *
   * @readonly
   */
  async auditCheck(): Promise<ContractsAuditCheck> {
    return unwrap(
      await this.client.storage.checkContractPacketAuditLog({
        path: { packet: this.id },
      }),
    );
  }

  /**
   * Each of the packet's PDFs as imported, with its name, in order; there is no combined or signed PDF to download.
   *
   * The server stores the PDFs it was given and builds no merged file:
   * signatures, entered values and the Certificate of Completion are not
   * drawn on these bytes. The app's Download PDF renders that file in the
   * browser; read who signed and when from {@link recipients} and
   * {@link events} instead.
   *
   * @readonly
   * @mcp-exclude Returns raw bytes only; MCP calls carry JSON only.
   */
  async download(): Promise<PacketDownload[]> {
    const downloads: PacketDownload[] = [];
    for (const document of await this.documents()) {
      downloads.push({
        name: document.name ?? document.id,
        bytes: await document.bytes(),
      });
    }

    return downloads;
  }

  /**
   * Open Contracts in Macro. The app has no link to a single packet, so this is the Contracts workspace that lists it.
   *
   * @readonly
   */
  webUrl(): string {
    return `${this.client.webAppUrl}/app/contracts`;
  }

  /** Identity, loaded detail and {@link webUrl}, so serialized handles carry their link. */
  override toJSON() {
    return { ...super.toJSON(), url: this.webUrl() };
  }
}
