import { unwrap } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { Bot } from '../bots/bot';
import type { Document } from '../documents/document';
import { User } from '../users/user';

/** One emoji's reactions on a markdown block. */
export interface BlockReactionGroup {
  emoji: string;
  /** People or bots who reacted. */
  users: (User | Bot)[];
  count: number;
}

/** A markdown block's reactions, by its durable editor node id. */
export interface BlockReactions {
  blockId: string;
  reactions: BlockReactionGroup[];
}

/**
 * Emoji reactions on whole blocks (such as images) of markdown documents.
 *
 * @routing Use when reacting to a block of a markdown document; not reactions on messages or comments.
 */
export class BlockReactionsNamespace {
  constructor(private readonly client: MacroClient) {}

  /**
   * The document's reactions, grouped by block and emoji.
   *
   * @readonly
   */
  async list(document: Document): Promise<BlockReactions[]> {
    const blocks = unwrap(
      await this.client.storage.listDocumentBlockReactions({
        path: { parent_id: document.id },
      }),
    );
    return blocks.map(({ block_id, reactions }) => ({
      blockId: block_id,
      reactions: reactions.map(({ emoji, count, users }) => ({
        emoji,
        count,
        users: users.map((id) =>
          id.startsWith('bot|')
            ? Bot.byId(this.client, id.slice('bot|'.length))
            : User.byId(this.client, id),
        ),
      })),
    }));
  }

  /**
   * Add (or, with `add: false`, remove) your reaction on a block. Needs comment access.
   *
   * @write
   * @idempotent
   */
  async react(
    document: Document,
    blockId: string,
    emoji: string,
    opts: { add?: boolean } = {},
  ): Promise<void> {
    unwrap(
      await this.client.storage.reactToDocumentBlock({
        path: { parent_id: document.id, block_id: blockId },
        body: { emoji, add: opts.add ?? true },
      }),
    );
  }

  /**
   * Remove every reaction on a block. Needs edit access.
   *
   * @destructive
   * @idempotent
   */
  async clear(document: Document, blockId: string): Promise<void> {
    unwrap(
      await this.client.storage.clearDocumentBlockReactions({
        path: { parent_id: document.id, block_id: blockId },
      }),
    );
  }
}
