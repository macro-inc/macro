import type { AnyVariables, CombinedError } from '@urql/core';
import { match } from 'ts-pattern';
import type { QueryObserver } from './query-observer';
import { sendOrderOf } from './send-order';

/** What the pages on a list show of the sends after a moment (`readSince`). */
type ReadSince =
  | { kind: 'read' }
  | { kind: 'unread' }
  | { kind: 'waiting' }
  | { kind: 'failed'; error: CombinedError };

type ReadPage<PageData, Variables extends AnyVariables> = {
  observer: QueryObserver<PageData, Variables>;
};

/** What `pages` show now of the sends after `order` (see `readSince`). */
function readSinceNow<PageData, Variables extends AnyVariables>(
  pages: readonly ReadPage<PageData, Variables>[],
  order: number
): ReadSince {
  let now: ReadSince = { kind: 'read' };
  for (const page of pages) {
    const result = page.observer.getCurrentResult();
    if (result.fetching || result.stale || result.hasNext) {
      // The answer to a send from before `order` can predate it.
      if ((page.observer.lastSendOrder() ?? 0) <= order) {
        return { kind: 'unread' };
      }
      now = { kind: 'waiting' };
      continue;
    }
    const shown = page.observer.shownAnswer();
    if (shown && shown.order > order) {
      if (shown.error) return { kind: 'failed', error: shown.error };
      continue;
    }
    // The rows came from the cache, or answer an earlier send (a cancelled
    // send leaves its answer). A later reply that failed over them failed
    // the read; any other reply has yet to read the list.
    const answered = result.operation && sendOrderOf(result.operation);
    if (result.error && answered !== undefined && answered > order) {
      return { kind: 'failed', error: result.error };
    }
    return { kind: 'unread' };
  }
  return now;
}

/**
 * What the list's cursor chain says of a read beyond its pages: `settled`
 * leaves the answer to the pages, `busy` means a refetch, a next page or a
 * repair may still replace or add a page, and `gap` means rows between two
 * pages are on neither and no read is filling the gap.
 */
export type PageChain = 'settled' | 'busy' | 'gap';

/**
 * The pending `readSince` calls of one paged list. The list judges each of
 * them again on every emission (`judgeAll`) until its pages say read, unread
 * or failed.
 */
export class InfinitePageReads<PageData, Variables extends AnyVariables> {
  private readonly waiters = new Set<() => void>();
  private readonly pages: readonly ReadPage<PageData, Variables>[];
  private readonly chain: () => PageChain;
  private readonly ended: () => boolean;

  constructor(
    pages: readonly ReadPage<PageData, Variables>[],
    chain: () => PageChain,
    ended: () => boolean
  ) {
    this.pages = pages;
    this.chain = chain;
    this.ended = ended;
  }

  readSince(order: number, signal?: AbortSignal): Promise<'read' | 'unread'> {
    return new Promise((resolve, reject) => {
      const judge = () => {
        const now = this.judge(order, signal);
        if (now.kind === 'waiting') return;
        this.waiters.delete(judge);
        signal?.removeEventListener('abort', judge);
        match(now)
          .with({ kind: 'read' }, { kind: 'unread' }, ({ kind }) =>
            resolve(kind)
          )
          .with({ kind: 'failed' }, ({ error }) => reject(error))
          .exhaustive();
      };
      this.waiters.add(judge);
      signal?.addEventListener('abort', judge, { once: true });
      judge();
    });
  }

  judgeAll(): void {
    for (const judge of this.waiters) judge();
  }

  private judge(order: number, signal: AbortSignal | undefined): ReadSince {
    if (signal?.aborted || this.ended()) return { kind: 'unread' };
    return (
      match(this.chain())
        .returnType<ReadSince>()
        .with('busy', () => ({ kind: 'waiting' }))
        // A row the write moved into the gap shows on no page.
        .with('gap', () => ({ kind: 'unread' }))
        .with('settled', () => readSinceNow(this.pages, order))
        .exhaustive()
    );
  }
}
