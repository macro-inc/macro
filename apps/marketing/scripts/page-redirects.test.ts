// @vitest-environment node
import fs from 'node:fs';
import { URL } from 'node:url';
import vm from 'node:vm';
import { describe, expect, it } from 'vitest';
import { compactEdgeRedirects } from '../../../infra/stacks/website/edge-redirects';
import downloadRedirects from '../seo/download-redirects.json';
import redirects from '../seo/page-redirects.json';

const source = fs
  .readFileSync(
    new URL(
      '../../../infra/stacks/website/wwwRedirect/handler.js',
      import.meta.url
    ),
    'utf8'
  )
  .replace('__DOWNLOAD_REDIRECTS__', JSON.stringify(downloadRedirects))
  .replace(
    '__PAGE_REDIRECTS__',
    JSON.stringify(compactEdgeRedirects(redirects))
  );
const handler = vm.runInNewContext(`${source}; handler`);

describe('consolidated website redirects', () => {
  it('fits CloudFront’s function size limit', () => {
    expect(Buffer.byteLength(source)).toBeLessThan(10_000);
  });
  it('redirects all retired paths directly and preserves repeated query values', () => {
    for (const [from, to] of Object.entries(redirects)) {
      expect(redirects).not.toHaveProperty(to);
      const variants = from.endsWith('.md')
        ? [from]
        : [from, `${from}/`, `${from}/index.html`];
      for (const uri of variants) {
        const response = handler({
          request: {
            uri,
            headers: { host: { value: 'www.macro.com' } },
            cookies: {},
            querystring: {
              tag: { multiValue: [{ value: 'a' }, { value: 'b%20c' }] },
            },
          },
        });
        expect(response.statusCode).toBe(308);
        expect(response.headers.location.value).toBe(
          `https://macro.com${to}?tag=a&tag=b%20c`
        );
      }
    }
  });
  it('leaves active pages on their existing index rewrite path', () => {
    const response = handler({
      request: {
        uri: '/tasks',
        headers: { host: { value: 'macro.com' } },
        cookies: {},
        querystring: {},
      },
    });
    expect(response.uri).toBe('/tasks/index.html');
  });
  it('sends installer links to the fixed-name assets on desktop-stable', () => {
    expect(Object.keys(downloadRedirects).sort()).toEqual([
      '/download/linux',
      '/download/mac',
      '/download/mac-intel',
    ]);
    for (const [from, to] of Object.entries(downloadRedirects)) {
      expect(to).toMatch(
        /^https:\/\/github\.com\/macro-inc\/macro\/releases\/download\/desktop-stable\/Macro-[\w.-]+$/
      );
      for (const host of ['macro.com', 'www.macro.com']) {
        for (const uri of [from, `${from}/`]) {
          const response = handler({
            request: {
              uri,
              headers: { host: { value: host } },
              cookies: {},
              querystring: { ref: { value: 'home' } },
            },
          });
          // Temporary, so browsers and caches never pin a moved target.
          expect(response.statusCode).toBe(302);
          expect(response.headers.location.value).toBe(to);
          expect(response.headers['cache-control'].value).toBe('no-store');
        }
      }
    }
  });
  it('keeps the download page itself on its index rewrite path', () => {
    const response = handler({
      request: {
        uri: '/download',
        headers: { host: { value: 'macro.com' } },
        cookies: {},
        querystring: {},
      },
    });
    expect(response.uri).toBe('/download/index.html');
  });
});
