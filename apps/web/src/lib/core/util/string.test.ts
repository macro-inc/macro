import { describe, expect, it } from 'vitest';
import runFixtures from '../../../../../../crates/types/primitives/subsequence_match/src/run-fixtures.tsv?raw';
import {
  formatOrdinal,
  holdsTokenRun,
  isCharacterSubsequence,
  isEmojiOnly,
  markTopLevelLabel,
  matchesTokenRuns,
  TOP_LEVEL_MARK,
} from './string';

describe('formatOrdinal', () => {
  it.each([
    [1, '1st'],
    [2, '2nd'],
    [3, '3rd'],
    [4, '4th'],
    [11, '11th'],
    [12, '12th'],
    [13, '13th'],
    [21, '21st'],
    [22, '22nd'],
    [23, '23rd'],
    [-1, '-1st'],
  ])('formats %d as %s', (value, expected) => {
    expect(formatOrdinal(value)).toBe(expected);
  });
});

describe('isEmojiOnly', () => {
  it('returns true for single emoji', () => {
    expect(isEmojiOnly('🎉')).toBe(true);
    expect(isEmojiOnly('👍')).toBe(true);
    expect(isEmojiOnly('❤️')).toBe(true);
  });

  it('returns true for multiple emojis', () => {
    expect(isEmojiOnly('🎉🎊🎈')).toBe(true);
    expect(isEmojiOnly('👍👍👍')).toBe(true);
  });

  it('returns true for emojis with spaces', () => {
    expect(isEmojiOnly('🎉 🎊 🎈')).toBe(true);
    expect(isEmojiOnly('  🎉  ')).toBe(true);
  });

  it('returns true for composite emojis (ZWJ sequences)', () => {
    expect(isEmojiOnly('👨‍👩‍👧‍👦')).toBe(true); // family emoji
    expect(isEmojiOnly('👩‍💻')).toBe(true); // woman technologist
  });

  it('returns true for flag emojis', () => {
    expect(isEmojiOnly('🇺🇸')).toBe(true);
    expect(isEmojiOnly('🇬🇧')).toBe(true);
  });

  it('returns true for skin tone variants', () => {
    expect(isEmojiOnly('👍🏻')).toBe(true);
    expect(isEmojiOnly('👍🏿')).toBe(true);
  });

  it('returns false for text with emojis', () => {
    expect(isEmojiOnly('Hello 👋')).toBe(false);
    expect(isEmojiOnly('🎉 party!')).toBe(false);
    expect(isEmojiOnly('Great job 👍')).toBe(false);
  });

  it('returns false for plain text', () => {
    expect(isEmojiOnly('Hello')).toBe(false);
    expect(isEmojiOnly('hello world')).toBe(false);
  });

  it('returns false for empty string', () => {
    expect(isEmojiOnly('')).toBe(false);
    expect(isEmojiOnly('   ')).toBe(false);
  });

  it('returns false for numbers', () => {
    expect(isEmojiOnly('123')).toBe(false);
    expect(isEmojiOnly('🎉 123')).toBe(false);
  });

  it('returns false for punctuation', () => {
    expect(isEmojiOnly('!')).toBe(false);
    expect(isEmojiOnly('🎉!')).toBe(false);
  });
});

describe('token matches', () => {
  it('agree with the native fixtures in both modes', () => {
    for (const line of runFixtures.trimEnd().split('\n').slice(1)) {
      const [fixture, token, holds, subsequence] = line.split('\t');
      const text = fixture.replaceAll('{tld}', TOP_LEVEL_MARK);
      expect(holdsTokenRun(text, token), `${text} / ${token}`).toBe(
        holds === '1'
      );
      expect(isCharacterSubsequence(token, text), `${text} / ${token}`).toBe(
        subsequence === '1'
      );
    }
  });
});

describe('matchesTokenRuns', () => {
  it.each([
    ['Macro Support x hello', 'SUPPORT  hello', true],
    ['Avery Morgan, Blair Chen', 'blair,avery', true],
    ['User Zero', 'userzero', true],
    ['Macro Support x campus events', 'acme', false],
    ['Avery Morgan, Blair Chen', 'blair, casey', false],
    ['Avery Morgan', ' , ', false],
    ['Avery Morgan', '  ', true],
    // Split at Unicode white space only, as the cache's SearchQuery splits.
    ['Weekly plan', 'weekly\u0085plan', true],
    ['Weekly plan', 'weekly\uFEFFplan', false],
  ])('%s for %s is %s', (text, query, matches) => {
    expect(matchesTokenRuns(text, query)).toBe(matches);
  });
});

describe('markTopLevelLabel', () => {
  it('marks a domain before its last label, as the cache projection does', () => {
    expect(markTopLevelLabel('acme.com')).toBe(`acme.${TOP_LEVEL_MARK}com`);
    expect(markTopLevelLabel('mail.acme.co.uk')).toBe(
      `mail.acme.co.${TOP_LEVEL_MARK}uk`
    );
    expect(markTopLevelLabel('localhost')).toBe('localhost');
  });
});
