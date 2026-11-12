import { describe, expect, it } from 'vitest';
import { detectSameLanguage } from './detect-language';

describe('on-device language detection', () => {
  it('hides confidently same-language prose', async () => {
    const english =
      'This message is already written in English and does not need to be translated.';
    expect(await detectSameLanguage(english, 'en')).toBe(true);
    expect(await detectSameLanguage(english, 'fr')).toBe(false);
    const french =
      'Bonjour, pouvez-vous vérifier le document avant notre prochaine réunion ?';
    expect(await detectSameLanguage(french, 'fr')).toBe(true);
  });

  it('offers translation for short or ambiguous content', async () => {
    expect(await detectSameLanguage('Hello', 'en')).toBe(false);
    expect(await detectSameLanguage('1234567890 '.repeat(8), 'en')).toBe(false);
    expect(
      await detectSameLanguage(
        'Dette er en dansk besked, som vi skal læse før vores næste møde.',
        'da'
      )
    ).toBe(false);
  });
});
