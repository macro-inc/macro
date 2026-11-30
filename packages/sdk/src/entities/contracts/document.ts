import type {
  ContractConvertedFrom,
  ContractDocumentSource,
  ContractPacketDocument,
} from '../../../generated/storage/types.gen';
import { MacroError, unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';

/**
 * A PDF stored for a signing packet: imported with
 * `contracts.importDocument()`, then put in a packet by `contracts.create()`
 * or `packet.replaceDocument()`. Not a Macro document (`macro.documents`).
 */
export class ContractDocument {
  /** Its name as recipients see it, without an extension, when known. */
  readonly name?: string;

  /** How many pages it has, when known. */
  readonly pageCount?: number;

  /** SHA-256 of the PDF bytes placed and signed, in hex, when known. */
  readonly sha256?: string;

  /** Where the sender got it (`upload` or `drive`), when known. */
  readonly source?: ContractDocumentSource;

  /** The format it was converted from before import, if any. */
  readonly convertedFrom?: ContractConvertedFrom;

  private constructor(
    private readonly client: MacroClient,
    /** Correlation identity of the stored PDF. */
    readonly id: string,
    record?: ContractPacketDocument,
  ) {
    this.name = record?.name;
    this.pageCount = record?.pageCount;
    this.sha256 = record?.sha256;
    this.source = record?.source;
    this.convertedFrom = record?.convertedFrom ?? undefined;
  }

  /**
   * Reference a stored PDF by id. Its name and page count come from the
   * import that stored it or from `packet.documents()`.
   */
  static byId(client: MacroClient, id: string): ContractDocument {
    return new ContractDocument(client, id);
  }

  /** @internal A document the API returned. */
  static from(
    client: MacroClient,
    record: ContractPacketDocument,
  ): ContractDocument {
    return new ContractDocument(client, record.id, record);
  }

  /**
   * The stored PDF's bytes, as imported: signatures and entered values are
   * not drawn on them.
   *
   * @readonly
   * @mcp-exclude Returns raw bytes only; MCP calls carry JSON only.
   */
  async bytes(): Promise<Uint8Array<ArrayBuffer>> {
    // The spec types this response as a JSON array of byte values; the route
    // answers with the raw `application/pdf` body, which arrives as a Blob.
    const body: unknown = unwrap(
      await this.client.storage.getContractDocument({
        path: { document: this.id },
        parseAs: 'blob',
      }),
    );
    if (!(body instanceof Blob))
      throw new MacroError(
        `contract document ${this.id} did not arrive as PDF bytes`,
      );

    return new Uint8Array(await body.arrayBuffer());
  }

  /**
   * Remove an imported PDF that no packet ended up using. A document a packet
   * holds is kept, and an unused import is removed on its own after a day.
   *
   * @destructive
   * @idempotent
   */
  async discard(): Promise<void> {
    unwrap(
      await this.client.storage.discardContractDocument({
        path: { document: this.id },
      }),
    );
  }

  /** Serialize the document reference without credentials. */
  toJSON() {
    return {
      id: this.id,
      name: this.name,
      pageCount: this.pageCount,
      sha256: this.sha256,
      source: this.source,
      convertedFrom: this.convertedFrom,
    };
  }
}
