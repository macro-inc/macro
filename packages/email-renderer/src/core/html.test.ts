import { type DefaultTreeAdapterMap, parseFragment } from 'parse5';
import { describe, expect, it } from 'vitest';
import { prepareEmailBody, sanitizeEmailHtml } from './html';
import {
  type HtmlTree,
  outlookHistoryIndex,
  signatureDelimiterIndex,
} from './signature';

describe('prepareEmailBody in Node, without a DOM', () => {
  it('preserves inert editor metadata in outgoing HTML while stripping it from the reader', () => {
    const html =
      '<p data-lexical-indent="1"><a data-document-mention="true" data-document-id="document-1" data-document-name="Spec" data-block-name="md" href="https://example.com/spec" onclick="alert(1)">Spec</a><img data-scale="0.5" src="cid:part" onerror="alert(1)"></p>';
    const outgoing = sanitizeEmailHtml(html);
    expect(outgoing).toContain('data-lexical-indent="1"');
    expect(outgoing).toContain('data-document-mention="true"');
    expect(outgoing).toContain('data-document-id="document-1"');
    expect(outgoing).toContain('data-scale="0.5"');
    expect(outgoing).not.toMatch(/onclick|onerror/);
    const reader = prepareEmailBody({ html }).html;
    expect(reader).not.toMatch(/data-|onclick|onerror/);
    expect(reader).toContain('href="https://example.com/spec"');
    expect(reader).toContain('>Spec</a>');
  });
  it('drops encoded HTML metadata that could bypass scrubbing during editor import', () => {
    const html =
      '<div data-html-render="true" data-html="&quot;&lt;img src=x onerror=alert(1)&gt;&quot;">Safe fallback</div>';
    const outgoing = sanitizeEmailHtml(html);
    expect(outgoing).toContain('data-html-render="true"');
    expect(outgoing).not.toContain('data-html=');
    expect(outgoing).not.toContain('onerror');
    expect(outgoing).toContain('Safe fallback');
  });
  it('normalizes frameset documents to an empty inert body', () => {
    const html = '<frameset><frame src="https://example.com"></frameset>';
    expect(prepareEmailBody({ html })).toMatchObject({
      html: '',
      hasTable: false,
    });
    expect(sanitizeEmailHtml(html)).toBe('<head></head><body></body>');
  });
  it.each([
    ['body preparation', (html: string) => prepareEmailBody({ html }).html],
    ['HTML sanitization', sanitizeEmailHtml],
  ])(
    '%s handles deeply nested content without exposing removed markup',
    (_, render) => {
      const html =
        '<p>Before</p>' +
        '<div>left'.repeat(5000) +
        'Middle<img src="cid:part"><form><p>Hidden form</p></form><script>Hidden script</script>' +
        'right</div>'.repeat(5000) +
        '<p>After</p>';
      const result = render(html);
      expect(result.replace(/<[^>]*>/g, '')).toBe(
        'Before' +
          'left'.repeat(5000) +
          'Middle' +
          'right'.repeat(5000) +
          'After'
      );
      expect(result).toContain('<img src="cid:part">');
      expect(result).not.toMatch(/Hidden|<form|<script/);
    }
  );
  it('is deterministic and leaves inputs unchanged', () => {
    const input = Object.freeze({
      html: '<p>Hello<br><br></p><div class="gmail_signature">Signature</div>',
    });
    const first = prepareEmailBody(input);
    expect(first).toEqual(prepareEmailBody(input));
    expect(JSON.parse(JSON.stringify(first))).toEqual(first);
    expect(first.html).toBe('<p>Hello</p>');
    expect(first.hasHiddenContent).toBe(true);
    expect('document' in globalThis).toBe(false);
  });
  it('falls back to actual content while replyless HTML is unavailable', () => {
    expect(prepareEmailBody({ html: '<p>New message</p>' }).html).toBe(
      '<p>New message</p>'
    );
    expect(
      prepareEmailBody({ html: '<p>New message</p>', replylessHtml: '' }).html
    ).toBe('<p>New message</p>');
  });
  it('removes recognized quotes on fallback and restores the full body on request', () => {
    const input = {
      html: '<p>New</p><div class="macro_quote">Old</div><div class="macro-email-signature">Me</div>',
    };
    expect(prepareEmailBody(input)).toMatchObject({
      html: '<p>New</p>',
      hasHiddenContent: true,
    });
    expect(prepareEmailBody(input, { showQuotedContent: true }).html).toBe(
      input.html
    );
  });
  it('uses backend replyless content and detects differences with equal lengths', () => {
    const input = { html: '<p>Old</p>', replylessHtml: '<p>New</p>' };
    expect(prepareEmailBody(input)).toMatchObject({
      html: '<p>New</p>',
      hasHiddenContent: true,
    });
  });
  it('renders plaintext literally, including Markdown syntax and angle brackets', () => {
    const body = prepareEmailBody({
      text: '**Hello**\n<img src=x onerror=alert(1)> & goodbye',
    });
    expect(body.kind).toBe('text');
    expect(body.html).toContain(
      '**Hello**\n&lt;img src=x onerror=alert(1)&gt; &amp; goodbye'
    );
    expect(body.hasHiddenContent).toBe(false);
  });
  it('handles malformed HTML using the HTML parser and preserves tables', () => {
    expect(prepareEmailBody({ html: '<table><tr><td>A<td>B' })).toMatchObject({
      html: '<table><tbody><tr><td>A</td><td>B</td></tr></tbody></table>',
      hasTable: true,
    });
  });
  it('ignores a signature laid out as a table, shown or hidden', () => {
    const html =
      '<div>Thanks, see you Friday.</div><div class="gmail_signature"><table width="470" cellpadding="0"><tr><td><img src="cid:photo"></td><td><b>Alex Example</b><br>Acme</td><td><a href="https://example.com">example.com</a></td></tr></table></div>';
    expect(prepareEmailBody({ html }).hasTable).toBe(false);
    expect(
      prepareEmailBody({ html }, { showQuotedContent: true }).hasTable
    ).toBe(false);
    expect(
      prepareEmailBody({
        html: `<table><tr><td>Newsletter</td></tr></table>${html}`,
      }).hasTable
    ).toBe(true);
    // Every signature counts, including one that is the table itself.
    expect(
      prepareEmailBody({
        html: `${html}<table class="macro-email-signature"><tr><td>Sam</td></tr></table>`,
      }).hasTable
    ).toBe(false);
  });
  it.each([
    ['Outlook on the web', '<div id="Signature">'],
    ['Outlook mobile', '<div id="ms-outlook-mobile-signature">'],
    ['Apple Mail on iOS', '<div id="AppleMailSignature" dir="ltr">'],
    ['Thunderbird', '<div class="moz-signature">-- <br>'],
  ])('collapses a %s signature laid out as a table', (_client, open) => {
    const html = `<div>Thanks, see you Friday.</div>${open}<table cellpadding="0"><tr><td bgcolor="#ffffff"><img src="cid:logo" width="80"></td><td><b>Alex Example</b><br><a href="https://example.com">example.com</a></td></tr></table></div><p>Sent later</p>`;
    expect(prepareEmailBody({ html })).toEqual({
      html: '<div>Thanks, see you Friday.</div><p>Sent later</p>',
      kind: 'html',
      hasTable: false,
      hasHiddenContent: true,
    });
    expect(
      prepareEmailBody({ html }, { showQuotedContent: true }).hasTable
    ).toBe(false);
  });
  it.each([
    ['blockquote type="cite"', 'blockquote'],
    ['div class="macro_quote"', 'div'],
  ])(
    "collapses the sender's own signature, not one quoted in <%s>",
    (open, close) => {
      const quote = `<div class="moz-cite-prefix">On Monday, Sam wrote:</div><${open}>Hi<div class="moz-signature">-- <br>Sam</div></${close}>`;
      const html = `${quote}<p>Reply below</p><div class="moz-signature">-- <br>Alex</div>`;
      expect(prepareEmailBody({ html }, { showFullContent: true }).html).toBe(
        `${quote}<p>Reply below</p>`
      );
    }
  );
  it.each([
    '<div id="AppleMailSignature" dir="ltr">Sounds good, see you then.<br><br>Sent from my iPhone</div>',
    '<div id="AppleMailSignature" dir="ltr">Sounds good, see you then.<br><br>Sent from my iPhone</div><div dir="ltr"><br><blockquote type="cite">On Monday, Sam wrote:<br>Hi</blockquote></div>',
    '<div style="display:none">Preview</div><div id="AppleMailSignature" dir="ltr">Sounds good, see you then.<br><br>Sent from my iPhone</div>',
  ])('keeps a signature block that holds the whole message: %s', (html) => {
    expect(prepareEmailBody({ html })).toMatchObject({
      html,
      hasHiddenContent: false,
    });
  });
  it('ignores a signature Outlook quoted, without collapsing it', () => {
    const html =
      '<p>Sounds good.</p><div id="x_Signature"><table><tbody><tr><td>Alex Example</td></tr></tbody></table></div><p>Earlier reply</p>';
    expect(prepareEmailBody({ html })).toMatchObject({
      html,
      hasTable: false,
      hasHiddenContent: false,
    });
  });
  it.each([
    [
      'classic Outlook',
      '<div class="WordSection1"><p class="MsoNormal">Thanks, see you Friday.</p><p class="MsoNormal">&nbsp;</p><table class="MsoNormalTable" border="0" cellspacing="0" cellpadding="0" style="width:3.5in"><tr><td><p class="MsoNormal"><b>Alex Example</b></p></td></tr></table><p class="MsoNormal">&nbsp;</p></div>',
    ],
    [
      'Apple Mail on a Mac',
      '<body style="overflow-wrap: break-word;"><div>Thanks, see you Friday.</div><div><br></div><div><table width="360"><tr><td><b>Alex Example</b></td></tr></table></div><img src="cid:badge"></body>',
    ],
    [
      'a pasted signature card',
      '<div>Thanks, see you Friday.</div><div style="display:none">Preview</div><table style="border-collapse:collapse"><tr><td width="100%"><div style="max-width:500px">Alex Example</div></td></tr></table><table><tr><td>example.com</td></tr></table>',
    ],
    [
      'a responsive signature with a confidentiality notice',
      `<head><style>@media only screen and (max-width: 480px) { .sig td { display:block } } @media (max-device-width: 600px) { .sig { font-size:14px } }</style></head><body><p>Thanks, see you Friday.</p><table class="sig"><tr><td>Alex Example<br>Director, Example Co</td></tr><tr><td>${'This message is confidential and intended only for its recipient. '.repeat(9)}</td></tr></table></body>`,
    ],
  ])(
    'ignores a narrow table after all of the text, without collapsing it: %s',
    (_source, html) => {
      const body = prepareEmailBody({ html });
      expect(body.hasTable).toBe(false);
      expect(body.html).toContain('Alex Example');
      expect(body.hasHiddenContent).toBe(false);
    }
  );
  it.each([
    [
      'before any text',
      '<table><tr><td>Logo</td></tr></table><p>Monthly update</p>',
    ],
    [
      'followed by text',
      '<p>Monthly update</p><table><tr><td>Story</td></tr></table><p>Unsubscribe</p>',
    ],
    [
      'declared 100% wide',
      '<p>View in browser</p><table width="100%"><tr><td>Story</td></tr></table>',
    ],
    [
      'declared 600px wide',
      '<p>View in browser</p><table style="border:0; width: 600px !important"><tr><td>Story</td></tr></table>',
    ],
    [
      'declared 6.5in wide',
      '<p>View in browser</p><table style="min-width:6.5in"><tr><td>Story</td></tr></table>',
    ],
    [
      'declared 100vw wide',
      '<p>View in browser</p><table style="width:100vw"><tr><td>Story</td></tr></table>',
    ],
    [
      'capped at 600px',
      '<p>View in browser</p><table role="presentation" style="max-width:600px;margin:0 auto"><tr><td>Story</td></tr></table>',
    ],
    [
      'holding a 600px table',
      '<p>View in browser</p><table align="center"><tr><td><table width="600"><tr><td>Story</td></tr></table></td></tr></table>',
    ],
    [
      'holding a 600px cell',
      '<p>View online</p><table><tr><td width="600">Story</td></tr></table>',
    ],
    [
      'sized by the style sheet',
      '<head><style>table.container{width:580px}</style></head><body><p>View online</p><table class="container"><tr><td>Receipt</td></tr></table></body>',
    ],
    [
      'after only a hidden preheader',
      '<span class="preheader" style="display: none !important">Your receipt is ready</span><table><tr><td>Receipt</td></tr></table>',
    ],
    [
      'holding more text than a signature',
      `<p>See below.</p><table><tr><td>${'Item and price. '.repeat(60)}</td></tr></table>`,
    ],
    [
      'in a forwarded message',
      '<div dir="ltr">FYI<br><br><div class="gmail_quote">---------- Forwarded message ---------<br>From: Shop<br><br><table align="center"><tr><td bgcolor="#f4f4f4">Order total $10</td></tr></table></div></div>',
    ],
    [
      'followed by a later reply',
      '<p>Thanks.</p><table><tr><td>Alex Example</td></tr></table><div>On Monday, Sam wrote:</div>',
    ],
  ])('treats a table %s as layout', (_case, html) => {
    expect(prepareEmailBody({ html }).hasTable).toBe(true);
  });
  it('retains document styles and signatures according to explicit options', () => {
    const html =
      '<head><style>p { color: red }</style></head><body><p>A<br></p><span class="gmail_signature_prefix">--</span><div class="gmail_signature">Me</div></body>';
    expect(prepareEmailBody({ html })).toMatchObject({
      html: '<style>p{color:red}</style>\n<p>A</p>',
      hasHiddenContent: true,
    });
    expect(
      prepareEmailBody({ html }, { showQuotedContent: true }).html
    ).toContain('<div class="gmail_signature">Me</div>');
  });
  it.each(['<p>A<br><br></p>  ', '<div><p>A</p><div><br></div></div>'])(
    'trims trailing breaks and empty wrappers: %s',
    (html) => {
      const body = prepareEmailBody({ html });
      expect(body.html).not.toContain('<br>');
      expect(body.html).toContain('A');
    }
  );
  it('keeps trailing images and meaningful text', () => {
    expect(
      prepareEmailBody({ html: '<p>A</p><img src="cid:a">' }).html
    ).toContain('<img');
    expect(prepareEmailBody({ html: '<p>A<br>B</p>' }).html).toContain(
      'A<br>B'
    );
  });
  it('trims trailing breaks through empty styles without discarding meaningful styles', () => {
    const body = prepareEmailBody({
      html: '<p>Hello<br><br><br></p><style></style>',
    });
    expect(body.html).toBe('<p>Hello</p>');
    expect(
      prepareEmailBody({ html: '<p>Hello</p><style>p{color:red}</style>' }).html
    ).toContain('<style>p{color:red}</style>');
  });
  it.each(['\u00a0', '\u000b'])(
    'does not mistake a class containing %j for a signature or quote',
    (separator) => {
      const body = prepareEmailBody({
        html: `<p class="gmail_signature${separator}main">Message body</p><div class="macro_quote${separator}main">More content</div>`,
      });
      expect(body.html).toContain('Message body');
      expect(body.html).toContain('More content');
      expect(body.hasHiddenContent).toBe(false);
    }
  );
});

describe('content and resource policy', () => {
  it('preserves spaces in mailto parameters and HTTP image paths', () => {
    const result = sanitizeEmailHtml(
      '<a href="mailto:a@example.com?subject=Hello World&amp;body=See you soon">Mail</a><img src="https://example.com/my image.png"><p style="background:url(\'https://example.com/my image.png\')">X</p>'
    );
    expect(result).toContain('subject=Hello World&amp;body=See you soon');
    expect(result).toContain('src="https://example.com/my image.png"');
    expect(result).not.toContain('myimage.png');
    const proxied = prepareEmailBody(
      { html: '<img src="https://example.com/my image.png">' },
      { images: { remote: 'allow', proxyUrl: 'https://proxy.test' } }
    );
    expect(proxied.html).toContain('my%20image.png');
  });
  it('recognizes CSS escapes in host selectors and image-set functions', () => {
    const result = sanitizeEmailHtml(
      '<style>:h\\6fst{color:red}p{background:i\\6d age-set("https://evil.test/a" 1x)}</style>',
      { remote: 'block' }
    );
    expect(result).not.toContain('color:red');
    expect(result).not.toContain('evil.test');
  });
  it('rejects escaped URL functions the CSS parser cannot normalize as URL nodes', () => {
    const html =
      '<style>p{background:u\\72l("https://evil.test/a")}</style><p style="background:u\\72l(\'https://evil.test/b\')">Text</p>';
    expect(
      prepareEmailBody({ html }, { images: { remote: 'block' } }).html
    ).not.toContain('evil.test');
    expect(
      prepareEmailBody(
        { html },
        { images: { remote: 'allow', proxyUrl: 'https://proxy.test' } }
      ).html
    ).not.toContain('evil.test');
  });
  it('normalizes source schemes for CID and native HTTPS adapters', () => {
    expect(
      sanitizeEmailHtml('<img src="CID:part"><img src="HTTPS://example.com/a">')
    ).toContain('src="cid:part"');
    expect(sanitizeEmailHtml('<img src="HTTPS://example.com/a">')).toContain(
      'src="https://example.com/a"'
    );
  });
  it.each([
    '<img src="https://example.com/x" onerror="alert(1)">',
    '<script>alert(1)</script><iframe src="https://example.com"></iframe>',
    '<svg><a href="javascript:alert(1)">x</a></svg><math><mi>x</mi></math>',
    '<a href="java&#10;script:alert(1)" ping="https://example.com">x</a>',
    '<form action="https://example.com"><input autofocus><button>send</button></form>',
    '<template><img src=x onerror="alert(1)"></template>',
  ])('removes active markup before insertion: %s', (html) => {
    const result = sanitizeEmailHtml('<p>Safe content</p>' + html);
    expect(result).toContain('<p>Safe content</p>');
    expect(result).not.toMatch(
      /onerror|alert\(|<script|<iframe|<svg|<math|<form|<input|<template|ping=/
    );
  });
  it('preserves relative and CID links but forbids data navigation', () => {
    const result = sanitizeEmailHtml(
      '<a href="mailto:a@example.com">mail</a><a href="https://example.com">web</a><a href="data:image/png;base64,AAAA">data</a><a href="/document">relative</a><a href="cid:part">part</a>'
    );
    expect(result).toContain('href="mailto:a@example.com"');
    expect(result).toContain('href="https://example.com"');
    expect(result).not.toContain('href="data:');
    expect(result).toContain('href="/document"');
    expect(result).toContain('href="cid:part"');
  });
  it('blocks every automatic remote resource path, including styles and source sets', () => {
    const result = prepareEmailBody(
      {
        html: '<style>@import "https://evil.test/a";@font-face{font-family:x;src:url(https://evil.test/font)}p{background:url(https://evil.test/a)}b{background:image-set("https://evil.test/b" 1x)}</style><p style="background: url(https://evil.test/c)">Text</p><img src="https://evil.test/d" srcset="https://evil.test/e 2x"><table background="https://evil.test/f"><tr><td>x</td></tr></table>',
      },
      { images: { remote: 'block' } }
    );
    expect(result.html).not.toContain('evil.test');
    expect(result.html).not.toContain('srcset');
    expect(result.html).toContain('Text');
  });
  it('proxies img sources while retaining direct background URLs for native compatibility', () => {
    const result = prepareEmailBody(
      {
        html: '<style>p{background:url(https://example.com/rule)}</style><img src="https://example.com/a"><p style="background:url(https://example.com/b)">X</p><table background="https://example.com/table"><tr><td>X</td></tr></table>',
      },
      { images: { remote: 'allow', proxyUrl: 'https://proxy.test/image' } }
    );
    expect(result.html).toContain(
      'https://proxy.test/image?url=https%3A%2F%2Fexample.com%2Fa'
    );
    expect(result.html).toContain('url(https://example.com/b)');
    expect(result.html).toContain('url(https://example.com/rule)');
    expect(result.html).toContain('background="https://example.com/table"');
    expect(result.html.match(/proxy\.test/g)).toHaveLength(1);
  });
  it('drops hidden image prefixes before proxying and in quoted HTML', () => {
    const html =
      '<p>Hi</p><img src="HTTPS://mail.test/opens/abc" width="1"><img src="https://mail.test/logo.png">';
    const hiddenUrlPrefixes = ['https://mail.test/opens/'];
    const direct = prepareEmailBody(
      { html },
      { images: { remote: 'allow', hiddenUrlPrefixes } }
    ).html;
    expect(direct).not.toContain('/opens/');
    expect(direct).toContain('src="https://mail.test/logo.png"');
    const proxied = prepareEmailBody(
      { html },
      {
        images: {
          remote: 'allow',
          proxyUrl: 'https://proxy.test',
          hiddenUrlPrefixes,
        },
      }
    ).html;
    expect(proxied).not.toContain('opens');
    expect(proxied).toContain('logo.png');
    const quoted = sanitizeEmailHtml(html, {
      remote: 'allow',
      hiddenUrlPrefixes,
    });
    expect(quoted).not.toContain('/opens/');
    expect(quoted).toContain('<p>Hi</p>');
  });
  it('keeps CID and raster data images, excluding SVG data images', () => {
    const result = sanitizeEmailHtml(
      '<img src="cid:part"><img src="data:image/png;base64,AAAA"><img src="data:image/svg+xml;base64,AAAA">'
    );
    expect(result).toContain('src="cid:part"');
    expect(result).toContain('src="data:image/png;base64,AAAA"');
    expect(result).not.toContain('svg+xml');
  });
  it('preserves nested dark rules while stripping host selectors and unsafe CSS escapes', () => {
    const result = prepareEmailBody({
      html: '<style>@media screen{@media(prefers-color-scheme:dark){p{color:white}}p{color:red}}:host{position:fixed}p{background:url(javascript:alert)}p{color:blue}</style>',
    }).html;
    expect(result).not.toMatch(/:host|javascript/);
    expect(result).toContain('prefers-color-scheme');
    expect(result).toContain('color:red');
    expect(result).toContain('color:blue');
  });
  it("keeps the sender's color-scheme rules for the browser to apply", () => {
    const html =
      '<head><style>@media(prefers-color-scheme:dark){.head{color:red}}@media screen{@media(prefers-color-scheme:dark){.nested{color:green}}}</style></head><body><style>@media(prefers-color-scheme:dark){.body{color:blue}}</style><p>Hello</p></body>';
    const result = prepareEmailBody({ html }).html;
    expect(result).toContain('.head{color:red}');
    expect(result).toContain('.nested{color:green}');
    expect(result).toContain('.body{color:blue}');
    expect(sanitizeEmailHtml(html)).toContain('prefers-color-scheme');
  });
  it('preserves unrelated valid declarations when CSS contains a recoverable error', () => {
    const result = sanitizeEmailHtml(
      '<style>.preheader{display:none;color:red !;}.message{font-size:32px;padding:24px}</style><p style="padding:12px;color:red !;margin:8px">Hello</p>'
    );
    expect(result).toContain('.preheader{display:none}');
    expect(result).toContain('.message{font-size:32px;padding:24px}');
    expect(result).toContain('style="padding:12px;margin:8px"');
    expect(result).not.toContain('red !');
  });
  it('preserves native CSS variables and fallbacks under the normal reader policy', () => {
    const html =
      '<style>.message{--tone:red;color:var(--tone,var(--missing,blue));--picture:url(https://example.com/image);background:var(--picture,url(https://example.com/fallback))}</style><p class="message">Hello</p>';
    expect(sanitizeEmailHtml(html)).toContain(
      'color:var(--tone,var(--missing,blue))'
    );
    const body = prepareEmailBody({ html });
    expect(body.html).toContain('color:var(--tone,var(--missing,blue))');
    const blocked = prepareEmailBody(
      { html },
      { images: { remote: 'block' } }
    ).html;
    expect(blocked).not.toContain('example.com');
    expect(blocked).not.toContain('var(');
  });
  it('normalizes protocol-relative resources and keeps safe image-map links', () => {
    const html =
      '<a href="//example.com/open">Open</a><map name="offer"><area href="//example.com/accept" shape="rect" coords="0,0,20,20"></map><img src="//example.com/image" usemap="#offer">';
    const result = sanitizeEmailHtml(html);
    expect(result).toContain('href="https://example.com/open"');
    expect(result).toContain('<area href="https://example.com/accept"');
    expect(result).toContain('src="https://example.com/image"');
    expect(
      prepareEmailBody({ html }, { images: { remote: 'block' } }).html
    ).not.toContain('src=');
  });
  it('retains safe CSS grouping and namespace rules', () => {
    const html =
      '<style>@namespace h url(http://www.w3.org/1999/xhtml);@layer email{@scope (.message){h|p{font-size:32px;color:red}}}</style><div class="message"><p>Hello</p></div>';
    const result = prepareEmailBody({ html }).html;
    expect(result).toContain('@namespace h url(http://www.w3.org/1999/xhtml)');
    expect(result).toContain(
      '@layer email{@scope (.message){h|p{font-size:32px;color:red}}}'
    );
  });
  it('retains static image-set URLs under the allow policy and blocks indirect loads', () => {
    const html =
      '<p style="background:image-set(\'//example.com/a\' 1x,url(https://example.com/b) 2x)">A</p><p style="--source:\'https://example.com/indirect\';background:image-set(var(--source) 1x)">B</p>';
    expect(sanitizeEmailHtml(html)).toContain(
      'image-set(&quot;https://example.com/a&quot;1x,url(https://example.com/b)2x)'
    );
    const blocked = prepareEmailBody({ html }, { images: { remote: 'block' } });
    expect(blocked.html).not.toContain('background:');
  });
  it('never allows CSS strings to break out of a style element', () => {
    const result = sanitizeEmailHtml(
      '<style>p::after{content:"< /style>"}</style>'
    );
    expect(result).not.toContain('content:"<');
  });
});

describe('sibling-run exclusions', () => {
  type Node = DefaultTreeAdapterMap['node'];
  const tree: HtmlTree<Node> = {
    children: (node) => ('childNodes' in node ? node.childNodes : []),
    tag: (node) => ('tagName' in node ? node.tagName : undefined),
    text: (node) => ('value' in node ? node.value : undefined),
    attr: (node, name) =>
      'attrs' in node
        ? node.attrs.find((attr) => attr.name === name)?.value
        : undefined,
  };
  const root = (html: string) => parseFragment(html) as Node;

  it('finds a -- delimiter in an element or a text node', () => {
    expect(
      signatureDelimiterIndex(
        tree,
        root('<div>Hi</div><div>-- <br></div><div>Ana</div>')
      )
    ).toBe(1);
    const div = tree.children(root('<div>Thanks<br>--<br>Ana</div>'))[0];
    expect(signatureDelimiterIndex(tree, div)).toBe(2);
  });
  it('ignores dashes inside other text, deeper nodes and comments', () => {
    expect(
      signatureDelimiterIndex(
        tree,
        root('<p>a -- b</p><p>---</p><!-- -- --><div><p>x</p></div>')
      )
    ).toBe(-1);
  });
  it('finds the first Outlook reply header by id or class', () => {
    expect(
      outlookHistoryIndex(
        tree,
        root(
          '<p>Reply</p><hr><div id="divRplyFwdMsg">From:</div><div>Old</div>'
        )
      )
    ).toBe(2);
    expect(
      outlookHistoryIndex(
        tree,
        root('<p>Reply</p><div class="a OutlookMessageHeader">From:</div>')
      )
    ).toBe(1);
    expect(
      outlookHistoryIndex(tree, root('<div id="replyForwardMsg"></div>'))
    ).toBe(0);
    expect(
      outlookHistoryIndex(tree, root('<p>No history</p><hr><div>x</div>'))
    ).toBe(-1);
  });
});
