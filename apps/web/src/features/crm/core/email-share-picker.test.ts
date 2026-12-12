import { describe, expect, it } from 'vitest';
import {
  colleagueDomain,
  companyCheck,
  groupCheck,
  hasShareTargets,
  initialShareSelection,
  isColleagueAddress,
  keepCompanyIdentity,
  matchesShareSearch,
  ruleRefused,
  type ShareCompany,
  sameShareRules,
  savedShareRules,
  shareCompanies,
  shareCounts,
  shareRules,
  stopsSharing,
  withCompanies,
  withPeople,
  withShareTargets,
} from './email-share-picker';

const company = (
  domain: string,
  group: ShareCompany['group'],
  people: string[] = []
): ShareCompany => ({
  domain,
  group,
  people: people.map((email) => ({ email })),
  totalPeople: people.length,
});

const LIST = [
  company('northwind.example', 'two_way', [
    'bob@northwind.example',
    'priya@northwind.example',
  ]),
  company('globex.example', 'two_way', ['carol@globex.example']),
  company('salesflow.example', 'they_wrote', ['alex@salesflow.example']),
  company('quiet.example', 'you_wrote', ['kim@quiet.example']),
  company('alerts.example', 'automated', ['noreply@alerts.example']),
];

describe('initialShareSelection', () => {
  it('ticks every two-way company and nobody else for a first share', () => {
    expect(initialShareSelection(LIST, undefined)).toEqual({
      domains: ['northwind.example', 'globex.example'],
      addresses: [],
    });
  });

  it('ticks exactly what the saved rules name when editing', () => {
    const saved = savedShareRules({
      schema_version: 1,
      include: [
        { kind: 'domain', domain: 'Quiet.example' },
        { kind: 'address', address: 'alex@salesflow.example' },
        { kind: 'thread', thread_id: 't1' },
      ],
    });
    expect(initialShareSelection(LIST, saved)).toEqual({
      domains: ['quiet.example'],
      addresses: ['alex@salesflow.example'],
    });
  });
});

describe('hasShareTargets', () => {
  it('counts only the domain and address rules the picker shows', () => {
    expect(
      hasShareTargets(
        savedShareRules({
          schema_version: 1,
          include: [{ kind: 'thread', thread_id: 't1' }],
        })
      )
    ).toBe(false);
    expect(hasShareTargets(savedShareRules(null))).toBe(false);
    expect(
      hasShareTargets(
        savedShareRules({
          schema_version: 1,
          include: [
            { kind: 'thread', thread_id: 't1' },
            { kind: 'address', address: 'alex@salesflow.example' },
          ],
        })
      )
    ).toBe(true);
  });
});

describe('shareRules', () => {
  it('saves companies as domains and people their company does not cover as addresses', () => {
    let selection = initialShareSelection(LIST, undefined);
    selection = withPeople(
      selection,
      ['bob@northwind.example', 'alex@salesflow.example'],
      true
    );
    expect(shareRules(selection, [])).toEqual({
      schema_version: 1,
      include: [
        { kind: 'domain', domain: 'globex.example' },
        { kind: 'domain', domain: 'northwind.example' },
        { kind: 'address', address: 'alex@salesflow.example' },
      ],
    });
    expect(shareCounts(selection)).toEqual({ companies: 2, people: 1 });
  });

  it('keeps thread, contact and company rules the picker does not show', () => {
    const saved = savedShareRules({
      schema_version: 1,
      include: [
        { kind: 'thread', thread_id: 't1' },
        { kind: 'domain', domain: 'globex.example' },
        { kind: 'company', company_id: 'c1' },
      ],
    });
    const selection = withCompanies(
      initialShareSelection(LIST, saved),
      ['globex.example'],
      false
    );
    expect(shareRules(selection, saved.kept).include).toEqual([
      { kind: 'thread', thread_id: 't1' },
      { kind: 'company', company_id: 'c1' },
    ]);
  });

  it('drops a subdomain or address a ticked parent domain already covers', () => {
    const selection = {
      domains: ['acme.example', 'eu.acme.example'],
      addresses: ['ana@eu.acme.example'],
    };
    expect(shareRules(selection, []).include).toEqual([
      { kind: 'domain', domain: 'acme.example' },
    ]);
    expect(shareCounts(selection)).toEqual({ companies: 1, people: 0 });
  });
});

describe('checks', () => {
  it('shows a company with only some people ticked as mixed, and a group by its companies', () => {
    let selection = withCompanies(
      initialShareSelection(LIST, undefined),
      ['northwind.example'],
      false
    );
    selection = withPeople(selection, ['bob@northwind.example'], true);
    expect(companyCheck(selection, LIST[0])).toBe('mixed');
    expect(groupCheck(selection, LIST.slice(0, 2))).toBe('mixed');
    expect(groupCheck(selection, LIST.slice(2, 3))).toBe('unchecked');
    expect(
      groupCheck(withCompanies(selection, ['northwind.example'], true), [
        LIST[0],
        LIST[1],
      ])
    ).toBe('checked');
  });
});

describe('withShareTargets', () => {
  it('adds rows for saved or typed targets the list does not show, under Added', () => {
    const rows = withShareTargets(
      LIST,
      ['harborline.example', 'globex.example'],
      ['ana@kestrel.example', 'dan@globex.example', 'carol@globex.example']
    );
    expect(rows.map((row) => [row.domain, row.group])).toEqual([
      ['harborline.example', 'added'],
      ['kestrel.example', 'added'],
      ...LIST.map((row) => [row.domain, row.group]),
    ]);
    const globex = rows.find((row) => row.domain === 'globex.example');
    expect(globex?.people.map((person) => person.email)).toEqual([
      'carol@globex.example',
      'dan@globex.example',
    ]);
    expect(LIST[1].people).toHaveLength(1);
  });

  it('keeps an untouched row the same object, and never counts a listed person twice', () => {
    const wide = { ...LIST[1], totalPeople: 4 };
    const rows = withShareTargets([LIST[0], wide], [], ['dan@globex.example']);
    expect(rows[0]).toBe(LIST[0]);
    expect(rows[1].totalPeople).toBe(4);
    expect(withShareTargets(LIST, [], ['ana@kestrel.example'])[0]).toEqual({
      domain: 'kestrel.example',
      group: 'added',
      people: [{ email: 'ana@kestrel.example' }],
      totalPeople: 1,
      lastInteraction: undefined,
    });
  });
});

describe('ruleRefused', () => {
  it('reads a worded 4xx as a refused rule, and a bare 429, 5xx or network failure as not', () => {
    const http = (message: string) => [{ code: 'HTTP_ERROR', message }];
    expect(ruleRefused(http('domain rules require a company domain'))).toBe(
      true
    );
    expect(ruleRefused(http('HTTP error! status: 400'))).toBe(true);
    expect(ruleRefused(http('HTTP error! status: 503'))).toBe(false);
    expect(ruleRefused(http('HTTP error! status: 429'))).toBe(false);
    expect(
      ruleRefused([{ code: 'NETWORK_ERROR', message: 'Failed to fetch' }])
    ).toBe(false);
  });
});

describe('keepCompanyIdentity', () => {
  it('reuses the previous object for a row that did not change', () => {
    const before = withShareTargets(LIST, ['harborline.example'], []);
    const after = keepCompanyIdentity(
      before,
      withShareTargets(LIST, ['harborline.example'], ['dan@globex.example'])
    );
    expect(after[0]).toBe(before[0]);
    expect(after[1]).toBe(before[1]);
    expect(after[2]).not.toBe(before[2]);
    expect(after[2].people).toHaveLength(2);
  });
});

describe('editing saved rules', () => {
  it('says a saved company stops sharing once unticked, and nothing changed when re-ticked', () => {
    const saved = savedShareRules({
      schema_version: 1,
      include: [{ kind: 'domain', domain: 'globex.example' }],
    });
    const unticked = withCompanies(
      initialShareSelection(LIST, saved),
      ['globex.example'],
      false
    );
    expect(stopsSharing(unticked, saved, 'globex.example')).toBe(true);
    expect(sameShareRules(unticked, saved)).toBe(false);
    const back = withCompanies(unticked, ['globex.example'], true);
    expect(stopsSharing(back, saved, 'globex.example')).toBe(false);
    expect(sameShareRules(back, saved)).toBe(true);
  });
});

describe('shareCompanies and search', () => {
  it('maps the read and matches a domain, address or name', () => {
    const [row] = shareCompanies({
      domains: [
        {
          domain: 'globex.example',
          group: 'two_way',
          last_interaction: '2026-12-09T00:00:00Z',
          total_people: 1,
          people: [
            {
              email: 'carol@globex.example',
              name: ' Carol White ',
              last_interaction: '2026-12-09T00:00:00Z',
            },
          ],
        },
      ],
    });
    expect(row.people[0].name).toBe('Carol White');
    expect(matchesShareSearch(row, 'GLO')).toBe(true);
    expect(matchesShareSearch(row, 'white')).toBe(true);
    expect(matchesShareSearch(row, 'carol@')).toBe(true);
    expect(matchesShareSearch(row, 'kestrel')).toBe(false);
  });
});

describe('colleagueDomain', () => {
  const read = {
    domains: [],
    total_domains: 0,
    internal_domains: ['example.com', 'branch.example'],
  };

  it('names the internal domain an address or domain is at or under', () => {
    expect(colleagueDomain('Sam@eu.Branch.example', read)).toBe(
      'branch.example'
    );
    expect(colleagueDomain('eu.branch.example', read)).toBe('branch.example');
    expect(colleagueDomain('example.com', read)).toBe('example.com');
    expect(colleagueDomain('sam@abranch.example', read)).toBeUndefined();
    expect(colleagueDomain('samco.example', read)).toBeUndefined();
  });

  it('names an internal domain under a domain, which a rule for it would cover', () => {
    expect(colleagueDomain('example', read)).toBe('branch.example');
    expect(colleagueDomain('x@example', read)).toBeUndefined();
  });

  it('names no one before the read loads', () => {
    expect(colleagueDomain('sam@example.com', undefined)).toBeUndefined();
  });
});

describe('isColleagueAddress', () => {
  const read = (internal?: string[]) => ({
    domains: [],
    total_domains: 0,
    internal_domains: internal,
  });

  it('names an address at or under a domain the read calls internal', () => {
    const internal = read(['example.com', 'branch.example']);
    expect(isColleagueAddress('Sam@Example.com', internal)).toBe(true);
    expect(isColleagueAddress('sam@eu.branch.example', internal)).toBe(true);
    expect(isColleagueAddress('sam@samco.example', internal)).toBe(false);
    expect(isColleagueAddress('sam@abranch.example', internal)).toBe(false);
  });

  it('names no one before the read loads or from a service that sends no internal domains', () => {
    expect(isColleagueAddress('sam@example.com', undefined)).toBe(false);
    expect(isColleagueAddress('sam@example.com', read())).toBe(false);
  });
});
