import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import type { SoupAstBody } from '@queries/soup/items';
import fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import { crmActivityBody } from './activity-filter';
import { companyEmailsArgs, companyEmailsSoupInput } from './company-emails';
import { contactEmailsArgs, contactEmailsSoupInput } from './contact-emails';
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
  recordCallsBody,
  recordFilesBody,
  recordReferencesBody,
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

/** The REST bodies the CRM builders send. */
const BUILT: [string, SoupAstBody][] = [
  ['company emails', companyEmailsArgs(DOMAINS, STATE as never).body],
  [
    'company emails, Me and Signal',
    companyEmailsArgs(DOMAINS, {
      view: 'me',
      signalView: 'signal',
      primaryLinkId: ID,
    }).body,
  ],
  ['contact emails', contactEmailsArgs(['a@example.com'], STATE as never).body],
  ...(['tasks', 'notes', 'calls', 'email'] as const).map(
    (tab): [string, SoupAstBody] => [`${tab} activity`, crmActivityBody(tab)]
  ),
  ...[
    { type: 'company' as const, id: ID, domains: DOMAINS },
    { type: 'contact' as const, id: ID, emails: ['a@example.com'] },
  ].flatMap((scope): [string, SoupAstBody][] => [
    [`${scope.type} files`, recordFilesBody(scope)],
    [`${scope.type} calls`, recordCallsBody(scope)],
    [`${scope.type} references`, recordReferencesBody(scope)],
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
  it.each(BUILT)('agree with the REST readers for %s', (_name, body) => {
    expectReadersAgree(body);
  });

  it('agree with the REST readers for any lowercase body', () => {
    fc.assert(fc.property(bodies, expectReadersAgree), {
      numRuns: RUNS,
      seed: SEED,
    });
  });

  it('match a company scope in any case, where REST matches only its own', () => {
    const body = companyEmailsArgs(['Example.COM'], STATE as never).body;
    expect(isCompanyEmailBody(body, ['example.com'])).toBe(false);
    expect(inputReadsCompanyEmail(input(body), ['example.com'])).toBe(true);
    expect(isCompanyEmailBody(body, ['Example.COM'])).toBe(true);
    expect(inputReadsCompanyEmail(input(body), ['Example.COM'])).toBe(true);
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
    for (const [args, graphql] of [
      [companyEmailsArgs([], state), companyEmailsSoupInput([], state)],
      [contactEmailsArgs([], state), contactEmailsSoupInput([], state)],
    ] as const) {
      expect(isContributionEmailRead(args.body)).toBe(true);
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
