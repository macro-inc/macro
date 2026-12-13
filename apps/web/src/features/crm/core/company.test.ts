import { describe, expect, it } from 'vitest';
import {
  companyDomainOf,
  companyDomainProblem,
  companyDomainTyped,
  companyRowDetail,
} from './company';

describe('companyDomainOf', () => {
  it.each([
    [' Acme.COM ', 'acme.com'],
    ['https://www.acme.com/', 'acme.com'],
    ['http://acme.com/about?ref=ad#team', 'acme.com'],
    ['www.acme.co.uk', 'acme.co.uk'],
    ['acme.com:8080', 'acme.com'],
    ['jane@example.com', 'example.com'],
    ['acme.com.', 'acme.com'],
    ['acme.com\u200B', 'acme.com'],
  ])('reads %j as %j', (value, domain) => {
    expect(companyDomainOf(value)).toBe(domain);
  });

  it.each([
    'acme',
    'acme.c',
    '-acme.com',
    'acme..com',
    'acme com',
    'https://',
    `${'a'.repeat(250)}.com`,
  ])('finds no domain in %j', (value) => {
    expect(companyDomainOf(value)).toBeUndefined();
  });
});

describe('companyDomainProblem', () => {
  it.each(['acme', 'acme.', 'acme.c', 'https://', 'www.', 'jane@'])(
    'waits on %j, which more typing can still finish',
    (value) => {
      expect(companyDomainProblem(value)).toBe('unfinished');
    }
  );

  it.each(['acme com', 'acme_corp.com', '-acme', 'acme..com', 'a'.repeat(254)])(
    'flags %j, which no domain can be',
    (value) => {
      expect(companyDomainProblem(value)).toBe('invalid');
    }
  );

  it.each(['', '  ', 'https://www.acme.com/about'])(
    'has nothing to say about %j',
    (value) => {
      expect(companyDomainProblem(value)).toBeUndefined();
    }
  );
});

describe('companyDomainTyped', () => {
  it.each([
    ['acme .com', 'acme.com'],
    ['acme.com\u00A0', 'acme.com'],
    ['acme.com\u200B', 'acme.com'],
    ['<acme.com>', 'acme.com'],
    ['"acme.com"', 'acme.com'],
    ['\u201Cacme.com\u201D', 'acme.com'],
    ['acme\\.com', 'acme.com'],
  ])(
    'drops what no domain, website or address holds from %j',
    (typed, kept) => {
      expect(companyDomainTyped(typed)).toBe(kept);
    }
  );

  it.each([
    'https://www.acme.com/about?ref=ad#team',
    'jane.doe+crm@example.com',
    'acme.com:8080',
    'acme_corp.com',
  ])('keeps %j as typed', (typed) => {
    expect(companyDomainTyped(typed)).toBe(typed);
  });
});

describe('companyRowDetail', () => {
  it('shows the primary domain under a name', () => {
    expect(
      companyRowDetail({
        name: 'Acme',
        domains: [
          { domain: 'acme.example.com' },
          { domain: 'acme.example.org' },
        ],
      })
    ).toBe('acme.example.com');
  });

  it('leaves out a domain the name already is', () => {
    expect(
      companyRowDetail({
        name: 'Acme.example.com',
        domains: [{ domain: 'acme.example.com' }],
      })
    ).toBeUndefined();
  });

  it('shows nothing for a company without a domain', () => {
    expect(companyRowDetail({ name: 'Acme', domains: [] })).toBeUndefined();
  });
});
