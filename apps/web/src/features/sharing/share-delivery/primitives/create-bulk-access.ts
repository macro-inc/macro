import { beginInteraction } from '@app/observability/flow';
import type { Span } from '@macro-inc/observability';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import type { BulkAccessContext } from '../context/share-delivery-context';
import {
  type AccessAction,
  type AccessChangeResult,
  type AccessItem,
  type AccessOutcome,
  type AccessRetryPlan,
  type AccessSummary,
  anyAccessChanged,
  type BulkAccessStatus,
  foldAccessRetry,
  type ItemAccessChange,
  planAccessChange,
  planAccessRetry,
  retrySweepsAdded,
  summarizeAccess,
  summarizeAccessChange,
} from '../core/bulk-access';

export type BulkAccess = {
  readonly summary: Accessor<AccessSummary>;
  readonly status: Accessor<BulkAccessStatus>;
  /** Whether anything changed, even in part, so closing finishes the bulk edit. */
  readonly changed: Accessor<boolean>;
  readonly run: (action: AccessAction) => Promise<AccessOutcome | undefined>;
  /** Runs the last action again on the items it failed on. */
  readonly retry: () => Promise<AccessOutcome | undefined>;
  /** People trying again would remove that the first attempt did not set out to. */
  readonly retrySweeps: Accessor<number>;
};

export function createBulkAccess(
  items: Accessor<readonly AccessItem[]>,
  context: BulkAccessContext
): BulkAccess {
  const [status, setStatus] = createSignal<BulkAccessStatus>({ t: 'idle' });
  const [changed, setChanged] = createSignal(false);
  const summary = createMemo(() => summarizeAccess(items()));
  const retrySweeps = createMemo(() => {
    const current = status();
    if (current.t !== 'done' || current.outcome.failed.length === 0) return 0;
    return retrySweepsAdded(items(), current.outcome);
  });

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
        if (result.isErr()) {
          span.setAttr('share.partly', result.error.partly === true);
          span.error(`Access change ${result.error.kind}`);
        }
        return { change, result };
      }
    );
  }

  async function attempt(
    action: AccessAction,
    previous: AccessOutcome | undefined
  ): Promise<AccessOutcome | undefined> {
    if (status().t === 'applying') return undefined;
    // A retry does only what the first attempt set out to do and is still
    // there; planning again would also take away access added since.
    const retryPlan: AccessRetryPlan | undefined =
      previous && planAccessRetry(items(), previous);
    const plan = retryPlan
      ? retryPlan.changes
      : planAccessChange(items(), action);
    if (plan.length === 0 && !previous) return undefined;

    const send = async (span: Span): Promise<AccessOutcome> => {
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
      // A failed item may have changed in part; one refused outright did not.
      if (anyAccessChanged(results)) setChanged(true);
      const outcome =
        previous && retryPlan
          ? foldAccessRetry(previous, retryPlan, results)
          : summarizeAccessChange(action, results);
      span.setAttr('share.changed', outcome.changed.length);
      span.setAttr('share.failed', outcome.failed.length);
      // A retry also reads again the items it couldn't, so the next one can
      // include them.
      const reread = previous
        ? previous.failed.map(({ change }) => change.item)
        : plan.map(({ item }) => item);
      await span.span('share.bulk_access.refresh', (refresh) =>
        context.refresh(reread, refresh)
      );
      setStatus({ t: 'done', outcome });
      return outcome;
    };

    // One trace from the click through every item's writes and the refresh.
    const interaction = beginInteraction('share.bulk_access');
    try {
      return await interaction.span.run(() => send(interaction.span));
    } catch (error) {
      interaction.span.error(error);
      throw error;
    } finally {
      interaction.end();
    }
  }

  return {
    summary,
    status,
    changed,
    retrySweeps,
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
