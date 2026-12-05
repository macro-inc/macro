import { type Span, Telemetry } from '@macro-inc/observability';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import type { BulkAccessContext } from '../context/share-delivery-context';
import {
  type AccessAction,
  type AccessChangeResult,
  type AccessItem,
  type AccessOutcome,
  type AccessSummary,
  failedItems,
  foldAccessRetry,
  type ItemAccessChange,
  planAccessChange,
  summarizeAccess,
  summarizeAccessChange,
} from '../core/bulk-access';

export type BulkAccessStatus =
  | { readonly t: 'idle' }
  | {
      readonly t: 'applying';
      readonly action: AccessAction;
      readonly previous: AccessOutcome | undefined;
    }
  | { readonly t: 'done'; readonly outcome: AccessOutcome };

export type BulkAccess = {
  readonly summary: Accessor<AccessSummary>;
  readonly status: Accessor<BulkAccessStatus>;
  /** Whether any change landed, so closing finishes the bulk edit. */
  readonly changed: Accessor<boolean>;
  readonly run: (action: AccessAction) => Promise<AccessOutcome | undefined>;
  /** Runs the last action again on the items it failed on. */
  readonly retry: () => Promise<AccessOutcome | undefined>;
};

export function createBulkAccess(
  items: Accessor<readonly AccessItem[]>,
  context: BulkAccessContext
): BulkAccess {
  const [status, setStatus] = createSignal<BulkAccessStatus>({ t: 'idle' });
  const [changed, setChanged] = createSignal(false);
  const summary = createMemo(() => summarizeAccess(items()));

  function applyChange(change: ItemAccessChange, parent: Span) {
    return parent.span(
      'share.bulk_access.item',
      async (span): Promise<AccessChangeResult> => {
        span.setAttr('entity.id', change.item.id);
        span.setAttr('entity.type', change.item.kind);
        span.setAttr('share.channels', change.channels.length);
        span.setAttr('share.people', change.people.length);
        span.setAttr('share.link_off', change.linkOff);
        span.setAttr('share.team_off', change.teamOff);
        const result = await context.apply(change, span);
        if (result.isErr()) span.error(`Access change ${result.error.kind}`);
        return { change, result };
      }
    );
  }

  async function attempt(
    action: AccessAction,
    previous: AccessOutcome | undefined
  ): Promise<AccessOutcome | undefined> {
    if (status().t === 'applying') return undefined;
    const plan = planAccessChange(
      items(),
      action,
      previous && failedItems(previous)
    );
    if (plan.length === 0 && !previous) return undefined;

    return Telemetry.span('share.bulk_access', async (span) => {
      span.setAttr('share.action', action.t);
      span.setAttr(
        'entity.ids',
        plan.map(({ item }) => item.id)
      );
      span.setAttr('share.items', plan.length);
      span.setAttr('share.retry', previous !== undefined);
      setStatus({ t: 'applying', action, previous });
      const results = await Promise.all(
        plan.map((change) => applyChange(change, span))
      );
      const outcome = previous
        ? foldAccessRetry(previous, results, items())
        : summarizeAccessChange(action, results);
      span.setAttr('share.changed', outcome.changed.length);
      span.setAttr('share.failed', outcome.failed.length);
      if (outcome.changed.length > 0) setChanged(true);
      await span.span('share.bulk_access.refresh', (refresh) =>
        context.refresh(
          plan.map(({ item }) => item),
          refresh
        )
      );
      setStatus({ t: 'done', outcome });
      return outcome;
    });
  }

  return {
    summary,
    status,
    changed,
    run: (action) => attempt(action, undefined),
    retry: () =>
      match(status())
        .with({ t: 'done' }, ({ outcome }) =>
          outcome.failed.length > 0
            ? attempt(outcome.action, outcome)
            : Promise.resolve(undefined)
        )
        .with({ t: 'idle' }, { t: 'applying' }, () =>
          Promise.resolve(undefined)
        )
        .exhaustive(),
  };
}
