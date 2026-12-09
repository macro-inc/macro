// @vitest-environment jsdom

import { createScopeTranslation } from '@app/features/message-translation/primitives/create-scope-translation';
import { setEditorStateFromHtml } from '@core/component/LexicalMarkdown/utils/setEditorStateFromHtml';
import {
  EMAIL_SERVICE_EMBEDDED_HOSTS,
  staticFileReferenceEndpoint,
} from '@core/constant/servers';
import { $generateNodesFromDOM } from '@lexical/html';
import { ListItemNode } from '@lexical/list';
import { DocumentMentionNode, HtmlRenderNode } from '@macro-inc/lexical-core';
import { $getRoot, $nodesOfType, createEditor } from 'lexical';
import { ok } from 'neverthrow';
import { createRoot } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import { message } from '../../email-message/tests/messages';
import { decodeBase64Utf8 } from '../core/decode-base64';
import { createEmailEditor } from '../tests/editor';
import {
  prepareEmailBody,
  prepareEmailBodyFromHtml,
  registerToggleAppendedThread,
  TOGGLE_APPEND_EMAIL_THREAD_COMMAND,
} from './prepare-email-body';

const replyingTo = message('original', {
  from: { name: 'Ada Lovelace', email: 'ada@example.com' },
  to: [],
  cc: [],
  bcc: [],
  subject: 'Numbers',
  body_html_sanitized: null,
  body_text: 'original message text',
  internal_date_ts: '2026-08-01T12:00:00Z',
  attachments: [],
});

const inlineImageMessage = {
  ...replyingTo,
  body_html_sanitized:
    '<p>Chart</p><img src="cid:chart" alt="chart"><img src="cid:missing">',
  attachments: [
    {
      db_id: 'chart-attachment',
      content_id: '<chart>',
      sfs_id: 'chart-file',
      mime_type: 'image/png',
    },
  ],
};

function quotedImageSources(html: string) {
  const body = new DOMParser().parseFromString(html, 'text/html').body;
  return Array.from(body.querySelectorAll('.macro_quote img')).map((img) =>
    img.getAttribute('src')
  );
}

describe('prepareEmailBodyFromHtml', () => {
  it('preserves checked state through email export, sanitized draft import, and re-export', () => {
    const editor = createEmailEditor();
    setEditorStateFromHtml(
      editor,
      '<p>Agenda</p><ul __lexicalListType="check"><li aria-checked="true"><b>Done</b></li><li aria-checked="false">Todo</li></ul>'
    );
    const first = prepareEmailBody(editor)!;
    const saved = new DOMParser().parseFromString(
      decodeBase64Utf8(first.bodyHtml),
      'text/html'
    );
    expect(
      Array.from(saved.querySelectorAll('li')).map((item) => item.textContent)
    ).toEqual(['☑ Done', '☐ Todo']);
    expect(first.bodyText).toContain('☑ Done');
    expect(first.bodyText).toContain('☐ Todo');

    // The authored sanitizer strips ARIA but preserves data-* export markers.
    for (const item of saved.querySelectorAll('li')) {
      item.removeAttribute('aria-checked');
      item.removeAttribute('role');
    }
    setEditorStateFromHtml(editor, saved.body.innerHTML);
    editor.read(() => {
      expect(
        $nodesOfType(ListItemNode).map((item) => [
          item.getChecked(),
          item.getTextContent(),
        ])
      ).toEqual([
        [true, 'Done'],
        [false, 'Todo'],
      ]);
    });
    const second = prepareEmailBody(editor)!;
    const reopened = new DOMParser().parseFromString(
      decodeBase64Utf8(second.bodyHtml),
      'text/html'
    );
    expect(
      Array.from(reopened.querySelectorAll('li')).map(
        (item) => item.textContent
      )
    ).toEqual(['☑ Done', '☐ Todo']);
    expect(reopened.querySelectorAll('[data-email-checkbox]')).toHaveLength(2);
    expect(second.bodyText).toBe(first.bodyText);
  });

  it.each(['reply', 'forward'] as const)(
    'keeps quoted styles in %s HTML without leaking CSS into plain text',
    (replyType) => {
      const prepared = prepareEmailBodyFromHtml(
        '<p>Agenda</p><ul __lexicalListType="check"><li aria-checked="true">Done</li></ul>',
        {
          replyType,
          replyingTo: {
            ...replyingTo,
            body_html_sanitized:
              '<style>.message{color:red}</style><p class="message">Original text</p>',
          },
        }
      );
      expect(decodeBase64Utf8(prepared.bodyHtml)).toContain(
        '<style>.message{color:red}</style>'
      );
      expect(prepared.bodyText).toContain('Agenda');
      expect(prepared.bodyText).toContain('☑ Done');
      expect(prepared.bodyText).toContain('Original text');
      expect(prepared.bodyText).not.toContain('.message{color:red}');
    }
  );

  it.each([
    {
      list: '<ul __lexicalListType="check"><li aria-checked="true">Done</li><li aria-checked="false">Todo</li></ul>',
      text: '☑ Done\n☐ Todo',
    },
    {
      list: '<ul __lexicalListType="check"><li aria-checked="true">Parent<ul __lexicalListType="check"><li aria-checked="false">Child</li><li aria-checked="true">Sibling</li></ul></li><li aria-checked="false">Todo</li></ul>',
      text: '☑ Parent\n☐ Child\n☑ Sibling\n☐ Todo',
    },
    {
      list: '<ul __lexicalListType="check"><li aria-checked="true">Parent</li><li><ul __lexicalListType="check"><li aria-checked="false">Child</li></ul></li><li aria-checked="false">Todo</li></ul>',
      text: '☑ Parent\n☐ Child\n☐ Todo',
    },
  ])('separates checklist lines in plain text: $text', ({ list, text }) => {
    const prepared = prepareEmailBodyFromHtml(`<p>Agenda</p>${list}`);
    expect(prepared.bodyText).toBe(`Agenda\n${text}`);
  });

  it('does not count an export marker as authored content', () => {
    const prepared = prepareEmailBodyFromHtml(
      '<ul __lexicalListType="check"><li aria-checked="false"></li></ul>'
    );
    expect(prepared.hasWrittenContent).toBe(false);
    expect(prepared.bodyText).toBe('☐ ');
  });

  it.each([
    { body: '<p><br></p><h1>Agenda</h1>', written: true },
    { body: '<p><br></p><ul><li>First point</li></ul>', written: true },
    { body: '<p><img src="https://example.com/chart.png"></p>', written: true },
    { body: '<p><br></p>', written: false },
    {
      body: '<p><br></p><div class="macro_quote"><p>Shown quote</p></div>',
      written: false,
    },
    {
      body: '<p><br></p><span class="macro-watermark-node">-- Sent with Macro</span>',
      written: false,
    },
    {
      body: '<p><br></p><div><span class="macro-watermark-node">-- Sent with Macro</span></div>',
      written: false,
    },
  ])('finds written content in $body', ({ body, written }) => {
    expect(prepareEmailBodyFromHtml(body).hasWrittenContent).toBe(written);
  });
  it('does not count the quote it appends to a reply as written content', () => {
    const prepared = prepareEmailBodyFromHtml('<p><br></p>', {
      replyType: 'reply',
      replyingTo,
    });
    expect(prepared.hasWrittenContent).toBe(false);
  });
  it.each(['reply', 'forward'] as const)(
    'keeps quoted Macro document links re-importable as rich mentions in a %s',
    (replyType) => {
      const prepared = prepareEmailBodyFromHtml('<p>My reply</p>', {
        replyType,
        replyingTo: {
          ...replyingTo,
          body_html_sanitized:
            '<p>Read <a href="https://example.com/app/md/document-123" data-document-mention="true" data-document-id="document-123" data-document-name="Architecture" data-block-name="md">Architecture</a></p>',
        },
      });
      const dom = new DOMParser().parseFromString(
        decodeBase64Utf8(prepared.bodyHtml),
        'text/html'
      );
      const editor = createEditor({
        nodes: [DocumentMentionNode],
        onError(error) {
          throw error;
        },
      });
      editor.update(
        () => $getRoot().append(...$generateNodesFromDOM(editor, dom)),
        { discrete: true }
      );
      editor.read(() => {
        expect(
          $nodesOfType(DocumentMentionNode).map((node) => node.exportJSON())
        ).toMatchObject([
          {
            documentId: 'document-123',
            documentName: 'Architecture',
            blockName: 'md',
          },
        ]);
      });
    }
  );
  it.each(['reply', 'forward'] as const)(
    'preserves original theme rules and image-map links in an outgoing %s',
    (replyType) => {
      const prepared = prepareEmailBodyFromHtml('<p>My reply</p>', {
        replyType,
        replyingTo: {
          ...replyingTo,
          body_html_sanitized:
            '<style>@media(prefers-color-scheme:dark){.message{color:white}}.message{color:var(--tone,black)}</style><p class="message">Original message</p><map name="offer"><area href="https://example.com/accept"></map>',
        },
      });
      const decoded = decodeBase64Utf8(prepared.bodyHtml);
      expect(decoded).toContain('prefers-color-scheme');
      expect(decoded).toContain('var(--tone,black)');
      expect(decoded).toContain('href="https://example.com/accept"');
    }
  );
  it.each(['reply', 'forward'] as const)(
    'links inline cid images to their static-file copies in an outgoing %s',
    (replyType) => {
      const prepared = prepareEmailBodyFromHtml('<p>My reply</p>', {
        replyType,
        replyingTo: inlineImageMessage,
      });
      const images = quotedImageSources(decodeBase64Utf8(prepared.bodyHtml));
      expect(images).toEqual([
        staticFileReferenceEndpoint('chart-file'),
        'cid:missing',
      ]);
    }
  );
  it.each(['reply', 'forward'] as const)(
    'keeps one checked-state marker when a saved checklist is quoted in a %s',
    (replyType) => {
      const editor = createEmailEditor('My reply');
      registerToggleAppendedThread(editor);
      editor.dispatchCommand(TOGGLE_APPEND_EMAIL_THREAD_COMMAND, {
        replyingTo: {
          ...replyingTo,
          body_html_sanitized:
            '<ul __lexicallisttype="check" style="list-style-type:none"><li><span data-email-checkbox="checked">☑ </span>Done</li><li><span data-email-checkbox="unchecked">☐ </span>Todo</li></ul>',
        },
        replyType,
        visible: true,
      });
      const prepared = prepareEmailBody(editor)!;
      const dom = new DOMParser().parseFromString(
        decodeBase64Utf8(prepared.bodyHtml),
        'text/html'
      );
      expect(
        Array.from(dom.querySelectorAll('.macro_quote li')).map(
          (item) => item.textContent
        )
      ).toEqual(['☑ Done', '☐ Todo']);
      expect(dom.querySelectorAll('[data-email-checkbox]')).toHaveLength(2);
    }
  );

  it('links inline cid images in a forward quoted in the editor', () => {
    const editor = createEmailEditor('FYI');
    registerToggleAppendedThread(editor);
    editor.dispatchCommand(TOGGLE_APPEND_EMAIL_THREAD_COMMAND, {
      replyingTo: inlineImageMessage,
      replyType: 'forward',
      visible: true,
    });
    const prepared = prepareEmailBody(editor, {
      replyType: 'forward',
      replyingTo: inlineImageMessage,
    });
    const images = quotedImageSources(decodeBase64Utf8(prepared!.bodyHtml));
    expect(images).toEqual([
      staticFileReferenceEndpoint('chart-file'),
      'cid:missing',
    ]);
  });
  it.each([
    {
      name: 'a signature table',
      html: '<p>See you Friday</p><div class="gmail_signature"><table width="470"><tr><td><b>Alex Example</b></td><td><a href="https://example.com">example.com</a></td></tr></table></div>',
      adaptColors: true,
    },
    {
      name: 'a layout table',
      html: '<table width="600"><tr><td>Newsletter</td></tr></table>',
      adaptColors: false,
    },
  ])(
    "sets the quote's adaptColors to $adaptColors for $name",
    ({ html, adaptColors }) => {
      const editor = createEmailEditor('My reply');
      registerToggleAppendedThread(editor);
      editor.dispatchCommand(TOGGLE_APPEND_EMAIL_THREAD_COMMAND, {
        replyingTo: { ...replyingTo, body_html_sanitized: html },
        replyType: 'reply',
        visible: true,
      });
      const quoted = editor
        .read(() => $nodesOfType(HtmlRenderNode))
        .map((node) => node.exportComponentProps().adaptColors);
      expect(quoted).toEqual([adaptColors]);
    }
  );
  it.each(['reply', 'forward'] as const)(
    'drops Macro read-receipt pixels from a quoted %s',
    (replyType) => {
      const pixel = `${EMAIL_SERVICE_EMBEDDED_HOSTS[0]}/opens/token`;
      const original = {
        ...replyingTo,
        body_html_sanitized: `<p>Original</p><img src="${pixel}" width="1" height="1"><img src="https://example.com/logo.png">`,
      };
      const prepared = prepareEmailBodyFromHtml('<p>My reply</p>', {
        replyType,
        replyingTo: original,
      });
      expect(quotedImageSources(decodeBase64Utf8(prepared.bodyHtml))).toEqual([
        null,
        'https://example.com/logo.png',
      ]);
      const editor = createEmailEditor('My reply');
      registerToggleAppendedThread(editor);
      editor.dispatchCommand(TOGGLE_APPEND_EMAIL_THREAD_COMMAND, {
        replyingTo: original,
        replyType,
        visible: true,
      });
      const fromEditor = prepareEmailBody(editor, {
        replyType,
        replyingTo: original,
      });
      expect(decodeBase64Utf8(fromEditor!.bodyHtml)).not.toContain('/opens/');
    }
  );
  it('does not add a quote block without appendReply (undo-send restore)', () => {
    const prepared = prepareEmailBodyFromHtml('<p>hi there</p>');
    const decoded = decodeBase64Utf8(prepared.bodyHtml);
    expect(decoded).toContain('hi there');
    expect(decoded).not.toContain('macro_quote');
  });

  it('appends the replied-to message when appendReply is provided', () => {
    const prepared = prepareEmailBodyFromHtml('<p>hi there</p>', {
      replyType: 'reply',
      replyingTo,
    });
    const decoded = decodeBase64Utf8(prepared.bodyHtml);
    const body = new DOMParser().parseFromString(decoded, 'text/html').body;
    const quotes = body.querySelectorAll('.macro_quote');
    expect(quotes).toHaveLength(1);
    expect(quotes[0].textContent).toContain('original message text');
    expect(quotes[0].textContent).toContain('wrote:');
  });

  it.each(['reply', 'forward'] as const)(
    'quotes the stored email in a %s while a translation is showing',
    async (replyType) => {
      const french = message('french', {
        ...replyingTo,
        body_html_sanitized:
          "<p>Bonjour à tous, je voulais vous remercier pour votre aide pendant la réunion d'hier.</p>",
      });
      const { translation, dispose } = createRoot((dispose) => ({
        dispose,
        translation: createScopeTranslation(
          () => ({
            message: { type: 'email', id: 'french' },
            format: 'html',
            content: french.body_html_sanitized ?? '',
          }),
          {
            capabilities: {
              language: () => 'en',
              scope: () => 'test',
              onAlreadyInTarget: () => {},
              onError: () => {},
              translate: async () =>
                ok({
                  alreadyInTarget: false,
                  format: 'html',
                  content: '<p>Hello everyone, thank you for your help.</p>',
                }),
            },
            enabled: () => true,
          }
        ),
      }));
      await vi.waitFor(() => expect(translation.visible()).toBe(true));
      await translation.toggle();
      expect(translation.content()).toContain('Hello everyone');
      const quote = new DOMParser()
        .parseFromString(
          decodeBase64Utf8(
            prepareEmailBodyFromHtml('<p>hi there</p>', {
              replyType,
              replyingTo: french,
            }).bodyHtml
          ),
          'text/html'
        )
        .body.querySelector('.macro_quote');
      expect(quote?.textContent).toContain('Bonjour à tous');
      expect(quote?.textContent).not.toContain('Hello everyone');
      dispose();
    }
  );

  it('does not double-append when the quote is already in the body', () => {
    const prepared = prepareEmailBodyFromHtml(
      '<p>hi there</p><div class="macro_quote gmail_quote">already quoted</div>',
      { replyType: 'reply', replyingTo }
    );
    const decoded = decodeBase64Utf8(prepared.bodyHtml);
    const body = new DOMParser().parseFromString(decoded, 'text/html').body;
    const quotes = body.querySelectorAll('.macro_quote');
    expect(quotes).toHaveLength(1);
    expect(quotes[0].textContent).toContain('already quoted');
  });

  it('converts booking link mentions to clickable anchor tags', () => {
    const prepared = prepareEmailBodyFromHtml(
      '<p>Book a meeting: <span data-booking-link-mention="true" data-booking-profile-id="abc123" data-booking-slug="30min" data-booking-label="30 Minute Meeting" data-booking-url="https://macro.com/app/book/abc123/30min">30 Minute Meeting</span></p>'
    );
    const decoded = decodeBase64Utf8(prepared.bodyHtml);
    const body = new DOMParser().parseFromString(decoded, 'text/html').body;
    const link = body.querySelector('a[data-booking-link-mention="true"]');
    expect(link).not.toBeNull();
    expect(link?.getAttribute('href')).toBe(
      'https://macro.com/app/book/abc123/30min'
    );
    expect(link?.textContent).toBe('30 Minute Meeting');
  });
});
