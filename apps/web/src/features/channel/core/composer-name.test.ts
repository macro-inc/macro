import { describe, expect, it } from 'vitest';
import { directMessageComposerName } from './composer-name';

describe('directMessageComposerName', () => {
  it("keeps an agent teammate's whole name", () => {
    expect(directMessageComposerName('QA Teammate', { agent: true })).toBe(
      'QA Teammate'
    );
  });

  it("shortens a person's first and last name to the first", () => {
    expect(directMessageComposerName('Ada Lovelace', { agent: false })).toBe(
      'Ada'
    );
  });

  it('keeps any other name whole', () => {
    expect(directMessageComposerName('Ada', { agent: false })).toBe('Ada');
    expect(
      directMessageComposerName('Ada King Lovelace', { agent: false })
    ).toBe('Ada King Lovelace');
    expect(directMessageComposerName('Lovelace, Ada', { agent: false })).toBe(
      'Lovelace, Ada'
    );
  });
});
