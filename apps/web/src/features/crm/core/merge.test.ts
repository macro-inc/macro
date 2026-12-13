import { describe, expect, it } from 'vitest';
import {
  candidateDetail,
  keepListedOrder,
  type MergeCandidate,
  sameCandidate,
  sharedAddressFirst,
} from './merge';

const person = (
  identifiers: string[],
  company?: string,
  name = 'Pat'
): MergeCandidate => ({ id: 'p', name, identifiers, company });

describe('candidateDetail', () => {
  it('shows one address of a person with several, then their company', () => {
    expect(
      candidateDetail(
        'contact',
        person(
          ['pat@shared.example.com', 'pat@beta.example.com'],
          'Beta Partners'
        )
      )
    ).toBe('pat@shared.example.com · Beta Partners');
  });

  it('skips an address that is already the name of a person without one', () => {
    expect(
      candidateDetail(
        'contact',
        person(
          ['pat@beta.example.com', 'pat@shared.example.com'],
          'Beta',
          'pat@beta.example.com'
        )
      )
    ).toBe('pat@shared.example.com · Beta');
  });

  it('shows the company alone for a person without an address', () => {
    expect(candidateDetail('contact', person([], 'Beta'))).toBe('Beta');
  });

  it('keeps every domain of a company', () => {
    expect(
      candidateDetail('company', {
        id: 'c',
        name: 'Acme',
        identifiers: ['acme.example.com', 'acme.example.net'],
      })
    ).toBe('acme.example.com, acme.example.net');
  });
});

describe('sharedAddressFirst', () => {
  it('puts the shared address ahead of the primary one, once', () => {
    expect(
      sharedAddressFirst('pat@beta.example.com', [
        'pat@shared.example.com',
        'pat@beta.example.com',
      ])
    ).toEqual(['pat@shared.example.com', 'pat@beta.example.com']);
  });

  it('lists only the shared addresses of a person with no primary one', () => {
    expect(sharedAddressFirst(null, ['pat@shared.example.com'])).toEqual([
      'pat@shared.example.com',
    ]);
  });
});

describe('keepListedOrder', () => {
  const row = (id: string, name = id) => ({ id, name });

  it('lists the first answer in its ranked order', () => {
    expect(keepListedOrder([], [row('a'), row('b')])).toEqual([
      row('a'),
      row('b'),
    ]);
  });

  it('adds records ranked ahead of the listed ones after them', () => {
    expect(
      keepListedOrder(
        [row('lee'), row('sam')],
        [row('pat'), row('lee'), row('sam')]
      ).map((record) => record.id)
    ).toEqual(['lee', 'sam', 'pat']);
  });

  it('keeps listed records in place when they are ranked again in another order', () => {
    expect(
      keepListedOrder([row('a'), row('b')], [row('b'), row('a')]).map(
        (record) => record.id
      )
    ).toEqual(['a', 'b']);
  });

  it('shows the latest copy of a listed record and drops one no longer ranked', () => {
    expect(
      keepListedOrder(
        [row('a', 'old'), row('b'), row('c')],
        [row('c'), row('a', 'new')]
      )
    ).toEqual([row('a', 'new'), row('c')]);
  });

  it('keeps the listed copy of a record that lists the same way', () => {
    const pat = person(['pat@acme.example.com'], 'Acme');
    const listed = { ...pat, id: 'a' };
    const [kept, renamed] = keepListedOrder(
      [listed, { ...pat, id: 'b' }],
      [
        { ...pat, id: 'a', identifiers: [...pat.identifiers] },
        { ...pat, id: 'b', name: 'Pat Leigh' },
      ],
      sameCandidate
    );
    expect(kept).toBe(listed);
    expect(renamed?.name).toBe('Pat Leigh');
  });
});
