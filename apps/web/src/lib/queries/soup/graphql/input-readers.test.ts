import { readFileSync } from 'node:fs';
import { inputCanIncludeAgentSessions } from '@queries/agent-session/list-sync';
import { inputHasCrmAssociation } from '@queries/soup/crm-association';
import { describe, expect, it } from 'vitest';
import { soupQueryExcludesDone } from '../excludes-done';
import { inputCanIncludeCalls } from './call-list-revalidation';
import { soupInitialOf, soupInputSortsBy } from './input-readers';
import {
  inputFiltersByAttachment,
  inputFiltersByImportance,
  inputListsMailFolder,
} from './mail-list-revalidation';

const readJson = (name: string) =>
  JSON.parse(readFileSync(new URL(name, import.meta.url), 'utf8'));

const corpus: { entries: { json?: string }[] } = readJson(
  './input-corpus.fixtures.json'
);
const recorded: { checked: number; readers: Record<string, number[]> } =
  readJson('./input-readers.goldens.json');

/** The readers writes use to pick which mounted lists to read again. */
const READERS: Record<string, (input: unknown) => boolean> = {
  agentSessions: inputCanIncludeAgentSessions,
  attachment: inputFiltersByAttachment,
  calls: inputCanIncludeCalls,
  crmAssociation: inputHasCrmAssociation,
  excludesDone: (input) => soupQueryExcludesDone([soupInitialOf(input)]),
  importance: inputFiltersByImportance,
  mailFolder: inputListsMailFolder,
  notifiedFeed: (input) => soupInputSortsBy(input, 'notified_at'),
  touchedFeed: (input) => soupInputSortsBy(input, 'touched_by_me'),
};

/**
 * The CRM readers, checked against the same recordings in
 * `features/crm/queries/list-refresh-recorded.test.ts`.
 */
const CRM_READERS = [
  'companyEmail',
  'contributionEmail',
  'crm',
  'crmContacts',
  'crmEmail',
];

describe('list readers over registered GraphQL input', () => {
  // Lists register their first page only; continuation entries are pages.
  const entries = corpus.entries.flatMap((entry, index) =>
    entry.json && !entry.json.startsWith('{"continuation"')
      ? [{ index, input: JSON.parse(entry.json) as unknown }]
      : []
  );

  it('reads the recorded corpus', () => {
    expect(entries).toHaveLength(recorded.checked);
    expect([...Object.keys(READERS), ...CRM_READERS].sort()).toEqual(
      Object.keys(recorded.readers).sort()
    );
  });

  it.each(Object.keys(READERS))('%s matches its recorded lists', (name) => {
    const read = READERS[name];
    const matched = entries
      .filter(({ input }) => read(input))
      .map(({ index }) => index);
    expect(matched).toEqual(recorded.readers[name]);
  });
});
