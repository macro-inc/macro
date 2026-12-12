import { describe, expect, it } from 'vitest';
import { parseDomain, parseEmailTarget, splitEmailTargets } from './domain';

describe('parseDomain', () => {
  it('lowercases a bare domain', () => {
    expect(parseDomain('  Acme.COM ')).toBe('acme.com');
    expect(parseDomain('mail.acme.co.uk')).toBe('mail.acme.co.uk');
  });

  it('takes the domain of an address', () => {
    expect(parseDomain('Person@Example.COM')).toBe('example.com');
    expect(parseDomain('@example.com')).toBe('example.com');
  });

  it('takes the host of a website without www', () => {
    expect(parseDomain('https://www.acme.com/about?x=1')).toBe('acme.com');
    expect(parseDomain('www.acme.com')).toBe('acme.com');
    expect(parseDomain('acme.com/pricing')).toBe('acme.com');
  });

  it('rejects text that names no domain', () => {
    expect(parseDomain('acme')).toBeUndefined();
    expect(parseDomain('acme .com')).toBeUndefined();
    expect(parseDomain('person@')).toBeUndefined();
    expect(parseDomain('')).toBeUndefined();
    expect(parseDomain(`${'a'.repeat(250)}.com`)).toBeUndefined();
  });
});

describe('parseEmailTarget', () => {
  it('reads a domain from a bare domain or a website', () => {
    expect(parseEmailTarget(' Acme.COM ')).toEqual({
      kind: 'domain',
      domain: 'acme.com',
    });
    expect(parseEmailTarget('https://www.harborline.example/pricing')).toEqual({
      kind: 'domain',
      domain: 'harborline.example',
    });
    expect(parseEmailTarget('@kestrel.example')).toEqual({
      kind: 'domain',
      domain: 'kestrel.example',
    });
  });

  it('reads an address however it is written', () => {
    const address = { kind: 'address', address: 'ana@kestrel.example' };
    expect(parseEmailTarget('Ana@Kestrel.example')).toEqual(address);
    expect(parseEmailTarget('mailto:ana@kestrel.example?subject=Hi')).toEqual(
      address
    );
    expect(parseEmailTarget('Ana Park <ana@kestrel.example>')).toEqual(address);
    expect(parseEmailTarget('"Park, Ana" <ana@kestrel.example>')).toEqual(
      address
    );
  });

  it('treats text without an @ that names no domain as a search', () => {
    expect(parseEmailTarget('kestrel')).toEqual({
      kind: 'search',
      query: 'kestrel',
    });
    expect(parseEmailTarget('Ana Park')).toEqual({
      kind: 'search',
      query: 'Ana Park',
    });
    expect(parseEmailTarget('   ')).toEqual({ kind: 'empty' });
  });

  it('marks an @ that makes no full address invalid', () => {
    for (const text of [
      'ana@kestrel',
      'ana@',
      '@',
      'an a@kestrel.example',
      '.ana@kestrel.example',
      'an..a@kestrel.example',
      `${'a'.repeat(250)}@b.example`,
    ])
      expect(parseEmailTarget(text), text).toEqual({ kind: 'invalid_address' });
  });
});

describe('splitEmailTargets', () => {
  it('splits a pasted list on commas, semicolons and new lines', () => {
    expect(
      splitEmailTargets('acme.com, ana@kestrel.example;\nbad@\n\n  b.example ')
    ).toEqual(['acme.com', 'ana@kestrel.example', 'bad@', 'b.example']);
  });

  it('keeps a quoted display name with a comma in one entry', () => {
    const entries = splitEmailTargets(
      '"Lee, Ana" <ana@kestrel.example>, <x,y@b.example>; “Ito, Ivy” <ivy@b.example>; "Unclosed, b.example\nc.example'
    );
    expect(entries).toEqual([
      '"Lee, Ana" <ana@kestrel.example>',
      '<x,y@b.example>',
      '“Ito, Ivy” <ivy@b.example>',
      '"Unclosed, b.example',
      'c.example',
    ]);
    expect(parseEmailTarget(entries[0])).toEqual({
      kind: 'address',
      address: 'ana@kestrel.example',
    });
  });
});
