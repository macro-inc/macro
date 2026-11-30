import type { ResultAsync } from 'neverthrow';
import {
  type Accessor,
  type Component,
  createContext,
  useContext,
} from 'solid-js';
import type { CertificateSheet } from '../core/certificate-sheet';
import type { ContractDatabase } from '../core/database';
import type { DraftInput, PacketError, SigningInput } from '../core/lifecycle';
import type {
  Packet,
  PacketDocument,
  PacketField,
  PacketOwner,
  Recipient,
} from '../core/packet';

/** A PDF open for display. Pages are zero-based. */
export type PdfDocument = {
  pageCount: number;
  /** Width divided by height of a page, for laying it out before it paints. */
  pageAspectRatio(page: number): Promise<number>;
  /**
   * Paint a page into a canvas at this CSS width. Paints of one document run
   * one at a time, and one that is no longer `wanted` when its turn comes is
   * skipped without touching the canvas.
   */
  renderPage(
    page: number,
    canvas: HTMLCanvasElement,
    cssWidth: number,
    wanted: () => boolean
  ): Promise<void>;
  /** The words on a page in reading order, for people who cannot see it. */
  pageText(page: number): Promise<string>;
  /** A page's size in PDF points. */
  pageSize(page: number): Promise<{ width: number; height: number }>;
  /** Paint a page into a canvas this many pixels wide, for export. */
  paintPage(
    page: number,
    canvas: HTMLCanvasElement,
    pixelWidth: number
  ): Promise<void>;
};

/** What goes into the downloadable PDF of a packet. */
export type ExecutedPdfRequest = {
  packet: Packet;
  /** The certificate, already worded for the reader. */
  sheet: CertificateSheet;
  /** How a signing date prints in a Date Signed field. */
  formatDate: (iso: string) => string;
};

export type DocumentError =
  | { kind: 'not_pdf' }
  | { kind: 'unreadable' }
  | { kind: 'missing' }
  /** The PDF is larger than a packet may hold. */
  | { kind: 'too_large' }
  | { kind: 'storage_failed' };

export type ContractsError =
  | PacketError
  | { kind: 'not_found' }
  /** Too many requests in a short time; trying again later can work. */
  | { kind: 'rate_limited' }
  /** The input breaks a limit, such as a name that is too long. */
  | { kind: 'invalid' }
  | { kind: 'storage_failed' };

export type Viewer = PacketOwner & { email: string };

/** Where the sender got a document, and what it was converted from. */
export type DocumentOrigin = Pick<PacketDocument, 'source' | 'convertedFrom'>;

/** What the Contracts workspace needs from its host. */
export type ContractsContext = {
  viewer: Accessor<Viewer>;
  /** The current time, advancing so statuses such as Expired stay true. */
  now: Accessor<string>;
  /** The packets are being loaded for the first time. */
  loading: Accessor<boolean>;
  /** The packets could not be loaded, so nothing is shown. */
  loadFailed: Accessor<boolean>;
  databases: Accessor<readonly ContractDatabase[]>;
  /**
   * Every packet. A drawn or uploaded signature can be missing its image
   * until `loadPacket` has loaded that packet whole.
   */
  packets: Accessor<readonly Packet[]>;
  /**
   * One packet whole, with every signature image. Call it when a packet is
   * opened and before drawing its signatures; `packets` carries the loaded
   * packet from then on.
   */
  loadPacket(packetId: string): ResultAsync<Packet, ContractsError>;

  createDatabase(name: string): ResultAsync<ContractDatabase, ContractsError>;
  /**
   * Store a PDF and describe it. Other formats are refused. `origin` says
   * where the sender got it; an upload unless told otherwise.
   */
  importDocument(
    file: File,
    origin?: DocumentOrigin
  ): ResultAsync<PacketDocument, DocumentError>;
  openDocument(documentId: string): ResultAsync<PdfDocument, DocumentError>;
  /** Forget an imported document that no packet ended up using. */
  discardDocument(documentId: string): ResultAsync<void, never>;

  createDraft(input: DraftInput): ResultAsync<Packet, ContractsError>;
  saveFields(
    packetId: string,
    fields: PacketField[]
  ): ResultAsync<Packet, ContractsError>;
  send(packetId: string): ResultAsync<Packet, ContractsError>;
  remind(packetId: string): ResultAsync<Packet, ContractsError>;
  voidPacket(
    packetId: string,
    reason: string
  ): ResultAsync<Packet, ContractsError>;
  markSignedOffline(packetId: string): ResultAsync<Packet, ContractsError>;
  replaceDocument(
    packetId: string,
    documentId: string,
    replacement: PacketDocument
  ): ResultAsync<Packet, ContractsError>;
  /**
   * Fold one packet into another and remove the one folded in. The target
   * keeps both packets' documents, recipients, fields, and databases.
   */
  mergePackets(
    targetId: string,
    sourceId: string
  ): ResultAsync<Packet, ContractsError>;
  /** Remove a packet that was never sent, and its documents. */
  deleteDraft(packetId: string): ResultAsync<void, ContractsError>;
  /**
   * The packet as one PDF: its documents as signed so far, followed by the
   * Certificate of Completion.
   */
  executedPdf(request: ExecutedPdfRequest): ResultAsync<Blob, DocumentError>;
  /**
   * Whether every entry of the packet's audit log follows from the last.
   * Rejects when the log could not be checked, which says nothing about it.
   */
  verifyLog(packet: Packet): Promise<boolean>;

  /**
   * A link the recipient can open to sign, for the sender to pass on or to
   * sign with themselves. It is made on request and only for a signer whose
   * turn it is.
   */
  signingLink(
    packetId: string,
    recipientId: string
  ): ResultAsync<string, ContractsError>;

  /** Hand a file to the viewer to keep; resolves `false` if it was not saved. */
  saveFile(file: Blob, name: string): Promise<boolean>;
  /** Put text on the clipboard; resolves `false` when the browser refuses. */
  copyText(text: string): Promise<boolean>;
  /** Open a link for the viewer, such as their own signing link. */
  openUrl(url: string): void;
};

/**
 * A host's control for choosing documents the sender already keeps
 * somewhere, such as Drive. It renders its own button and picker, hands
 * each chosen document over as a file and waits until the packet has taken
 * it, and names one it could not hand over with the reason.
 */
export type DocumentSource = Component<{
  disabled: boolean;
  /** `convertedFrom` names the format the PDF was produced from, if any. */
  onFile: (
    file: File,
    convertedFrom?: PacketDocument['convertedFrom']
  ) => Promise<void>;
  onRejected: (name: string, reason: 'not_pdf' | 'unavailable') => void;
}>;

/** The packets and documents themselves, without the host's capabilities. */
export type ContractsData = Omit<
  ContractsContext,
  'copyText' | 'openUrl' | 'saveFile'
>;

const Context = createContext<ContractsContext>();
export const ContractsProvider = Context.Provider;

export function useContractsContext(): ContractsContext {
  const context = useContext(Context);
  if (!context) throw new Error('ContractsProvider is required');
  return context;
}

/** The signing link's state as its holder sees it. */
export type SigningSession =
  | { t: 'loading' }
  /** The link is unknown, used, voided, expired, or not yet this signer's turn. */
  | { t: 'unavailable' }
  | { t: 'ready'; packet: Packet; recipient: Recipient }
  /**
   * The link belongs to a party of a completed packet. They may read it, see
   * its Certificate of Completion, and download it, but no longer sign.
   */
  | { t: 'completed'; packet: Packet; recipient: Recipient };

/** What the public signing page needs. It never requires a Macro account. */
export type SigningContext = {
  session: Accessor<SigningSession>;
  openDocument(documentId: string): ResultAsync<PdfDocument, DocumentError>;
  recordView(userAgent: string): ResultAsync<void, ContractsError>;
  acceptDisclosure(): ResultAsync<void, ContractsError>;
  sign(input: SigningInput): ResultAsync<Packet, ContractsError>;
  decline(reason: string): ResultAsync<void, ContractsError>;
  /** A completed packet as one PDF, ending in its certificate. */
  executedPdf(request: ExecutedPdfRequest): ResultAsync<Blob, DocumentError>;

  /** Hand a file to the reader to keep; resolves `false` if it was not saved. */
  saveFile(file: Blob, name: string): Promise<boolean>;
};

/** What a signing link opens, without the host's capabilities. */
export type SigningData = Omit<SigningContext, 'saveFile'>;

const SigningContextValue = createContext<SigningContext>();
export const SigningProvider = SigningContextValue.Provider;

export function useSigningContext(): SigningContext {
  const context = useContext(SigningContextValue);
  if (!context) throw new Error('SigningProvider is required');
  return context;
}
