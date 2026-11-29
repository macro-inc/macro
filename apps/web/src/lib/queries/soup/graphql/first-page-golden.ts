import { createHash } from 'node:crypto';
import type {
  GroupedSoupInitialInput,
  SoupInitialInput,
} from '@service-storage/graphql/generated/graphql';
import type { SoupItemsInput } from '../items';
import {
  type SoupProjection,
  soupFirstPageInput,
  soupListInputKey,
  soupVariables,
} from './create-soup-live-query';
import RECORDED from './first-page.goldens.json';
import { groupedSoupInputKey } from './grouped-items';

/** A recorded JSON text: itself, or its length and SHA-256 past 2 KiB. */
export type RecordedJson = string | { bytes: number; sha256: string };

const INLINE_LIMIT = 2048;

function recordJson(json: string): RecordedJson {
  if (json.length <= INLINE_LIMIT) return json;
  return {
    bytes: Buffer.byteLength(json),
    sha256: createHash('sha256').update(json).digest('hex'),
  };
}

/**
 * What a Soup list sends for its first page and keys its pages on: the
 * request's input JSON and the list's input key. Two inputs with the same
 * record read the same persisted pages, so switching how a list builds its
 * input neither refetches it nor churns its key.
 */
export type FirstPageRecord = {
  /** The first-page request variables. */
  request: RecordedJson;
  inputKey: RecordedJson;
};

export function firstPageRecord(
  input: SoupItemsInput,
  projection?: SoupProjection
): FirstPageRecord {
  if ('groupBy' in input) {
    const grouped = input as GroupedSoupInitialInput;
    return {
      request: recordJson(JSON.stringify({ input: { initial: grouped } })),
      inputKey: recordJson(groupedSoupInputKey(grouped)),
    };
  }
  const firstPage = soupFirstPageInput(input as SoupInitialInput);
  const inputKey = soupListInputKey(projection, firstPage);
  return {
    request: recordJson(
      JSON.stringify(soupVariables(projection, firstPage, inputKey))
    ),
    inputKey: recordJson(inputKey),
  };
}

/**
 * The first pages Soup lists sent before they built GraphQL input directly,
 * recorded from the REST-shaped translation, by case.
 */
export const RECORDED_FIRST_PAGES: Readonly<Record<string, FirstPageRecord>> =
  RECORDED as Record<string, FirstPageRecord>;

/** The recorded first page of `name`; a missing case fails the test. */
export function recordedFirstPage(name: string): FirstPageRecord {
  const record = RECORDED_FIRST_PAGES[name];
  if (!record) throw new Error(`no recorded first page for ${name}`);
  return record;
}

/** The `n` IDs recorded cases list under `prefix`, a two-digit hex group. */
export function recordedIds(prefix: string, n: number): string[] {
  return Array.from(
    { length: n },
    (_, i) => `00000000-0000-4000-80${prefix}-${String(i).padStart(12, '0')}`
  );
}
