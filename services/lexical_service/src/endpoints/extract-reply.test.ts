import '../polyfills/prism';
import { describe, expect, it } from 'bun:test';
import { fromHono } from 'chanfana';
import { Hono } from 'hono';
import { ExtractReplyEndpoint } from './extract-reply';
import { TranslationRegionsEndpoint } from './translation-regions';

const app = new Hono();
fromHono(app).post('/extract-reply', ExtractReplyEndpoint);
const request = (markdown: string) =>
  app.request('/extract-reply', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ markdown }),
  });
const target = {
  targetMessageId: 'message',
  targetThreadId: 'thread',
  displayText: 'hello',
  senderId: 'user',
};

describe('extract reply', () => {
  it.each([
    'channel',
    'document',
    'initiative',
    'crm_company',
    'crm_contact',
    'call',
  ])('returns the %s parent of a leading reply target', async (type) => {
    const parent = { type, id: 'parent-1' };
    const response = await request(
      `<m-reply-target>${JSON.stringify({ parent, ...target })}</m-reply-target>\n\nplease fix`
    );
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      reply: { parent, ...target },
    });
  });
  it('reads a channelId-only reply target as a channel parent', async () => {
    const response = await request(
      `<m-reply-target>${JSON.stringify({ channelId: 'channel', ...target })}</m-reply-target>\n\nplease fix`
    );
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({
      reply: { parent: { type: 'channel', id: 'channel' }, ...target },
    });
  });
  it('returns null for a blockquote', async () => {
    const response = await request('> quoted\n\nplease fix');
    expect(response.status).toBe(200);
    expect(await response.json()).toEqual({ reply: null });
  });
});

describe('email translation regions', () => {
  const regionsApp = new Hono();
  fromHono(regionsApp).post(
    '/email/translation-regions',
    TranslationRegionsEndpoint
  );
  const protect = async (
    html: string
  ): Promise<{ html: string; regions: string[] }> => {
    const response = await regionsApp.request('/email/translation-regions', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ html }),
    });
    expect(response.status).toBe(200);
    return response.json();
  };
  /** Each placeholder appears once, and putting the regions back restores `original`. */
  const expectRestores = (
    result: { html: string; regions: string[] },
    original: string
  ) => {
    result.regions.forEach((_, index) => {
      expect(result.html.split(`<x p="${index}"></x>`)).toHaveLength(2);
    });
    expect(result.html).not.toMatch(/<x p="\d+"\s*\/>/);
    expect(
      result.html.replace(
        /<x p="(\d+)"><\/x>/g,
        (_, index) => result.regions[Number(index)]!
      )
    ).toBe(original);
  };

  it('protects a Gmail signature and quote', async () => {
    const html =
      '<div dir="ltr">Hello there<br><div><br></div><span class="gmail_signature_prefix">-- </span><br><div dir="ltr" class="gmail_signature"><div>Ana</div></div></div><br><div class="gmail_quote"><div class="gmail_attr">On Mon, Bo wrote:</div><blockquote class="gmail_quote">Earlier</blockquote></div>';
    const result = await protect(html);
    expect(result.html).toBe(
      '<div dir="ltr">Hello there<br><div><br></div><x p="0"></x><x p="1"></x><x p="2"></x></div><br><x p="3"></x>'
    );
    expect(result.regions).toEqual([
      '<span class="gmail_signature_prefix">-- </span>',
      '<br>',
      '<div dir="ltr" class="gmail_signature"><div>Ana</div></div>',
      '<div class="gmail_quote"><div class="gmail_attr">On Mon, Bo wrote:</div><blockquote class="gmail_quote">Earlier</blockquote></div>',
    ]);
    expectRestores(result, html);
  });
  it('protects Outlook history from the reply header on, in a full document', async () => {
    const body =
      '<div>Thanks &amp; regards</div>\n<hr><div id="divRplyFwdMsg"><b>From:</b> Bo</div>\n<div>Old message</div>\n';
    const result = await protect(
      `<html><head><style>p{margin:0}</style></head><body>${body}</body></html>`
    );
    expect(result.html).toBe(
      '<div>Thanks &amp; regards</div>\n<hr><x p="0"></x><x p="1"></x><x p="2"></x><x p="3"></x>'
    );
    expect(result.regions).toEqual([
      '<div id="divRplyFwdMsg"><b>From:</b> Bo</div>',
      '\n',
      '<div>Old message</div>',
      '\n',
    ]);
    expectRestores(result, body);
  });
  it('protects everything from a -- delimiter on', async () => {
    const html = '<p>See you<br>--<br>Ana &lt;ana@example.com&gt;</p>';
    const result = await protect(html);
    expect(result.html).toBe(
      '<p>See you<br><x p="0"></x><x p="1"></x><x p="2"></x></p>'
    );
    expect(result.regions).toEqual([
      '--',
      '<br>',
      'Ana &lt;ana@example.com&gt;',
    ]);
    expectRestores(result, html);
  });
  it('does not read -- after other text as a delimiter', async () => {
    const html = '<p>a &amp; --</p><p>b &#160;--</p>';
    const result = await protect(html);
    expect(result).toEqual({ html, regions: [] });
  });
  it('protects a hidden preheader and inert markup', async () => {
    const html =
      '<div style="display:none;max-height:0">Preview text</div><style>p{}</style><p>Visible</p><span aria-hidden="true">x</span>';
    const result = await protect(html);
    expect(result.html).toBe(
      '<x p="0"></x><x p="1"></x><p>Visible</p><x p="2"></x>'
    );
    expectRestores(result, html);
  });
  it('keeps a hidden table row in place and ignores a body tag in text', async () => {
    const html =
      '<table><tbody>\n<tr style="display:none"><td>Preview</td></tr>\n<tr><td title="a <body> b">Visible</td></tr></tbody></table>';
    const result = await protect(html);
    expect(result.html).toBe(
      '<table><tbody>\n<tr x-p="0"></tr>\n<tr><td title="a <body> b">Visible</td></tr></tbody></table>'
    );
    expect(result.regions).toEqual([
      '<tr style="display:none"><td>Preview</td></tr>',
    ]);
  });
  it('round-trips a message with nothing protected', async () => {
    const html =
      '<div dir="ltr">Hi, it\'s "done".<br><blockquote>Not a quote</blockquote>\n<a href="https://example.com/a">link &amp; more</a></div>';
    expect(await protect(html)).toEqual({ html, regions: [] });
  });
});
