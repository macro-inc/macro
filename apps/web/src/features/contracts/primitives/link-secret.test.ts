import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it } from 'vitest';
import { createLinkSecret, linkSecretOf } from './link-secret';

const SECRET = 'a3'.repeat(32);

describe('linkSecretOf', () => {
  it('reads the secret of a web link, where the fragment is the secret', () => {
    expect(linkSecretOf(`#${SECRET}`)).toBe(SECRET);
  });

  it('reads the secret of an app link, where the route comes first', () => {
    // The desktop and mobile apps route by fragment: `#/sign#<secret>`.
    expect(linkSecretOf(`#/sign#${SECRET}`)).toBe(SECRET);
  });

  it('finds no secret in a route alone, or in nothing', () => {
    expect(linkSecretOf('#/sign')).toBe('');
    expect(linkSecretOf('#/sign#')).toBe('');
    expect(linkSecretOf('#')).toBe('');
    expect(linkSecretOf('')).toBe('');
  });
});

describe('createLinkSecret', () => {
  afterEach(() => {
    window.location.hash = '';
  });

  it('follows the address as another link is opened in the same window', () => {
    window.location.hash = `#${SECRET}`;
    createRoot((dispose) => {
      const secret = createLinkSecret();
      expect(secret()).toBe(SECRET);

      const other = 'b4'.repeat(32);
      window.location.hash = `#/sign#${other}`;
      window.dispatchEvent(new Event('hashchange'));
      expect(secret()).toBe(other);
      dispose();
    });
  });
});
