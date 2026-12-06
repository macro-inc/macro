import type { MessageListItem } from '@service-storage/messages';
import type { Mark, MarkId, MarkStore, ThreadPayload } from './commentType';

/** Outlines a block while a discussion on it is selected (see styles.css). */
export const COMMENT_BLOCK_SELECTED_CLASS = 'md-comment-block-selected';

/**
 * A block discussion's key in the mark store. A block can carry several
 * discussions, so the key pairs the block with the discussion's root message
 * id. A draft is keyed by the id its root will be posted with, so the posted
 * discussion takes over the draft's place.
 */
export function blockMarkId(blockId: string, rootId: string): MarkId {
  return `${blockId}#${rootId}`;
}

type BlockAnchor = { blockId: string; blockType?: string };

/** The block a discussion is anchored to, when it is a whole-block discussion. */
export function blockAnchorOf(
  thread: Pick<MessageListItem, 'state'>
): BlockAnchor | undefined {
  const anchor = thread.state.anchor;
  if (anchor?.type !== 'markdown_block') return undefined;
  return {
    blockId: anchor.block_id,
    blockType: anchor.block_type ?? undefined,
  };
}

/** Block ids with a live discussion, each once, in first-seen order. */
export function anchoredBlockIds(
  threads: readonly Pick<MessageListItem, 'state'>[]
): string[] {
  const ids: string[] = [];
  for (const thread of threads) {
    if (thread.state.deleted_at) continue;
    const blockId = blockAnchorOf(thread)?.blockId;
    if (blockId && !ids.includes(blockId)) ids.push(blockId);
  }
  return ids;
}

/**
 * Open discussions on blocks that are gone from the document. A removed
 * block resolves them: there is nothing left to point at, and resolving keeps
 * them findable.
 */
export function threadsOnRemovedBlocks<
  T extends Pick<MessageListItem, 'id' | 'state'>,
>(threads: readonly T[], removedBlockIds: readonly string[]): T[] {
  if (removedBlockIds.length === 0) return [];
  return threads.filter((thread) => {
    if (thread.state.deleted_at || thread.state.resolved) return false;
    const blockId = blockAnchorOf(thread)?.blockId;
    return blockId !== undefined && removedBlockIds.includes(blockId);
  });
}

/** A block draft or discussion, as opposed to a text mark. */
export function isBlockMark(
  mark: Mark | undefined
): mark is Mark & { block: NonNullable<Mark['block']> } {
  return mark?.block !== undefined;
}

/** Posted, unresolved discussions on a block, in mark store order. */
export function openBlockThreads(
  marks: MarkStore,
  blockId: string
): ThreadPayload[] {
  const threads: ThreadPayload[] = [];
  for (const mark of Object.values(marks)) {
    if (!isBlockMark(mark) || mark.block.blockId !== blockId) continue;
    if (!mark.existsOnServer || !mark.thread || mark.thread.isResolved)
      continue;
    threads.push(mark.thread);
  }
  return threads;
}
