import { fireAndForget } from '@core/util/fireAndForget';
import { ResultAsync } from 'neverthrow';
import { type Accessor, createSignal, onCleanup } from 'solid-js';

/**
 * How often an open pipeline reads its rows again, and a record's Pipelines
 * card its entries.
 */
export const PIPELINE_POLL_MS = 5000;

/** Runs `tick` until the returned stop is called. */
export type PollSchedule = (tick: () => void) => () => void;

/** A read a poll repeats: an open pipeline's rows, or a record's entries. */
type PolledRead = {
  loading: Accessor<boolean>;
  refreshing: Accessor<boolean>;
  refresh(reason: 'refresh'): unknown;
};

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
 * Reads an open pipeline's rows, or a record's entries, again on an interval,
 * skipping a turn while a read or a write is still out. A new read cancels the
 * one in flight without stopping its request, and each read the service is
 * still answering holds the pipeline against writes: on a slow service, polls
 * that stack up keep an edit waiting until the service refuses it.
 */
export function createPipelinePoll(
  read: PolledRead,
  writing: Accessor<boolean>,
  schedule: PollSchedule = everyPollInterval
) {
  onCleanup(
    schedule(() => {
      if (read.loading() || read.refreshing() || writing()) return;
      fireAndForget(read.refresh('refresh'), 'crm');
    })
  );
}
