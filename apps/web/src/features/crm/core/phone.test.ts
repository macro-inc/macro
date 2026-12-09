// @vitest-environment node
import { type CountryCode, getExampleNumber } from 'libphonenumber-js/min';
import examples from 'libphonenumber-js/mobile/examples';
import { describe, expect, it } from 'vitest';
import {
  applyPhoneInput,
  caretPositionAfterFormat,
  defaultPhoneCountry,
  filterPhoneCountries,
  formatPhoneForDisplay,
  getPhoneCountries,
  parseExistingPhone,
  phoneExample,
  phoneNumberProblem,
  reformatPhoneForCountry,
  toE164PhoneNumber,
} from './phone';

function exampleFor(country: CountryCode) {
  const example = getExampleNumber(country, examples);
  if (!example) throw new Error(`Missing example number for ${country}`);
  return example;
}

describe('defaultPhoneCountry', () => {
  it('uses the region from BCP 47 locales', () => {
    expect(defaultPhoneCountry('en-US')).toBe('US');
    expect(defaultPhoneCountry('en-GB')).toBe('GB');
    expect(defaultPhoneCountry('de-AT')).toBe('AT');
    expect(defaultPhoneCountry('zh-Hans-TW')).toBe('TW');
    expect(defaultPhoneCountry('pt_BR')).toBe('BR');
  });

  it('picks the first locale that names a supported region', () => {
    expect(defaultPhoneCountry(['fr', 'en-GB', 'en-US'])).toBe('GB');
    expect(defaultPhoneCountry(['es-419', 'es-MX'])).toBe('MX');
  });

  it('falls back to US when locales name no supported region or are invalid', () => {
    expect(defaultPhoneCountry('en')).toBe('US');
    expect(defaultPhoneCountry('fr')).toBe('US');
    expect(defaultPhoneCountry('es-419')).toBe('US');
    expect(defaultPhoneCountry([])).toBe('US');
    expect(defaultPhoneCountry(undefined)).toBe('US');
    expect(defaultPhoneCountry('not a valid locale')).toBe('US');
  });
});

describe('getPhoneCountries and filterPhoneCountries', () => {
  it('localizes country names with Intl.DisplayNames and omits flag emoji', () => {
    const en = getPhoneCountries('en');
    const de = getPhoneCountries('de');

    const enGermany = en.find((c) => c.country === 'DE');
    const deGermany = de.find((c) => c.country === 'DE');

    expect(enGermany).toEqual({
      country: 'DE',
      name: 'Germany',
      callingCode: '49',
      dialCode: '+49',
    });
    expect(deGermany?.name).toBe('Deutschland');
    // No regional indicator (flag emoji) characters in any country label.
    expect(en.every((c) => !/[\u{1F1E6}-\u{1F1FF}]/u.test(c.name))).toBe(true);
  });

  it('searches by country name, ISO code, and dialing code with primary countries first', () => {
    const countries = getPhoneCountries('en');

    expect(filterPhoneCountries(countries, 'united king')[0]?.country).toBe(
      'GB'
    );
    expect(filterPhoneCountries(countries, 'gb')[0]?.country).toBe('GB');
    expect(filterPhoneCountries(countries, '+44')[0]?.country).toBe('GB');
    expect(filterPhoneCountries(countries, '+ 44')[0]?.country).toBe('GB');
    expect(filterPhoneCountries(countries, '44')[0]?.country).toBe('GB');
    expect(filterPhoneCountries(countries, '+1')[0]?.country).toBe('US');
    expect(
      filterPhoneCountries(countries, 'cote').some((c) => c.country === 'CI')
    ).toBe(true);
  });
});

describe('toE164PhoneNumber', () => {
  it('converts national numbers to E.164 for the selected country', () => {
    const gb = exampleFor('GB');
    expect(toE164PhoneNumber('(415) 555-0199', 'US')).toBe('+14155550199');
    expect(toE164PhoneNumber('202-555-0143', 'US')).toBe('+12025550143');
    expect(toE164PhoneNumber(gb.nationalNumber, 'GB')).toBe(gb.number);
  });

  it('drops national trunk prefixes where required and keeps mandatory leading zeros', () => {
    for (const country of ['GB', 'DE', 'FR', 'JP'] as const) {
      const example = exampleFor(country);
      const nationalWithTrunk = example.formatNational();
      expect(nationalWithTrunk.startsWith('0')).toBe(true);
      expect(toE164PhoneNumber(nationalWithTrunk, country)).toBe(
        example.number
      );
      expect(example.number.startsWith(`+${example.countryCallingCode}0`)).toBe(
        false
      );
    }

    // Italian landlines keep their leading 0 in E.164.
    const italianLandline = toE164PhoneNumber('06 1234 5678', 'IT');
    expect(italianLandline?.startsWith('+3906')).toBe(true);
    expect(italianLandline?.length).toBe(13);
  });

  it('accepts international numbers starting with + or 00 regardless of selected country', () => {
    const gb = exampleFor('GB');
    const fr = exampleFor('FR');

    expect(toE164PhoneNumber(gb.formatInternational(), 'US')).toBe(gb.number);
    expect(
      toE164PhoneNumber(
        `+${gb.countryCallingCode} (0) ${gb.nationalNumber}`,
        'US'
      )
    ).toBe(gb.number);
    expect(
      toE164PhoneNumber(`00${gb.countryCallingCode} ${gb.nationalNumber}`, 'US')
    ).toBe(gb.number);
    expect(
      toE164PhoneNumber(
        `00 ${fr.countryCallingCode} ${fr.nationalNumber}`,
        'US'
      )
    ).toBe(fr.number);
  });

  it('rejects empty, too-short, too-long, or non-phone text', () => {
    expect(toE164PhoneNumber('', 'US')).toBeUndefined();
    expect(toE164PhoneNumber('12345', 'US')).toBeUndefined();
    expect(toE164PhoneNumber('415-555-0199 ext 12', 'US')).toBeUndefined();
    expect(toE164PhoneNumber('415+5550199', 'US')).toBeUndefined();
    expect(toE164PhoneNumber('not a number', 'US')).toBeUndefined();
    expect(toE164PhoneNumber('1234567890123456', 'US')).toBeUndefined();
  });
});

describe('applyPhoneInput', () => {
  it('formats national numbers as you type with or without trunk prefix', () => {
    const gb = exampleFor('GB');

    expect(applyPhoneInput('4155550199', 'US')).toEqual({
      country: 'US',
      value: '(415) 555-0199',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(applyPhoneInput(`0${gb.nationalNumber}`, 'GB')).toEqual({
      country: 'GB',
      value: gb.formatNational(),
      switchedCountry: false,
      strippedPrefix: false,
    });
    const withoutTrunk = applyPhoneInput(gb.nationalNumber, 'GB');
    expect(withoutTrunk.country).toBe('GB');
    expect(withoutTrunk.switchedCountry).toBe(false);
    expect(withoutTrunk.value).toContain(' ');
  });

  it('preserves non-geographic calling codes and drops stray mid-string plus signs', () => {
    const uifn = ['+', '800', '1234', '5678'].join('');
    expect(applyPhoneInput(uifn, 'GB')).toEqual({
      country: 'GB',
      value: uifn,
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(parseExistingPhone(uifn, 'US')).toEqual({
      country: 'US',
      national: uifn,
    });
    expect(applyPhoneInput('415+5550199', 'US')).toEqual({
      country: 'US',
      value: '(415) 555-0199',
      switchedCountry: false,
      strippedPrefix: false,
    });
  });

  it('drops letters and symbols as they are typed or pasted', () => {
    expect(applyPhoneInput('(823) 132s', 'US', '(823) 132').value).toBe(
      '(823) 132'
    );
    expect(applyPhoneInput('(823) 132sssdfsdfsd', 'US').value).toBe(
      '(823) 132'
    );
    expect(applyPhoneInput('415abc555#0199*', 'US').value).toBe(
      '(415) 555-0199'
    );
    expect(applyPhoneInput('abc', 'US').value).toBe('');
    expect(applyPhoneInput('Call +44 7400 123456 now', 'US')).toEqual({
      country: 'GB',
      value: '7400 123456',
      switchedCountry: true,
      strippedPrefix: true,
    });
  });

  it('stops at the longest number the selected country allows', () => {
    expect(applyPhoneInput('415555019912345', 'US').value).toBe(
      '(415) 555-0199'
    );
    expect(
      applyPhoneInput('(415) 555-01991', 'US', '(415) 555-0199').value
    ).toBe('(415) 555-0199');
    expect(applyPhoneInput('141555501990', 'US').value).toBe(
      '1 (415) 555-0199'
    );
    expect(applyPhoneInput('7400123456789', 'GB').value).toBe('7400 123456');
    expect(applyPhoneInput('074001234567', 'GB').value).toBe('07400 123456');
    expect(applyPhoneInput('15123456789012345678', 'DE').value).toBe(
      '151234567890123'
    );
    expect(applyPhoneInput('81234567890123456', 'IN').value).toBe(
      '8123456789012'
    );
    expect(applyPhoneInput('119612345678', 'BR').value).toBe('(11) 96123-4567');
    expect(applyPhoneInput('+44 7400 1234567', 'US')).toEqual({
      country: 'GB',
      value: '7400 123456',
      switchedCountry: true,
      strippedPrefix: true,
    });
  });

  it('keeps the first digits of a long paste at the end and refuses digits inserted before it', () => {
    expect(
      applyPhoneInput('(415) 555-01991234', 'US', '(415) 555-01', null).value
    ).toBe('(415) 555-0199');
    expect(
      applyPhoneInput('(415) 555-01991234', 'US', '(415) 555-01', 18).value
    ).toBe('(415) 555-0199');
    expect(
      applyPhoneInput('(4155) 555-0199', 'US', '(415) 555-0199', 5).value
    ).toBe('(415) 555-0199');
    expect(
      applyPhoneInput('(415) 555-0199', 'US', '(415) 555-019', 13).value
    ).toBe('(415) 555-0199');
  });

  it('switches the country when pasting or typing + or 00 numbers', () => {
    const gb = exampleFor('GB');
    const fr = exampleFor('FR');

    const pastedGb = applyPhoneInput(gb.formatInternational(), 'US');
    expect(pastedGb.country).toBe('GB');
    expect(pastedGb.switchedCountry).toBe(true);
    expect(pastedGb.strippedPrefix).toBe(true);
    expect(toE164PhoneNumber(pastedGb.value, pastedGb.country)).toBe(gb.number);

    const pastedGbWithTrunk = applyPhoneInput(
      `+${gb.countryCallingCode} (0) ${gb.nationalNumber}`,
      'US'
    );
    expect(pastedGbWithTrunk.country).toBe('GB');
    expect(pastedGbWithTrunk.switchedCountry).toBe(true);
    expect(
      toE164PhoneNumber(pastedGbWithTrunk.value, pastedGbWithTrunk.country)
    ).toBe(gb.number);

    const pastedDoubleZero = applyPhoneInput(
      `00 ${fr.countryCallingCode} ${fr.nationalNumber}`,
      'US'
    );
    expect(pastedDoubleZero.country).toBe('FR');
    expect(pastedDoubleZero.switchedCountry).toBe(true);
    expect(
      toE164PhoneNumber(pastedDoubleZero.value, pastedDoubleZero.country)
    ).toBe(fr.number);

    expect(applyPhoneInput('+1 416 555 0199', 'GB')).toEqual({
      country: 'CA',
      value: '(416) 555-0199',
      switchedCountry: true,
      strippedPrefix: true,
    });
  });

  it('waits while typing an incomplete + or 00 calling code, then switches when complete', () => {
    expect(applyPhoneInput('+', 'US')).toEqual({
      country: 'US',
      value: '+',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(applyPhoneInput('+4', 'US')).toEqual({
      country: 'US',
      value: '+4',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(applyPhoneInput('+42', 'US')).toEqual({
      country: 'US',
      value: '+42',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(applyPhoneInput('+420', 'US')).toEqual({
      country: 'CZ',
      value: '',
      switchedCountry: true,
      strippedPrefix: true,
    });
    expect(applyPhoneInput('00', 'US')).toEqual({
      country: 'US',
      value: '00',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(applyPhoneInput('004', 'US')).toEqual({
      country: 'US',
      value: '004',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(applyPhoneInput('0044', 'US')).toEqual({
      country: 'GB',
      value: '',
      switchedCountry: true,
      strippedPrefix: true,
    });
  });

  it('drops the preceding digit when backspacing a trailing formatting parenthesis', () => {
    expect(applyPhoneInput('(415', 'US', '(415)')).toEqual({
      country: 'US',
      value: '41',
      switchedCountry: false,
      strippedPrefix: false,
    });
    // Backspacing a separator in the middle keeps digits intact.
    expect(applyPhoneInput('(415) 5550199', 'US', '(415) 555-0199')).toEqual({
      country: 'US',
      value: '(415) 5550199',
      switchedCountry: false,
      strippedPrefix: false,
    });
  });
});

describe('phoneNumberProblem', () => {
  it('accepts complete numbers each country uses', () => {
    expect(phoneNumberProblem('(415) 555-0199', 'US')).toBeUndefined();
    expect(phoneNumberProblem('7400 123456', 'GB')).toBeUndefined();
    expect(phoneNumberProblem('07400 123456', 'GB')).toBeUndefined();
    expect(phoneNumberProblem('1512 3456789', 'DE')).toBeUndefined();
    expect(phoneNumberProblem('030 123456', 'DE')).toBeUndefined();
    expect(phoneNumberProblem('81234 56789', 'IN')).toBeUndefined();
    expect(phoneNumberProblem('(11) 96123-4567', 'BR')).toBeUndefined();
    expect(phoneNumberProblem('+44 7400 123456', 'US')).toBeUndefined();
  });

  it('calls numbers missing digits too short', () => {
    expect(phoneNumberProblem('(415) 555', 'US')).toBe('tooShort');
    expect(phoneNumberProblem('7400 12', 'GB')).toBe('tooShort');
    expect(phoneNumberProblem('151', 'DE')).toBe('tooShort');
    expect(phoneNumberProblem('81234', 'IN')).toBe('tooShort');
    expect(phoneNumberProblem('(11) 9612', 'BR')).toBe('tooShort');
  });

  it("refuses possible-length numbers outside the country's ranges", () => {
    expect(phoneNumberProblem('1234567890', 'US')).toBe('invalid');
    expect(phoneNumberProblem('7400 12345', 'GB')).toBe('invalid');
    expect(phoneNumberProblem('81234 5678', 'IN')).toBe('invalid');
    expect(phoneNumberProblem('', 'US')).toBe('invalid');
    expect(phoneNumberProblem('415-555-0199 ext 12', 'US')).toBe('invalid');
  });
});

describe('phoneExample', () => {
  it("formats each country's example mobile number as the field shows it", () => {
    expect(phoneExample('US', examples)).toBe('(201) 555-0123');
    expect(phoneExample('GB', examples)).toBe('7400 123456');
    expect(phoneExample('DE', examples)).toBe('1512 3456789');
    expect(phoneExample('IN', examples)).toBe('81234 56789');
    expect(phoneExample('BR', examples)).toBe('(11) 96123-4567');
  });
});

describe('parseExistingPhone and reformatPhoneForCountry', () => {
  it('selects the saved number country and formats it nationally for editing', () => {
    const gb = exampleFor('GB');
    const parsedGb = parseExistingPhone(gb.number, 'US');
    expect(parsedGb.country).toBe('GB');
    expect(toE164PhoneNumber(parsedGb.national, parsedGb.country)).toBe(
      gb.number
    );

    expect(parseExistingPhone('+12025550143', 'GB')).toEqual({
      country: 'US',
      national: '(202) 555-0143',
    });
    expect(parseExistingPhone('', 'GB')).toEqual({
      country: 'GB',
      national: '',
    });
  });

  it('preserves canonical digits when a national number starts with its own calling code', () => {
    // German area code 04930 begins with Germany's calling code 49.
    const germanNumber = ['+', '49', '49', '30', '1234567'].join('');
    const reopened = parseExistingPhone(germanNumber, 'US');
    expect(reopened.country).toBe('DE');
    expect(reopened.national).toBe('4930 1234567');
    expect(toE164PhoneNumber(reopened.national, reopened.country)).toBe(
      germanNumber
    );
    expect(toE164PhoneNumber('04930 1234567', 'DE')).toBe(germanNumber);

    const pasted = applyPhoneInput(germanNumber, 'US');
    expect(pasted.country).toBe('DE');
    expect(pasted.value).toBe('4930 1234567');
    expect(toE164PhoneNumber(pasted.value, pasted.country)).toBe(germanNumber);

    const edited = applyPhoneInput(
      `${reopened.national.slice(0, -1)}8`,
      reopened.country,
      reopened.national
    );
    expect(toE164PhoneNumber(edited.value, edited.country)).toBe(
      ['+', '49', '49', '30', '1234568'].join('')
    );
  });

  it('preserves international numbers typed one key at a time after stripping the prefix', () => {
    const typeKeys = (
      sequence: string,
      initialCountry: 'US' | 'GB'
    ): { country: string; value: string; e164: string | undefined } => {
      let country = initialCountry as ReturnType<
        typeof applyPhoneInput
      >['country'];
      let value = '';
      for (const ch of sequence) {
        const next = applyPhoneInput(`${value}${ch}`, country, value);
        country = next.country;
        value = next.value;
      }
      return { country, value, e164: toE164PhoneNumber(value, country) };
    };

    const germanNumber = ['+', '49', '49', '30', '1234567'].join('');
    expect(typeKeys(germanNumber, 'US')).toEqual({
      country: 'DE',
      value: '4930 1234567',
      e164: germanNumber,
    });
    expect(typeKeys(`00${germanNumber.slice(1)}`, 'US')).toEqual({
      country: 'DE',
      value: '4930 1234567',
      e164: germanNumber,
    });

    expect(typeKeys('+14155550199', 'GB')).toEqual({
      country: 'US',
      value: '(415) 555-0199',
      e164: '+14155550199',
    });
    expect(typeKeys('+14155550199', 'US')).toEqual({
      country: 'US',
      value: '(415) 555-0199',
      e164: '+14155550199',
    });
  });

  it('reformats existing national digits when switching country', () => {
    expect(reformatPhoneForCountry('415 555 0199', 'US')).toBe(
      '(415) 555-0199'
    );
    expect(reformatPhoneForCountry('(415) 555-0199', 'GB')).toBe('4155550199');
  });

  it('preserves trunk-free area codes that begin with the country trunk prefix', () => {
    const ru843 = ['+', '7', '843', '2345678'].join('');
    const ru843Spaced = ['+', '7', ' 843 ', '234-56-78'].join('');
    const ru831 = ['+', '7', '831', '2345678'].join('');
    const ru846 = ['+', '7', '846', '2345678'].join('');

    expect(parseExistingPhone(ru843, 'US')).toEqual({
      country: 'RU',
      national: '843 234 56 78',
    });
    expect(toE164PhoneNumber('843 234 56 78', 'RU')).toBe(ru843);

    expect(applyPhoneInput(ru843Spaced, 'US')).toEqual({
      country: 'RU',
      value: '843 234 56 78',
      switchedCountry: true,
      strippedPrefix: true,
    });

    expect(applyPhoneInput('8432345678', 'RU')).toEqual({
      country: 'RU',
      value: '843 234 56 78',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(parseExistingPhone(ru831, 'US')).toEqual({
      country: 'RU',
      national: '831 234 56 78',
    });
    expect(parseExistingPhone(ru846, 'US')).toEqual({
      country: 'RU',
      national: '846 234 56 78',
    });

    // Belarus (+375, trunk 8/80) also has national numbers starting with 80.
    const belarus = ['+', '375', '801', '5550178'].join('');
    const belarusFormatted = ['801', '555', '0178'].join(' ');
    expect(parseExistingPhone(belarus, 'US')).toEqual({
      country: 'BY',
      national: belarusFormatted,
    });
    expect(toE164PhoneNumber(belarusFormatted, 'BY')).toBe(belarus);

    // Explicit national trunk prefix (11 digits under RU) still formats with trunk 8.
    const ruWithTrunk = ['8', '(843)', '234-56-78'].join(' ');
    expect(applyPhoneInput('88432345678', 'RU')).toEqual({
      country: 'RU',
      value: ruWithTrunk,
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(toE164PhoneNumber(ruWithTrunk, 'RU')).toBe(ru843);

    // Controls: normal Russian number (no trunk collision) and US number.
    const normalRu = ['+', '7', '916', '1234567'].join('');
    expect(parseExistingPhone(normalRu, 'US')).toEqual({
      country: 'RU',
      national: '916 123-45-67',
    });
    expect(applyPhoneInput('9161234567', 'RU')).toEqual({
      country: 'RU',
      value: '916 123-45-67',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(toE164PhoneNumber('916 123-45-67', 'RU')).toBe(normalRu);

    const usControl = ['+', '1', '415', '5550199'].join('');
    expect(parseExistingPhone(usControl, 'GB')).toEqual({
      country: 'US',
      national: '(415) 555-0199',
    });
    expect(applyPhoneInput('14155550199', 'US')).toEqual({
      country: 'US',
      value: '1 (415) 555-0199',
      switchedCountry: false,
      strippedPrefix: false,
    });
    expect(toE164PhoneNumber('1 (415) 555-0199', 'US')).toBe(usControl);
  });
});

describe('formatPhoneForDisplay', () => {
  it('formats US and international E.164 numbers consistently for read-only display', () => {
    const ru843 = ['+', '7', '843', '2345678'].join('');
    const ruNormal = ['+', '7', '916', '1234567'].join('');
    const kz701 = ['+', '7', '701', '2345678'].join('');
    const by801 = ['+', '375', '801', '5550178'].join('');
    const gbMobile = ['+', '44', '7400', '123456'].join('');
    const gbLondon = ['+', '44', '20', '79460958'].join('');
    const deBerlin = ['+', '49', '30', '1234567'].join('');
    const itLandline = ['+', '39', '06', '12345678'].join('');
    const nonGeo = ['+', '800', '12345678'].join('');

    expect(formatPhoneForDisplay('+14155550199', '+1 415-555-0199')).toBe(
      ['+1', '415', '555', '0199'].join(' ')
    );
    expect(formatPhoneForDisplay(ru843, ru843)).toBe(
      ['+7', '843', '234', '56', '78'].join(' ')
    );
    expect(formatPhoneForDisplay(ruNormal, ruNormal)).toBe(
      ['+7', '916', '123', '45', '67'].join(' ')
    );
    expect(formatPhoneForDisplay(kz701, kz701)).toBe(
      ['+7', '701', '234', '5678'].join(' ')
    );
    expect(formatPhoneForDisplay(by801, by801)).toBe(
      ['+375', '801', '555', '0178'].join(' ')
    );
    expect(formatPhoneForDisplay(gbMobile, gbMobile)).toBe(
      ['+44', '7400', '123456'].join(' ')
    );
    expect(formatPhoneForDisplay(gbLondon, gbLondon)).toBe(
      ['+44', '20', '7946', '0958'].join(' ')
    );
    expect(formatPhoneForDisplay(deBerlin, deBerlin)).toBe(
      ['+49', '30', '1234567'].join(' ')
    );
    expect(formatPhoneForDisplay(itLandline, itLandline)).toBe(
      ['+39', '06', '1234', '5678'].join(' ')
    );
    expect(formatPhoneForDisplay(nonGeo, nonGeo)).toBe(
      ['+800', '1234', '5678'].join(' ')
    );
  });

  it('falls back to the provided label or raw value when no country rule matches or digits would change', () => {
    const unknown = ['+', '999', '1234567'].join('');
    const strayTrunk = ['+', '44', '0', '7400', '123456'].join('');
    expect(formatPhoneForDisplay(unknown, unknown)).toBe(unknown);
    expect(formatPhoneForDisplay(unknown)).toBe(unknown);
    expect(formatPhoneForDisplay(strayTrunk, strayTrunk)).toBe(strayTrunk);
    expect(formatPhoneForDisplay('', '+1 202-555-0143')).toBe(
      '+1 202-555-0143'
    );
    expect(formatPhoneForDisplay('')).toBe('');
  });
});

describe('caretPositionAfterFormat', () => {
  it('tracks caret position across inserted formatting characters', () => {
    expect(caretPositionAfterFormat('415', 3, '(415)')).toBe(5);
    expect(caretPositionAfterFormat('4155', 4, '(415) 5')).toBe(7);
    expect(
      caretPositionAfterFormat('(415) 555-0199', 4, '(415) 555-0199')
    ).toBe(4);
    expect(caretPositionAfterFormat('415', 0, '(415)')).toBe(0);
  });
});
