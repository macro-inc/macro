import { readFileSync } from 'node:fs';
import {
  inputCanIncludeCrm,
  inputCanIncludeCrmContacts,
  inputReadsCompanyEmail,
  inputReadsContributionEmail,
  inputReadsCrmEmail,
} from '@app/features/crm/queries/list-refresh';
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

const DOMAINS = ['example.com', 'Example.org'];

/** The readers writes use to pick which mounted lists to read again. */
const READERS: Record<string, (input: unknown) => boolean> = {
  agentSessions: inputCanIncludeAgentSessions,
  attachment: inputFiltersByAttachment,
  calls: inputCanIncludeCalls,
  companyEmail: (input) => inputReadsCompanyEmail(input, DOMAINS),
  contributionEmail: inputReadsContributionEmail,
  crm: inputCanIncludeCrm,
  crmAssociation: inputHasCrmAssociation,
  crmContacts: inputCanIncludeCrmContacts,
  crmEmail: inputReadsCrmEmail,
  excludesDone: (input) => soupQueryExcludesDone([soupInitialOf(input)]),
  importance: inputFiltersByImportance,
  mailFolder: inputListsMailFolder,
  notifiedFeed: (input) => soupInputSortsBy(input, 'notified_at'),
  touchedFeed: (input) => soupInputSortsBy(input, 'touched_by_me'),
};

/**
 * Where the input reader answers otherwise, on purpose: an empty `ecd` or
 * `eca` list sets no CRM scope, and the CRM mail lists send none while they
 * have no values (`list-refresh.ts`).
 */
const INTENDED: Record<string, number[]> = {
  contributionEmail: [36, 37],
  crmEmail: [36, 37],
};

describe('list readers over registered GraphQL input', () => {
  // Lists register their first page only; continuation entries are pages.
  const entries = corpus.entries.flatMap((entry, index) =>
    entry.json && !entry.json.startsWith('{"continuation"')
      ? [{ index, input: JSON.parse(entry.json) as unknown }]
      : []
  );

  it('reads the recorded corpus', () => {
    expect(entries).toHaveLength(recorded.checked);
    expect(Object.keys(READERS).sort()).toEqual(
      Object.keys(recorded.readers).sort()
    );
  });

  it.each(Object.keys(READERS))(
    '%s matches the lists its REST-body reader matched',
    (name) => {
      const read = READERS[name];
      const matched = entries
        .filter(({ input }) => read(input))
        .map(({ index }) => index);
      const intended = INTENDED[name] ?? [];
      expect(matched).toEqual(
        recorded.readers[name].filter((index) => !intended.includes(index))
      );
    }
  );
});
