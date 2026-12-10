import { lastSendOrder } from '@app/lib/urql-solid/send-order';
import type { Result, ResultAsync } from 'neverthrow';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import type { DatabaseCellValue } from '../../database/core/database-view';
import {
  createPipelinePoll,
  createPipelineWrites,
  type PollSchedule,
} from './pipeline-poll';

/** The card's entries read, as the record page's query gives them. */
type EntriesRead = {
  pending: Accessor<boolean>;
  fetching: Accessor<boolean>;
  /** The send whose network answer the rows show, if they came from one. */
  answeredSend: Accessor<number | undefined>;
  refetch(): Promise<unknown>;
};

/** A saved value, and the latest send once its write was answered. */
type Saved = { value: DatabaseCellValue; save: number; after?: number };

/**
 * A record's Pipelines card: its entries read again on the pipeline table's
 * poll, and each value the card saved shown while the rows on screen come from
 * a read sent before its save. A poll already out when a save commits read the
 * old value, and urql hands its answer to every reader of the query, so it can
 * arrive after the read the save sent.
 */
export function createPipelineEntryCells(
  entries: EntriesRead,
  schedule?: PollSchedule
) {
  const writes = createPipelineWrites();
  createPipelinePoll(
    {
      loading: entries.pending,
      refreshing: entries.fetching,
      refresh: entries.refetch,
    },
    writes.writing,
    schedule
  );
  const [saved, setSaved] = createSignal<Record<string, Saved>>({});
  const newestAnswer = createMemo(
    (newest: number) => Math.max(newest, entries.answeredSend() ?? 0),
    0
  );
  let saves = 0;
  const update = (
    key: string,
    save: number,
    next: (written: Saved) => Saved | undefined
  ) =>
    setSaved((current) => {
      const written = current[key];
      if (written?.save !== save) return current;
      const { [key]: _, ...rest } = current;
      const updated = next(written);
      return updated ? { ...rest, [key]: updated } : rest;
    });
  return {
    shown: (key: string, stored: DatabaseCellValue): DatabaseCellValue => {
      const written = saved()[key];
      if (!written) return stored;
      if (written.after === undefined) return written.value;
      // Rows from the on-device cache carry no send: they predate the save
      // until an answer to a later read has shown.
      const answered = entries.answeredSend() ?? newestAnswer();
      return answered <= written.after ? written.value : stored;
    },
    async save<T, E>(
      key: string,
      value: DatabaseCellValue,
      write: () => ResultAsync<T, E>
    ): Promise<Result<T, E>> {
      const save = ++saves;
      setSaved((current) => ({ ...current, [key]: { value, save } }));
      const result = await writes.track(write());
      if (result.isErr()) {
        update(key, save, () => undefined);
        return result;
      }
      const after = lastSendOrder();
      update(key, save, (written) => ({ ...written, after }));
      await entries.refetch();
      return result;
    },
  };
}
