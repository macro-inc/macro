import { describe, expect, it } from 'vitest';
import { timezoneOptions } from './timezone-options';
import { searchTimeZones } from './timezone-search';

const options = timezoneOptions(undefined, 'en-US');
const search = (
  query: string,
  { current, device = 'UTC' }: { current?: string; device?: string } = {}
) =>
  searchTimeZones(options, query, { current, device, locale: 'en-US' }).map(
    (option) => option.value
  );
const kolkata = ['Asia/Calcutta', 'Asia/Kolkata'];

describe('searchTimeZones', () => {
  it('puts the main zone of an abbreviation first', () => {
    expect(search('est')[0]).toBe('America/New_York');
    expect(search('PST')[0]).toBe('America/Los_Angeles');
    expect(search('pt')[0]).toBe('America/Los_Angeles');
    expect(search('cst')[0]).toBe('America/Chicago');
  });

  it('reads abbreviations other English locales use', () => {
    const ist = search('ist');
    expect(kolkata).toContain(ist[0]);
    expect(ist.indexOf('Europe/Istanbul')).toBeLessThan(
      ist.indexOf('Asia/Ashgabat')
    );
    expect(search('cet')[0]).toBe('Europe/Paris');
    expect(search('aest')[0]).toBe('Australia/Sydney');
    expect(search('bst')[0]).toBe('Europe/London');
  });

  it("gives zones without daylight saving their main zone's abbreviation", () => {
    expect(search('aest')).toContain('Australia/Brisbane');
    const british = timezoneOptions(undefined, 'en-GB');
    const mst = searchTimeZones(british, 'mst', {
      device: 'UTC',
      locale: 'en-GB',
    }).map((option) => option.value);
    expect(mst).toEqual(
      expect.arrayContaining(['America/Denver', 'America/Phoenix'])
    );
  });

  it('treats a zone listed under its newer name as the main zone', () => {
    const listed = [
      { value: 'Europe/Istanbul', label: 'Europe/Istanbul' },
      { value: 'Asia/Kolkata', label: 'Asia/Kolkata' },
    ];
    const ist = searchTimeZones(listed, 'ist', {
      device: 'UTC',
      locale: 'en-US',
    });
    expect(ist.map((option) => option.value)).toEqual([
      'Asia/Kolkata',
      'Europe/Istanbul',
    ]);
  });

  it('ranks a city starting with the search before a name containing it', () => {
    const tok = search('tok');
    expect(tok[0]).toBe('Asia/Tokyo');
    expect(tok).toContain('Antarctica/Vostok');
  });

  it('matches common names by their start', () => {
    const eastern = search('eastern');
    expect(eastern[0]).toBe('America/New_York');
    expect(search('eastern time')[0]).toBe('America/New_York');
    expect(search('pacific time')[0]).toBe('America/Los_Angeles');
    expect(search('central european time')[0]).toBe('Europe/Paris');
    expect(search('japan time')[0]).toBe('Asia/Tokyo');
    expect(search('new york time')).toEqual(['America/New_York']);
    expect(eastern).toEqual(
      expect.arrayContaining(['Europe/Bucharest', 'Australia/Sydney'])
    );
    expect(search('central')[0]).toBe('America/Chicago');
    expect(kolkata).toContain(search('india')[0]);
    expect(search('eastern', { device: 'Australia/Sydney' })[0]).toBe(
      'Australia/Sydney'
    );
  });

  it('matches an offset by the one each row shows', () => {
    for (const offset of ['GMT+2', 'GMT-4', 'GMT+10']) {
      const first = options.find(
        (option) => option.value === search(offset)[0]
      );
      expect(first?.shortName).toBe(offset);
    }
    expect(search('GMT−5')).toEqual(search('gmt-5'));
  });

  it('ignores accents, case, hyphens and extra spaces', () => {
    expect(search('são paulo')).toEqual(['America/Sao_Paulo']);
    expect(search(' Bogotá ')).toEqual(['America/Bogota']);
    expect(search('new   york')).toEqual(['America/New_York']);
    expect(search('port au prince')).toEqual(['America/Port-au-Prince']);
    expect(search('port-')).toContain('America/Port-au-Prince');
  });

  it('leads a shared abbreviation with the name most matches carry', () => {
    const gmt = search('gmt');
    expect(gmt.indexOf('Atlantic/Reykjavik')).toBeLessThan(
      gmt.indexOf('Atlantic/Canary')
    );
  });

  it('puts the current zone, then the device zone, first within a tier', () => {
    expect(search('est', { current: 'America/Detroit' })[0]).toBe(
      'America/Detroit'
    );
    expect(search('est', { device: 'America/Toronto' })[0]).toBe(
      'America/Toronto'
    );
    expect(
      search('est', {
        current: 'America/Detroit',
        device: 'America/Toronto',
      })[0]
    ).toBe('America/Detroit');
    expect(search('tok', { current: 'Antarctica/Vostok' })[0]).toBe(
      'Asia/Tokyo'
    );
  });

  it('answers to English abbreviations in other languages', () => {
    const german = timezoneOptions(undefined, 'de-DE');
    const first = (query: string) =>
      searchTimeZones(german, query, { device: 'UTC', locale: 'de-DE' })[0]
        ?.value;
    expect(first('est')).toBe('America/New_York');
    expect(first('são paulo')).toBe('America/Sao_Paulo');
  });

  it('keeps every option in order for an empty search', () => {
    expect(search('  ')).toEqual(options.map((option) => option.value));
  });

  it('matches a zone the runtime does not know by its name', () => {
    const retired = [
      { value: 'Mars/Olympus_Mons', label: 'Mars/Olympus Mons' },
    ];
    expect(
      searchTimeZones(retired, 'olympus', { locale: 'en-US' }).map(
        (option) => option.value
      )
    ).toEqual(['Mars/Olympus_Mons']);
  });
});
