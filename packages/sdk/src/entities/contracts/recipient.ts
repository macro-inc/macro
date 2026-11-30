import type {
  ContractAdoptedSignature,
  ContractRecipient,
  ContractRecipientRole,
} from '../../../generated/storage/types.gen';
import type { Packet } from './packet';

/**
 * Someone a signing packet goes to: a signer, or a recipient of a copy. Read
 * them with `packet.recipients()`, which fills in every field below; they
 * exist only within their packet.
 */
export class PacketRecipient {
  /** Their name. */
  readonly name?: string;

  /** The address their signing links are sent to. */
  readonly email?: string;

  /** `signer` signs; `copy` only receives the completed packet. */
  readonly role?: ContractRecipientRole;

  /**
   * Whether this is the sender signing their own packet, such as a
   * countersigner. The server decides it: the recipient whose address is the
   * sender's own.
   */
  readonly isSender?: boolean;

  /**
   * Whether it is their turn to sign: they hold active signing access.
   * `packet.signingLink` works only for such a signer.
   */
  readonly awaitingSignature?: boolean;

  /** When they first opened the packet (RFC 3339), if they have. */
  readonly viewedAt?: string;

  /** When they signed (RFC 3339), if they have. */
  readonly signedAt?: string;

  /** When they declined (RFC 3339), if they did. */
  readonly declinedAt?: string;

  /** Why they declined, in their words. */
  readonly declineReason?: string;

  /** The signature they adopted: typed text and its face, or an image data URL. */
  readonly signature?: ContractAdoptedSignature;

  /** The initials they adopted: typed text and its face, or an image data URL. */
  readonly initials?: ContractAdoptedSignature;

  private constructor(
    /** The packet that lists them. */
    readonly packet: Packet,
    /** Correlation identity of the recipient within the packet. */
    readonly id: string,
    record?: ContractRecipient,
  ) {
    if (!record) return;

    this.name = record.name;
    this.email = record.email;
    this.role = record.role;
    this.isSender = record.isSender;
    this.awaitingSignature = Boolean(record.access);
    this.viewedAt = record.viewedAt ?? undefined;
    this.signedAt = record.signedAt ?? undefined;
    this.declinedAt = record.declinedAt ?? undefined;
    this.declineReason = record.declineReason ?? undefined;
    this.signature = record.signature ?? undefined;
    this.initials = record.initials ?? undefined;
  }

  /** Reference a packet's recipient by id; their details come from `packet.recipients()`. */
  static byId(packet: Packet, id: string): PacketRecipient {
    return new PacketRecipient(packet, id);
  }

  /** @internal A recipient the API returned. */
  static from(packet: Packet, record: ContractRecipient): PacketRecipient {
    return new PacketRecipient(packet, record.id, record);
  }

  /** Serialize the recipient reference; signature images are left out. */
  toJSON() {
    return {
      id: this.id,
      packet: this.packet.id,
      name: this.name,
      email: this.email,
      role: this.role,
      isSender: this.isSender,
      awaitingSignature: this.awaitingSignature,
      viewedAt: this.viewedAt,
      signedAt: this.signedAt,
      declinedAt: this.declinedAt,
      declineReason: this.declineReason,
    };
  }
}
