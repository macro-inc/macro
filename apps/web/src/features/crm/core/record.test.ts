import { describe, expect, it } from 'vitest';
import { recordTrailName, sameRecordScope } from './record';

describe('sameRecordScope', () => {
  const acme = { type: 'company' as const, id: 'c1', domains: ['acme.com'] };

  it('treats a rebuilt scope with the same record as the same', () => {
    expect(sameRecordScope(acme, { ...acme, domains: ['acme.com'] })).toBe(
      true
    );
    expect(sameRecordScope(undefined, undefined)).toBe(true);
  });

  it('tells apart other records, domains and emails', () => {
    expect(sameRecordScope(acme, { ...acme, id: 'c2' })).toBe(false);
    expect(sameRecordScope(acme, { ...acme, domains: ['acme.io'] })).toBe(
      false
    );
    expect(sameRecordScope(acme, undefined)).toBe(false);
    const ada = {
      type: 'contact' as const,
      id: 'p1',
      emails: ['ada@example.com'],
      companyId: 'c1',
    };
    expect(sameRecordScope(ada, { ...ada })).toBe(true);
    expect(sameRecordScope(ada, { ...ada, emails: ['ada@example.org'] })).toBe(
      false
    );
    expect(
      sameRecordScope(ada, {
        ...ada,
        emails: ['ada@example.com', 'ada@example.org'],
      })
    ).toBe(false);
    expect(sameRecordScope(ada, { ...ada, companyId: 'c2' })).toBe(false);
    expect(sameRecordScope(ada, { ...acme, id: 'p1' })).toBe(false);
  });
});

describe('recordTrailName', () => {
  const acme = { type: 'company' as const, id: 'c1', name: 'Acme' };

  it('names the record from its read, else the name it was opened with', () => {
    expect(recordTrailName(acme, { name: 'Acme Inc', isError: false })).toBe(
      'Acme Inc'
    );
    expect(recordTrailName(acme, { name: undefined, isError: false })).toBe(
      'Acme'
    );
  });

  it('drops the opened-with name once the read fails with no name to show', () => {
    expect(recordTrailName(acme, { name: undefined, isError: true })).toBe(
      'Company'
    );
    expect(
      recordTrailName(
        { type: 'contact', id: 'p1', name: 'Sam' },
        { name: null, isError: true }
      )
    ).toBe('Contact');
  });

  it('keeps a name the read still holds through a failed refresh', () => {
    expect(recordTrailName(acme, { name: 'Acme Inc', isError: true })).toBe(
      'Acme Inc'
    );
  });
});
