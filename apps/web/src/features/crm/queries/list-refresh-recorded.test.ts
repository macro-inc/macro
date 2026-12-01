import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import {
  inputCanIncludeCrm,
  inputCanIncludeCrmContacts,
  inputReadsCompanyEmail,
  inputReadsContributionEmail,
  inputReadsCrmEmail,
} from './list-refresh';

const readJson = (name: string) =>
  JSON.parse(
    readFileSync(
      resolve(process.cwd(), 'src/lib/queries/soup/graphql', name),
      'utf8'
    )
  );

const corpus: { entries: { json?: string }[] } = readJson(
  'input-corpus.fixtures.json'
);
const recorded: { readers: Record<string, number[]> } = readJson(
  'input-readers.goldens.json'
);

const DOMAINS = ['example.com', 'Example.org'];

/** The CRM readers writes use to pick which mounted lists to read again. */
const READERS: Record<string, (input: unknown) => boolean> = {
  companyEmail: (input) => inputReadsCompanyEmail(input, DOMAINS),
  contributionEmail: inputReadsContributionEmail,
  crm: inputCanIncludeCrm,
  crmContacts: inputCanIncludeCrmContacts,
  crmEmail: inputReadsCrmEmail,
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

/**
 * Lists the input reader matches where the recording did not: a company filter
 * the server cannot read (a nil ID beside a `not`) lists companies
 * (`item_filter_index` `crm.rs` `companies_requested`), so these lists can show
 * one and read again.
 */
const ADDED: Record<string, number[]> = {
  crm: [234, 244, 280, 287],
};

describe('CRM list readers over registered GraphQL input', () => {
  // Lists register their first page only; continuation entries are pages.
  const entries = corpus.entries.flatMap((entry, index) =>
    entry.json && !entry.json.startsWith('{"continuation"')
      ? [{ index, input: JSON.parse(entry.json) as unknown }]
      : []
  );

  it.each(Object.keys(READERS))('%s matches its recorded lists', (name) => {
    const read = READERS[name];
    const matched = entries
      .filter(({ input }) => read(input))
      .map(({ index }) => index);
    const intended = INTENDED[name] ?? [];
    expect(matched).toEqual(
      [
        ...recorded.readers[name].filter((index) => !intended.includes(index)),
        ...(ADDED[name] ?? []),
      ].sort((a, b) => a - b)
    );
  });
});
