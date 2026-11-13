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

  it('leaves short or ambiguous content uncertain', async () => {
    expect(await detectSameLanguage('Hello', 'en')).toBeUndefined();
    expect(
      await detectSameLanguage('1234567890 '.repeat(8), 'en')
    ).toBeUndefined();
    expect(
      await detectSameLanguage(
        'Dette er en dansk besked, som vi skal læse før vores næste møde.',
        'da'
      )
    ).toBeUndefined();
  });

  it('recognizes long foreign prose without becoming less confident with length', async () => {
    const french =
      'Bonjour, pouvez-vous vérifier le document avant notre prochaine réunion ? '.repeat(
        66
      );
    expect(await detectSameLanguage(french, 'en')).toBe(false);
    expect(await detectSameLanguage(french, 'fr')).toBe(true);
    expect(
      await detectSameLanguage(`${french}${'Extra text '.repeat(1000)}`, 'en')
    ).toBe(false);
  });

  it('compares confidence with the target rather than another foreign language', async () => {
    const spanish =
      'Este mensaje está escrito en español y necesitamos revisar el documento antes de la próxima reunión. '.repeat(
        6
      );
    expect(await detectSameLanguage(spanish, 'en')).toBe(false);
    const english =
      'This message is already written in English and does not need to be translated. '.repeat(
        26
      );
    expect(await detectSameLanguage(english, 'en')).toBe(true);
    expect(await detectSameLanguage(english, 'fr')).toBe(false);
  });

  it('keeps closely ranked languages uncertain even in a long message', async () => {
    const danish =
      'Dette er en dansk besked, som vi skal læse før vores næste møde. '.repeat(
        66
      );
    expect(await detectSameLanguage(danish, 'da')).toBeUndefined();
  });

  it('leaves an unsupported target language uncertain', async () => {
    expect(
      await detectSameLanguage(
        'This message is already written in English and does not need to be translated.',
        'unknown'
      )
    ).toBeUndefined();
  });
});
