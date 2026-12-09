import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { describe, expect, it } from 'vitest';
import { buildCrmActivitySoupInput } from './activity-options';
import { companyEmailsSoupInput } from './company-emails';
import { contactEmailsSoupInput } from './contact-emails';
import {
  inputCanIncludeCrm,
  inputCanIncludeCrmContacts,
  inputReadsContributionEmail,
  inputReadsCrmEmail,
} from './list-refresh';
import {
  recordCallsSoupInput,
  recordFilesSoupInput,
  recordReferencesSoupInput,
} from './record-items';

const ID = '00000000-0000-4000-8000-0000000000c1';
const DOMAINS = ['example.com', 'example.org', 'sub.example.com'];

const STATE = {
  view: 'team' as const,
  signalView: 'all' as const,
  primaryLinkId: undefined,
};

const COMPANY = { type: 'company' as const, id: ID, domains: DOMAINS };
const CONTACT = { type: 'contact' as const, id: ID, emails: ['a@example.com'] };

/**
 * What each CRM builder's input reads: whether it can include CRM records
 * and contacts, reads CRM mail, and reads mail by a CRM scope.
 */
const BUILT: [string, SoupInitialInput, boolean, boolean, boolean, boolean][] =
  [
    [
      'company emails',
      companyEmailsSoupInput(COMPANY, STATE),
      false,
      false,
      true,
      true,
    ],
    [
      'company emails, Me and Signal',
      companyEmailsSoupInput(COMPANY, {
        view: 'me',
        signalView: 'signal',
        primaryLinkId: ID,
      }),
      false,
      false,
      true,
      true,
    ],
    [
      'company emails, no domains (property-linked only)',
      companyEmailsSoupInput({ type: 'company', id: ID, domains: [] }, STATE),
      false,
      false,
      true,
      false,
    ],
    [
      'contact emails',
      contactEmailsSoupInput(CONTACT, STATE),
      false,
      false,
      true,
      true,
    ],
    [
      'contact emails, no addresses (property-linked only)',
      contactEmailsSoupInput({ type: 'contact', id: ID, emails: [] }, STATE),
      false,
      false,
      true,
      false,
    ],
    ...(['tasks', 'notes', 'calls', 'email'] as const).map(
      (tab): (typeof BUILT)[number] => [
        `${tab} activity`,
        buildCrmActivitySoupInput(tab),
        false,
        false,
        true,
        false,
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
      ],
      [
        `${scope.type} calls`,
        recordCallsSoupInput(scope),
        false,
        false,
        true,
        false,
      ],
      [
        `${scope.type} references`,
        recordReferencesSoupInput(scope),
        true,
        true,
        true,
        false,
      ],
    ]),
  ];

describe('CRM list readers over GraphQL input', () => {
  it.each(BUILT)(
    'read %s',
    (_name, input, crm, contacts, crmEmail, contribution) => {
      const firstPage = { initial: input };
      expect(inputCanIncludeCrm(firstPage)).toBe(crm);
      expect(inputCanIncludeCrmContacts(firstPage)).toBe(contacts);
      expect(inputReadsCrmEmail(firstPage)).toBe(crmEmail);
      expect(inputReadsContributionEmail(firstPage)).toBe(contribution);
    }
  );

  it("read the builders' disabled inputs as no scope", () => {
    for (const graphql of [
      { initial: companyEmailsSoupInput(undefined, STATE) },
      { initial: contactEmailsSoupInput(undefined, STATE) },
    ]) {
      expect(inputReadsContributionEmail(graphql)).toBe(false);
      expect(inputReadsCrmEmail(graphql)).toBe(false);
    }
  });

  it('read nothing from an input without filters', () => {
    expect(inputCanIncludeCrm({ continuation: { cursor: 'c' } })).toBe(false);
    expect(inputReadsCrmEmail(undefined)).toBe(false);
  });
});

describe('CRM record exclusion as the server reads it', () => {
  const NIL = '00000000-0000-0000-0000-000000000000';
  const COMPANY_ID = '11111111-1111-4111-8111-111111111111';
  const id = (value: string) => ({ literal: { id: value } });
  const hidden = (value: boolean) => ({ literal: { hidden: value } });
  const and = (left: unknown, right: unknown) => ({ and: { left, right } });
  const or = (left: unknown, right: unknown) => ({ or: { left, right } });
  const companies = (crmCompanyFilter: unknown) => ({
    initial: { filters: { crmCompanyFilter } },
  });
  const contacts = (crmContactFilter: unknown) => ({
    initial: { filters: { crmContactFilter } },
  });

  it('skips a list whose company filter is nil IDs alone', () => {
    expect(inputCanIncludeCrm(companies(id(NIL)))).toBe(false);
    expect(inputCanIncludeCrm(companies(or(id(NIL), id(NIL))))).toBe(false);
    expect(inputCanIncludeCrm(companies(and(id(NIL), hidden(false))))).toBe(
      false
    );
  });

  it('reads company IDs under and as the server does', () => {
    expect(inputCanIncludeCrm(companies(and(id(NIL), id(COMPANY_ID))))).toBe(
      true
    );
    expect(inputCanIncludeCrm(companies(and(id(NIL), hidden(true))))).toBe(
      true
    );
  });

  it('keeps refreshing a company filter it cannot read', () => {
    expect(inputCanIncludeCrm(companies({ not: id(NIL) }))).toBe(true);
    expect(inputCanIncludeCrm(companies(or(id(NIL), hidden(false))))).toBe(
      true
    );
  });

  it('skips contacts behind a nil ID on an and path', () => {
    expect(
      inputCanIncludeCrmContacts(contacts(and(id(NIL), hidden(false))))
    ).toBe(false);
    expect(inputCanIncludeCrmContacts(contacts(hidden(false)))).toBe(true);
  });
});
