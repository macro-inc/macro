import { SERVER_HOSTS, staticFileIdEndpoint } from '@core/constant/servers';
import { isImageProxyUrl } from '@core/util/imageProxy';
import { describe, expect, it } from 'vitest';
import { companyLogoSrc } from './company-logo-src';

describe('companyLogoSrc', () => {
  it('loads a website logo through the authenticated image proxy, never the unfurl proxy', () => {
    const src = companyLogoSrc({ iconUrl: 'https://example.com/favicon.png' });
    expect(src && isImageProxyUrl(src)).toBe(true);
    expect(src?.startsWith(SERVER_HOSTS['unfurl-service'])).toBe(false);
  });

  it('loads a custom logo straight from static files', () => {
    const src = companyLogoSrc({
      customLogoFileId: 'logo-file',
      iconUrl: 'https://example.com/favicon.png',
    });
    expect(src).toBe(staticFileIdEndpoint('logo-file'));
    expect(src && isImageProxyUrl(src)).toBe(false);
  });

  it('shows no image for a missing or non-web website logo', () => {
    expect(companyLogoSrc({})).toBeUndefined();
    expect(
      companyLogoSrc({ iconUrl: 'data:image/png;base64,AAAA' })
    ).toBeUndefined();
  });
});
