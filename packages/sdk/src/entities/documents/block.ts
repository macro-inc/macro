import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import type { Bot } from '../bots/bot';
import type { User } from '../users/user';
import type { Document } from './document';

/** Reactions grouped by emoji on a markdown block. */
export interface BlockReactionGroup {
  /** The emoji that was added. */
  emoji: string;
  /** People or bots who added this reaction. */
  users: (User | Bot)[];
  /** Number of reactions with this emoji. */
  count: number;
}

/** A markdown block with its current reaction groups. */
export interface BlockReactions {
  /** Block the reactions belong to. */
  block: DocumentBlock;
  /** The reactions grouped by emoji. */
  reactions: BlockReactionGroup[];
}

/** A markdown block addressed by its durable editor node ID and document. */
export class DocumentBlock {
  private constructor(
    private readonly client: MacroClient,
    /** The document containing the block. */
    readonly document: Document,
    /** The durable editor node ID. */
    readonly id: string,
  ) {}

  /** Construct a handle for a block in the given document. */
  static byId(
    client: MacroClient,
    document: Document,
    id: string,
  ): DocumentBlock {
    return new DocumentBlock(client, document, id);
  }

  /** Serialize the identity of this block within its document. */
  toJSON() {
    return { id: this.id, documentId: this.document.id };
  }

  private get path() {
    return { parent_id: this.document.id, block_id: this.id };
  }

  /**
   * Add an emoji reaction to this block.
   *
   * @write
   * @idempotent
   */
  async react(emoji: string): Promise<void> {
    unwrap(
      await this.client.storage.reactToDocumentBlock({
        path: this.path,
        body: { emoji, add: true },
      }),
    );
  }

  /**
   * Remove your reaction with the given emoji.
   *
   * @write
   * @idempotent
   */
  async unreact(emoji: string): Promise<void> {
    unwrap(
      await this.client.storage.reactToDocumentBlock({
        path: this.path,
        body: { emoji, add: false },
      }),
    );
  }

  /**
   * Clear every reaction on this block. Requires edit access to the document.
   *
   * @destructive
   * @idempotent
   */
  async clearReactions(): Promise<void> {
    unwrap(
      await this.client.storage.clearDocumentBlockReactions({
        path: this.path,
      }),
    );
  }
}
