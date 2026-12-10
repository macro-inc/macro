import { fireAndForget } from '@core/util/fireAndForget';
import { ResultAsync } from 'neverthrow';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type { DatabaseRowsSource } from '../../database/context/table-source';

/** How often an open pipeline reads its rows again. */
export const PIPELINE_POLL_MS = 5000;

/** Runs `tick` until the returned stop is called. */
type PollSchedule = (tick: () => void) => () => void;

const everyPollInterval: PollSchedule = (tick) => {
  const timer = setInterval(tick, PIPELINE_POLL_MS);
  return () => clearInterval(timer);
};

/** Counts a pipeline's writes in flight, so its poll can wait for them. */
export function createPipelineWrites() {
  const [inFlight, setInFlight] = createSignal(0);
  return {
    writing: () => inFlight() > 0,
    track<T, E>(write: ResultAsync<T, E>): ResultAsync<T, E> {
      setInFlight((count) => count + 1);
      const settle = async () => {
        try {
          return await write;
        } finally {
          setInFlight((count) => count - 1);
        }
      };
      return new ResultAsync(settle());
    },
  };
}

/**
 * Reads an open pipeline's rows again on an interval, skipping a turn while a
 * read or a write is still out. A new read cancels the one in flight without
 * stopping its request, and each read the service is still answering holds the
 * pipeline against writes: on a slow service, polls that stack up keep an edit
 * waiting until the service refuses it.
 */
export function createPipelinePoll(
  rows: Pick<DatabaseRowsSource, 'loading' | 'refreshing' | 'refresh'>,
  writing: Accessor<boolean>,
  schedule: PollSchedule = everyPollInterval
) {
  onCleanup(
    schedule(() => {
      if (rows.loading() || rows.refreshing() || writing()) return;
      fireAndForget(rows.refresh('refresh'), 'crm');
    })
  );
}
