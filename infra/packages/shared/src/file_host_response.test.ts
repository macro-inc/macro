import { describe, expect, test } from 'bun:test';
import { FILE_HOST_RESPONSE_FUNCTION } from './file_host_response';

type Header = { value: string; multiValue?: { value: string }[] };
type Response = { statusCode: number; headers: Record<string, Header> };

const handler = new Function(
  `${FILE_HOST_RESPONSE_FUNCTION}; return handler;`
)() as (event: { response: Response }) => Response;

const SANDBOX = "default-src 'none'; style-src 'unsafe-inline'; sandbox";

function respond(headers: Record<string, string>, statusCode = 200) {
  const event: Response = { statusCode, headers: {} };
  for (const [name, value] of Object.entries(headers)) {
    event.headers[name] = { value };
  }
  const out = handler({ response: event }).headers;
  return {
    disposition: out['content-disposition']?.value,
    csp: out['content-security-policy']?.value,
    nosniff: out['x-content-type-options']?.value,
  };
}

const typed = (type: string, statusCode = 200) =>
  respond({ 'content-type': type }, statusCode);

describe('file host response function', () => {
  test('passive media and PDFs open in the browser, unsniffed', () => {
    for (const type of [
      'image/png',
      'IMAGE/JPEG',
      'image/webp; charset=binary',
      ' image/png\t',
      'video/mp4',
      'video/quicktime',
      'audio/mpeg',
      'application/pdf',
    ]) {
      expect(typed(type)).toEqual({
        disposition: undefined,
        csp: undefined,
        nosniff: 'nosniff',
      });
    }
  });

  test('a type a browser would run or render as a page downloads, sandboxed', () => {
    for (const type of [
      'image/svg+xml',
      'image/svg+xml; charset=utf-8',
      'IMAGE/SVG+XML',
      'text/html',
      'application/xhtml+xml',
      'text/xml',
      'application/xml',
      'application/vnd.mozilla.xul+xml',
      'text/javascript',
      'text/plain',
      'application/octet-stream',
      'multipart/x-mixed-replace; boundary=x',
      'video/mp4,text/html',
      'image/png;a=b,text/html',
      'video/',
      'video/mp4 text/html',
      'image/png ',
      '　image/png',
      'image/png\n',
      'video/K',
      '',
    ]) {
      expect(typed(type)).toEqual({
        disposition: 'attachment',
        csp: SANDBOX,
        nosniff: 'nosniff',
      });
    }
  });

  test('a file with no type downloads, sandboxed', () => {
    expect(respond({})).toEqual({
      disposition: 'attachment',
      csp: SANDBOX,
      nosniff: 'nosniff',
    });
  });

  test('a repeated content type is never trusted', () => {
    const response: Response = {
      statusCode: 200,
      headers: {
        'content-type': {
          value: 'image/png',
          multiValue: [{ value: 'image/png' }, { value: 'text/html' }],
        },
      },
    };
    const out = handler({ response }).headers;
    expect(out['content-disposition']?.value).toBe('attachment');
    expect(out['content-security-policy']?.value).toBe(SANDBOX);
  });

  test("a stored disposition keeps its filename but can't stay inline", () => {
    for (const [stored, served] of [
      ['inline; filename="a.svg"', 'attachment; filename="a.svg"'],
      ['INLINE;filename=a.svg', 'attachment;filename=a.svg'],
      ['attachment; filename="a.svg"', 'attachment; filename="a.svg"'],
      ['inline', 'attachment'],
      ['inline; filename="é.svg"', 'attachment'],
    ]) {
      expect(
        respond({
          'content-type': 'image/svg+xml',
          'content-disposition': stored,
        }).disposition
      ).toBe(served);
    }
  });

  test('an inline file keeps its stored disposition', () => {
    expect(
      respond({
        'content-type': 'image/png',
        'content-disposition': 'inline; filename="a.png"',
      }).disposition
    ).toBe('inline; filename="a.png"');
  });

  // CloudFront runs viewer-response functions only below 400; S3's own
  // error documents pass untouched. Should it ever run on one, it holds.
  test('an error status runs nothing but stays viewable', () => {
    for (const status of [403, 404, 500]) {
      expect(typed('application/xml', status)).toEqual({
        disposition: undefined,
        csp: SANDBOX,
        nosniff: 'nosniff',
      });
    }
  });

  test("redirects and 304s are left alone: a 304's headers replace the cached file's", () => {
    for (const status of [301, 304]) {
      expect(respond({}, status)).toEqual({
        disposition: undefined,
        csp: undefined,
        nosniff: undefined,
      });
    }
  });

  test('the function fits in a CloudFront Function', () => {
    expect(
      new TextEncoder().encode(FILE_HOST_RESPONSE_FUNCTION).length
    ).toBeLessThan(10 * 1024);
  });
});
