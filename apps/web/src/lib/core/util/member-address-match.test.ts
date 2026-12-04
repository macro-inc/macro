import { describe, expect, it } from 'vitest';
import {
  leavesOutMemberAddress,
  memberAddressMatch,
  onlyMemberAddressMatch,
  otherMemberAddresses,
  typesAnAddress,
} from './member-address-match';

const VIEWER = 'macro|viewer@example.com';
const PARTICIPANTS = [
  VIEWER,
  'macro|Ana@Example.com',
  'macro|bo@example.org',
  'bot|helper',
];

describe('otherMemberAddresses', () => {
  it('lists the Macro members other than the viewer, lowercased', () => {
    expect(
      otherMemberAddresses(PARTICIPANTS, 'MACRO|Viewer@example.com')
    ).toEqual(['ana@example.com', 'bo@example.org']);
  });

  it('lists nothing without participants or a viewer, or for a channel the viewer is not in', () => {
    expect(otherMemberAddresses(undefined, VIEWER)).toEqual([]);
    expect(otherMemberAddresses(PARTICIPANTS, undefined)).toEqual([]);
    expect(otherMemberAddresses(['macro|ana@example.com'], VIEWER)).toEqual([]);
  });

  it('skips a participant a thin record left without an id', () => {
    expect(
      otherMemberAddresses([VIEWER, null, 'macro|ana@example.com'], VIEWER)
    ).toEqual(['ana@example.com']);
  });
});

describe('memberAddressMatch', () => {
  const addresses = otherMemberAddresses(PARTICIPANTS, VIEWER);

  it('finds a channel by a whole, partial or mixed-case address', () => {
    for (const query of [
      'ana@example.com',
      'ANA@Example.COM',
      'ana@',
      'na@exa',
    ]) {
      expect(memberAddressMatch('Launch', addresses, query)).toBe(
        'ana@example.com'
      );
    }
    expect(memberAddressMatch('Launch', addresses, '@example.org')).toBe(
      'bo@example.org'
    );
  });

  it('needs every other word in the name', () => {
    expect(memberAddressMatch('Launch', addresses, 'launch bo@')).toBe(
      'bo@example.org'
    );
    expect(memberAddressMatch('Launch', addresses, 'roadmap bo@')).toBe(
      undefined
    );
  });

  it('reads a quoted address as the address', () => {
    expect(memberAddressMatch('Launch', addresses, '"ana@example.com"')).toBe(
      'ana@example.com'
    );
  });

  it('never matches the viewer, a word without @, or a name match alone', () => {
    expect(memberAddressMatch('Launch', addresses, 'viewer@')).toBe(undefined);
    expect(memberAddressMatch('Launch', addresses, 'example')).toBe(undefined);
    expect(memberAddressMatch('ops@ team', addresses, 'ops@')).toBe(undefined);
    expect(memberAddressMatch('Launch', [], 'ana@')).toBe(undefined);
  });
});

describe('onlyMemberAddressMatch', () => {
  const addresses = otherMemberAddresses(PARTICIPANTS, VIEWER);

  it('gives the address only when the name holds none of the words', () => {
    expect(onlyMemberAddressMatch('Launch', addresses, 'ana@')).toBe(
      'ana@example.com'
    );
    expect(onlyMemberAddressMatch('Launch', addresses, 'launch ana@')).toBe(
      undefined
    );
    expect(onlyMemberAddressMatch('Launch', addresses, 'bo@')).toBe(
      'bo@example.org'
    );
  });
});

describe('leavesOutMemberAddress', () => {
  const addresses = otherMemberAddresses(PARTICIPANTS, VIEWER);

  it('leaves out a channel by a whole, partial or mixed-case address', () => {
    expect(leavesOutMemberAddress(addresses, ['ANA@example.com'])).toBe(true);
    expect(leavesOutMemberAddress(addresses, ['@example.org'])).toBe(true);
  });

  it('keeps it for a word without @, the viewer, or someone not in it', () => {
    expect(leavesOutMemberAddress(addresses, ['example'])).toBe(false);
    expect(leavesOutMemberAddress(addresses, ['viewer@'])).toBe(false);
    expect(leavesOutMemberAddress(addresses, ['cy@'])).toBe(false);
    expect(leavesOutMemberAddress([], ['ana@'])).toBe(false);
  });
});

describe('typesAnAddress', () => {
  it('reads a domain or a second @ as an address, a name as a name', () => {
    expect(typesAnAddress('example.com')).toBe(true);
    expect(typesAnAddress('ana@example')).toBe(true);
    expect(typesAnAddress('ana')).toBe(false);
    expect(typesAnAddress('Ana Lima')).toBe(false);
  });
});
