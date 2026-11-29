import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import type { SoupAstBody } from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import { buildCrmActivitySoupInput } from './activity-options';
import { companyEmailsSoupInput } from './company-emails';
import { contactEmailsSoupInput } from './contact-emails';
import {
  inputCanIncludeCrm,
  inputCanIncludeCrmContacts,
  inputReadsCompanyEmail,
  inputReadsContributionEmail,
  inputReadsCrmEmail,
  isCompanyEmailBody,
  isContributionEmailRead,
  listCanIncludeCrm,
  listCanIncludeCrmContacts,
  listReadsCrmEmail,
} from './list-refresh';
import {
  recordCallsSoupInput,
  recordFilesSoupInput,
  recordReferencesSoupInput,
} from './record-items';

const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);

const NIL = '00000000-0000-0000-0000-000000000000';
const ID = '00000000-0000-4000-8000-0000000000c1';
const DOMAINS = ['example.com', 'example.org', 'sub.example.com'];

const idLeaf = fc.constantFrom({ l: { id: NIL } }, { l: { id: ID } });
const companies = fc.oneof(
  idLeaf,
  fc.tuple(idLeaf, idLeaf).map(([left, right]) => ({ '&': [left, right] })),
  idLeaf.map((leaf) => ({ '!': leaf }))
);
const contacts = fc.oneof(
  fc.constant({ l: 'include' }),
  idLeaf,
  fc.tuple(fc.constant({ l: 'include' }), idLeaf).map(([left, right]) => ({
    '&': [left, right],
  }))
);
const emailTree = fc.oneof(
  fc.constant({ l: { Importance: true } }),
  fc.constantFrom(...DOMAINS).map((domain) => ({
    l: { Sender: { Domain: domain } },
  })),
  fc.constant({ l: { ThreadId: NIL } })
);

/** A Soup body with any mix of the targets the CRM readers look at. */
const bodies: fc.Arbitrary<SoupAstBody> = fc
  .record(
    {
      ccf: companies,
      crmf: contacts,
      ef: emailTree,
      scope: fc.oneof(
        fc.subarray(DOMAINS, { minLength: 1 }).map((ecd) => ({ ecd }) as const),
        fc
          .subarray(['a@example.com', 'b@example.org'], { minLength: 1 })
          .map((eca) => ({ eca }) as const)
      ),
      crma: fc.constantFrom('activity' as const, { company: ID }),
    },
    { requiredKeys: [] }
  )
  .map(({ scope, ...body }) => ({ ...body, ...scope }) as SoupAstBody);

const STATE = { view: 'team', signalView: 'all', primaryLinkId: undefined };

const COMPANY = { type: 'company' as const, id: ID, domains: DOMAINS };
const CONTACT = { type: 'contact' as const, id: ID, emails: ['a@example.com'] };

/**
 * What each CRM builder's input reads: whether it can include CRM records
 * and contacts, reads CRM mail, reads mail by a CRM scope, and which of
 * `DOMAINS` it reads company mail on.
 */
const BUILT: [
  string,
  SoupInitialInput,
  boolean,
  boolean,
  boolean,
  boolean,
  string[],
][] = [
  [
    'company emails',
    companyEmailsSoupInput(DOMAINS, STATE as never),
    false,
    false,
    true,
    true,
    DOMAINS,
  ],
  [
    'company emails, Me and Signal',
    companyEmailsSoupInput(DOMAINS, {
      view: 'me',
      signalView: 'signal',
      primaryLinkId: ID,
    }),
    false,
    false,
    true,
    true,
    DOMAINS,
  ],
  [
    'contact emails',
    contactEmailsSoupInput(['a@example.com'], STATE as never),
    false,
    false,
    true,
    true,
    [],
  ],
  ...(['tasks', 'notes', 'calls', 'email'] as const).map(
    (tab): (typeof BUILT)[number] => [
      `${tab} activity`,
      buildCrmActivitySoupInput(tab),
      false,
      false,
      true,
      false,
      [],
    ]
  ),
  ...[COMPANY, CONTACT].flatMap((scope): (typeof BUILT)[number][] => [
    [
      `${scope.type} files`,
      recordFilesSoupInput(scope),
      false,
      false,
      false,
      false,
      [],
    ],
    [
      `${scope.type} calls`,
      recordCallsSoupInput(scope),
      false,
      false,
      true,
      false,
      [],
    ],
    [
      `${scope.type} references`,
      recordReferencesSoupInput(scope),
      true,
      true,
      true,
      false,
      [],
    ],
  ]),
];

const input = (body: SoupAstBody) =>
  makeGraphqlSoupInput({ params: { limit: 100 }, body });

function expectReadersAgree(body: SoupAstBody) {
  const graphql = input(body);
  expect(inputCanIncludeCrm(graphql)).toBe(listCanIncludeCrm(body));
  expect(inputCanIncludeCrmContacts(graphql)).toBe(
    listCanIncludeCrmContacts(body)
  );
  expect(inputReadsCrmEmail(graphql)).toBe(listReadsCrmEmail(body));
  expect(inputReadsContributionEmail(graphql)).toBe(
    isContributionEmailRead(body)
  );
  for (const domains of [[], ...DOMAINS.map((domain) => [domain])]) {
    expect(inputReadsCompanyEmail(graphql, domains)).toBe(
      isCompanyEmailBody(body, domains)
    );
  }
}

describe('CRM list readers over GraphQL input', () => {
  it.each(BUILT)(
    'read %s',
    (_name, input, crm, contacts, crmEmail, contribution, companyDomains) => {
      const firstPage = { initial: input };
      expect(inputCanIncludeCrm(firstPage)).toBe(crm);
      expect(inputCanIncludeCrmContacts(firstPage)).toBe(contacts);
      expect(inputReadsCrmEmail(firstPage)).toBe(crmEmail);
      expect(inputReadsContributionEmail(firstPage)).toBe(contribution);
      for (const domain of DOMAINS)
        expect(inputReadsCompanyEmail(firstPage, [domain])).toBe(
          companyDomains.includes(domain)
        );
      expect(inputReadsCompanyEmail(firstPage, [])).toBe(false);
    }
  );

  it('agree with the REST readers for any lowercase body', () => {
    fc.assert(fc.property(bodies, expectReadersAgree), {
      numRuns: RUNS,
      seed: SEED,
    });
  });

  it('match a company scope in any case, where REST matches only its own', () => {
    const body: SoupAstBody = { ecd: ['Example.COM'] };
    const built = {
      initial: companyEmailsSoupInput(['Example.COM'], STATE as never),
    };
    expect(isCompanyEmailBody(body, ['example.com'])).toBe(false);
    expect(inputReadsCompanyEmail(input(body), ['example.com'])).toBe(true);
    expect(inputReadsCompanyEmail(built, ['example.com'])).toBe(true);
    expect(isCompanyEmailBody(body, ['Example.COM'])).toBe(true);
    expect(inputReadsCompanyEmail(input(body), ['Example.COM'])).toBe(true);
    expect(inputReadsCompanyEmail(built, ['Example.COM'])).toBe(true);
  });

  it.each([
    ['ecd', { ecd: [] }],
    ['eca', { eca: [] }],
  ] satisfies [string, SoupAstBody][])(
    'read an empty %s scope as no scope, where REST reads a scoped read',
    (_name, scope) => {
      const body: SoupAstBody = { ...scope };
      expect(isContributionEmailRead(body)).toBe(true);
      expect(listReadsCrmEmail(body)).toBe(true);
      expect(inputReadsContributionEmail(input(body))).toBe(false);
      expect(inputReadsCrmEmail(input(body))).toBe(false);
    }
  );

  it("read the builders' empty-scope inputs as no scope", () => {
    const state = STATE as never;
    for (const graphql of [
      { initial: companyEmailsSoupInput([], state) },
      { initial: contactEmailsSoupInput([], state) },
    ]) {
      expect(inputReadsContributionEmail(graphql)).toBe(false);
      expect(inputReadsCrmEmail(graphql)).toBe(false);
      expect(inputReadsCompanyEmail(graphql, DOMAINS)).toBe(false);
    }
  });

  it('read nothing from an input without filters', () => {
    expect(inputCanIncludeCrm({ continuation: { cursor: 'c' } })).toBe(false);
    expect(inputReadsCrmEmail(undefined)).toBe(false);
  });
});
