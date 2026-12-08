import { describe, expect, it } from 'vitest';
import {
  captureConnectorCallback,
  parseConnectorCallback,
  takeCapturedCallback,
} from './connector-callback';

const page = 'https://app.example/app/connectors/callback';

function bar(href: string) {
  const replaced: string[] = [];
  return {
    replaced,
    location: { href },
    history: {
      state: null,
      replaceState: (_state: unknown, _unused: string, url?: string | URL) => {
        replaced.push(String(url));
      },
    },
  };
}

describe('connector callback', () => {
  it('reads a code or an error, never both', () => {
    expect(
      parseConnectorCallback(new URL(`${page}?code=c&state=s&iss=i`))
    ).toEqual({ state: 's', code: 'c', iss: 'i', error: undefined });
    expect(
      parseConnectorCallback(new URL(`${page}?error=access_denied&state=s`))
    ).toEqual({
      state: 's',
      error: 'access_denied',
      code: undefined,
      iss: undefined,
    });
    expect(
      parseConnectorCallback(new URL(`${page}?code=c&error=e&state=s`))
    ).toBeUndefined();
    expect(parseConnectorCallback(new URL(`${page}?code=c`))).toBeUndefined();
  });

  it('takes the bearer values out of the address bar, once', () => {
    const address = bar(`${page}?code=c&state=s&iss=i&keep=1`);
    expect(captureConnectorCallback(address)).toMatchObject({ code: 'c' });
    expect(address.replaced).toEqual([`${page}?keep=1`]);
    expect(takeCapturedCallback()).toMatchObject({ state: 's' });
    expect(takeCapturedCallback()).toBeUndefined();
  });

  it('leaves every other page alone', () => {
    const address = bar('https://app.example/app/settings?code=c&state=s');
    expect(captureConnectorCallback(address)).toBeUndefined();
    expect(address.replaced).toEqual([]);
  });
});
