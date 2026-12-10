import { expect, type Locator, type Page, test } from '@playwright/test';
import type { DocumentPreview } from '../../src/lib/service-clients/service-storage/generated/schemas/documentPreview';

for (const mobile of [false, true]) {
  test.describe(`${mobile ? 'phone' : 'desktop'} inline email drafts`, () => {
    test.use({
      viewport: mobile
        ? { width: 390, height: 844 }
        : { width: 1440, height: 900 },
      isMobile: mobile,
      hasTouch: mobile,
    });
    test.beforeEach(async ({ page }) => {
      // The fixture's providers would otherwise reach the hosted dev backend.
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/dss/documents/preview', (route) => {
        const { document_ids }: { document_ids: string[] } = route
          .request()
          .postDataJSON();
        return route.fulfill({
          json: {
            previews: document_ids.map(
              (id) =>
                ({
                  type: 'access',
                  document_id: id,
                  document_name:
                    id === 'uploaded-document' ? 'large.pdf' : 'attachment.pdf',
                  file_type: 'pdf',
                  owner: 'macro|me@example.com',
                }) satisfies DocumentPreview
            ),
          },
        });
      });
      await page.route(
        '**/tests/functional/email-draft-reply/picture.svg',
        (route) =>
          route.fulfill({
            contentType: 'image/svg+xml',
            body: '<svg xmlns="http://www.w3.org/2000/svg" width="48" height="48"><rect width="48" height="48" fill="blue"/></svg>',
          })
      );
      await page.route(
        '**/tests/functional/email-draft-reply/clip.webm',
        (route) => route.fulfill({ contentType: 'video/webm', body: '' })
      );
      await page.goto(
        `/tests/functional/email-draft-reply/index.html${mobile ? '?mobile=1' : ''}`
      );
      await expect(editor(page)).toContainText('Original reply', {
        timeout: 60_000,
      });
      await expect(page.locator('html')).toHaveAttribute(
        'data-touch-device',
        String(mobile)
      );
      expect(await page.evaluate(() => window.innerWidth)).toBe(
        mobile ? 390 : 1440
      );
    });

    const editor = (page: Page) => page.locator('[contenteditable="true"]');
    const button = (page: Page, name: string) =>
      page.getByRole('button', { name, exact: true });

    // When this fails, the sparkle icon of the Draft reply or Rewrite row is
    // no longer on its instruction's first line: higher or lower than the
    // placeholder, or centred on a wrapped instruction instead of its start.
    for (const [opener, name] of [
      [
        'Draft reply',
        'Tell Macro what to say, or press Enter to let it decide',
      ],
      ['Rewrite', 'How should Macro change it?'],
    ] as const) {
      test(`${opener}'s sparkle icon sits on the instruction's first line`, async ({
        page,
      }) => {
        await button(page, opener).click();
        const input = page.getByRole('textbox', { name });
        await expect(input).toBeFocused();
        await expectIconOnFirstLine(input);
        await input.fill(
          'Accept the invitation and thank them for organising the day.\nAsk whether the venue has parking near the entrance.'
        );
        await expect
          .poll(() => input.evaluate((area) => area.clientHeight))
          .toBeGreaterThan(48);
        await expectIconOnFirstLine(input);
      });
    }

    test('inline Draft reply supports empty Enter, Shift+Enter, Escape, and tab order', async ({
      page,
    }) => {
      const draft = button(page, 'Draft reply');
      await draft.click();
      const input = page.getByRole('textbox', {
        name: 'Tell Macro what to say, or press Enter to let it decide',
      });
      await expect(input).toBeFocused();
      await input.dispatchEvent('keydown', { key: 'Enter', keyCode: 229 });
      await input.dispatchEvent('keydown', { key: 'Enter', isComposing: true });
      await expect(input).toBeVisible();
      await input.press('Tab');
      await expect(button(page, 'Cancel')).toBeFocused();
      await page.keyboard.press('Tab');
      await expect(button(page, 'Draft reply')).toBeFocused();
      await input.focus();
      await input.fill('Accept');
      await input.press('Shift+Enter');
      await input.pressSequentially('and thank them');
      await expect(input).toHaveValue('Accept\nand thank them');
      await input.press('Escape');
      await expect(input).toHaveCount(0);
      await expect(button(page, 'Draft reply')).toBeFocused();
      await button(page, 'Draft reply').click();
      await input.press('Enter');
      await expect(
        page.getByRole('status').filter({ hasText: 'Writing a reply' })
      ).toContainText('Writing a reply');
      await expect(page.getByTestId('instruction')).toBeEmpty();
      await button(page, 'Complete writing').click();
      await expect(button(page, 'Draft reply')).toBeVisible();
    });

    test('Draft reply keeps the instruction when writing fails and Try again retries it', async ({
      page,
    }) => {
      await button(page, 'Draft reply').click();
      const input = page.getByRole('textbox', {
        name: 'Tell Macro what to say, or press Enter to let it decide',
      });
      await input.fill('Say yes');
      await input.press('Enter');
      await expect(
        page.getByRole('status').filter({ hasText: 'Writing a reply' })
      ).toContainText('Say yes');
      const other = page.getByRole('textbox', { name: 'Another task' });
      await other.fill('Keep typing here');
      await button(page, 'Fail writing').evaluate((element) =>
        element.dispatchEvent(new MouseEvent('click', { bubbles: true }))
      );
      await expect(input).toHaveValue('Say yes');
      await expect(other).toBeFocused();
      await button(page, 'Try again').click();
      await expect(
        page.getByRole('status').filter({ hasText: 'Writing a reply' })
      ).toContainText('Say yes');
      await button(page, 'Complete writing').click();
    });

    test('Rewrite locks the composer, saves in place twice, and uses subsequent edits', async ({
      page,
    }) => {
      const input = page.getByRole('textbox', {
        name: 'How should Macro change it?',
      });
      for (const text of ['Original reply', 'Rewritten reply!']) {
        await button(page, 'Rewrite').click();
        await expect(input).toBeFocused();
        await input.click();
        await expect(input).toBeFocused();
        await input.pressSequentially('Make it shorter');
        await input.press('Enter');
        await expect(page.getByTestId('current-text')).toHaveText(text);
        await expect(page.locator('[contenteditable="true"]')).toHaveCount(0);
        await expect(page.locator('[contenteditable="false"]')).toContainText(
          text
        );
        await expect(
          page.getByRole('button', { name: /^Send( email)?$/ })
        ).toBeDisabled();
        await button(page, 'Complete writing').click();
        await expect(editor(page)).toContainText('Rewritten reply');
        await expect(editor(page)).toBeFocused();
        await expect(page.getByTestId('saved-body')).toContainText(
          'Rewritten reply'
        );
        await expect(page.getByTestId('saved-id')).toHaveText('draft');
        await page.keyboard.type('!');
      }
      await editor(page).press('ControlOrMeta+A');
      await editor(page).pressSequentially('My unsaved changes');
      await expect(editor(page)).toContainText('My unsaved changes');
      await button(page, 'Rewrite').click();
      await input.press('Enter');
      await expect(page.getByTestId('current-text')).toHaveText(
        'My unsaved changes'
      );
      await button(page, 'Fail writing').click();
      await expect(editor(page)).toContainText('My unsaved changes');
      await expect(input).toHaveValue('');
      await button(page, 'Try again').click();
      await button(page, 'Complete writing').click();
      await expect(editor(page)).toContainText('Rewritten reply');
    });

    test('Escape from Rewrite keeps the draft and returns focus to it', async ({
      page,
    }) => {
      await button(page, 'Rewrite').click();
      await page
        .getByRole('textbox', { name: 'How should Macro change it?' })
        .press('Escape');
      await expect(editor(page)).toBeFocused();
      await expect(editor(page)).toContainText('Original reply');
      await expect(page.getByTestId('save-count')).toHaveText('0');
    });

    test('leaving during Rewrite does not apply or save a late response', async ({
      page,
    }) => {
      await button(page, 'Rewrite').click();
      await page
        .getByRole('textbox', { name: 'How should Macro change it?' })
        .press('Enter');
      await button(page, 'Leave thread').click();
      await button(page, 'Complete writing').click();
      await button(page, 'Open thread').click();
      await expect(editor(page)).toContainText('Original reply');
      await expect(page.getByTestId('save-count')).toHaveText('0');
    });

    test('Rewrite preserves its instruction across refresh and releases a stale attempt', async ({
      page,
    }) => {
      await button(page, 'Rewrite').click();
      const input = page.getByRole('textbox', {
        name: 'How should Macro change it?',
      });
      await input.fill('Keep this instruction');
      await button(page, 'Refresh draft').click();
      await expect(input).toHaveValue('Keep this instruction');
      await expect(editor(page)).toContainText('Original reply');
      await button(page, 'Toggle shared writing').click();
      await expect(input).toBeDisabled();
      await button(page, 'Toggle shared writing').click();
      await input.press('Enter');
      await button(page, 'Replace draft identity').click();
      await button(page, 'Complete writing').click();
      await expect(editor(page)).toContainText('Original reply');
      await expect(input).toHaveValue('Keep this instruction');
      await expect(button(page, 'Try again')).toBeVisible();
      await expect(page.getByTestId('save-count')).toHaveText('0');
    });

    test('Rewrite waits for attachment-link uploads and preserves the resulting link', async ({
      page,
    }, testInfo) => {
      page.setDefaultTimeout(15_000);
      const choosingFile = page.waitForEvent('filechooser');
      await button(page, 'Attach').click();
      await (await choosingFile).setFiles({
        name: 'large.pdf',
        mimeType: 'application/pdf',
        buffer: Buffer.alloc(30_000_000),
      });
      await expect(
        page.getByRole('button', { name: /^Send( email)?$/ })
      ).toBeDisabled();
      await button(page, 'Rewrite').click();
      const input = page.getByRole('textbox', {
        name: 'How should Macro change it?',
      });
      await expect(input).toHaveCount(0);
      await expect(editor(page)).toContainText('Original reply');
      await button(page, 'Complete file upload').click();
      await expect(page.getByTestId('saved-body')).toContainText('large.pdf');
      await button(page, 'Rewrite').click();
      await input.press('Enter');
      await button(page, 'Complete writing').click();
      await expect(editor(page)).toContainText('Rewritten reply');
      await expect(page.getByTestId('saved-body')).toContainText('large.pdf');
      await expect(page.getByTestId('saved-body')).toContainText(
        'uploaded-document'
      );
      await page.screenshot({
        path: testInfo.outputPath('rewritten-attachment.png'),
      });
    });

    test('Rewrite opened on mount follows upload blocking and recovery', async ({
      page,
    }) => {
      await page.goto(
        `/tests/functional/email-draft-reply/index.html?rewrite=1${mobile ? '&mobile=1' : ''}`
      );
      const input = page.getByRole('textbox', {
        name: 'How should Macro change it?',
      });
      await expect(input).toBeEnabled();
      await input.fill('Keep the attachment');
      const choosingFile = page.waitForEvent('filechooser');
      await button(page, 'Attach').click();
      await (await choosingFile).setFiles({
        name: 'large.pdf',
        mimeType: 'application/pdf',
        buffer: Buffer.alloc(30_000_000),
      });
      await expect(
        page.getByRole('button', { name: /^Send( email)?$/ })
      ).toBeDisabled();
      await expect(input).toBeDisabled();
      await expect(button(page, 'Rewrite')).toBeDisabled();
      await expect(page.getByTestId('current-text')).toHaveText('');
      await button(page, 'Complete file upload').click();
      await expect(input).toBeEnabled();
      await expect(input).toHaveValue('Keep the attachment');
      await input.press('Enter');
      await expect(page.getByTestId('instruction')).toHaveText(
        'Keep the attachment'
      );
      await button(page, 'Complete writing').click();
      await expect(editor(page)).toContainText('Rewritten reply');
      await expect(page.getByTestId('saved-body')).toContainText(
        'uploaded-document'
      );
    });

    // Losing any embedded node during replacement would silently strip it from the saved reply.
    test('two rewrites retain document mentions, inline images, and video in the saved draft', async ({
      page,
    }) => {
      await page.goto(
        `/tests/functional/email-draft-reply/index.html?embedded=1${mobile ? '&mobile=1' : ''}`
      );
      await expect(editor(page)).toContainText('Original reply');
      for (let attempt = 0; attempt < 2; attempt += 1) {
        const answer = `Rewritten reply ${attempt + 1}`;
        await page
          .getByRole('textbox', { name: 'Writer response' })
          .fill(answer);
        await button(page, 'Rewrite').click();
        await page
          .getByRole('textbox', { name: 'How should Macro change it?' })
          .fill('Keep the attachments');
        await page
          .getByRole('textbox', { name: 'How should Macro change it?' })
          .press('Enter');
        await button(page, 'Complete writing').click();
        await expect(editor(page)).toContainText(answer);
        await expect(page.getByTestId('saved-body')).toContainText(answer);
        await expect(page.getByTestId('saved-body')).toContainText(
          'attached-document'
        );
        await expect(page.getByTestId('saved-body')).toContainText(
          'attachment.pdf'
        );
        await expect(page.getByTestId('saved-body')).toContainText(
          '/picture.svg'
        );
        await expect(page.getByTestId('saved-body')).toContainText(
          '/clip.webm'
        );
        await expect(page.getByTestId('saved-id')).toHaveText('draft');
      }
      await page.screenshot({
        path: test.info().outputPath('rewritten-media.png'),
      });
    });
  });
}

/** The sparkle icon before an instruction field and that field's first line share a centre. */
async function expectIconOnFirstLine(input: Locator) {
  const { icon, firstLine } = await input.evaluate((area) => {
    const glyph = area
      .closest('[data-slot="text-field"]')
      ?.previousElementSibling?.getBoundingClientRect();
    if (!glyph) throw new Error('no sparkle icon before the instruction');
    const style = getComputedStyle(area);
    const box = area.getBoundingClientRect();
    return {
      icon: glyph.top + glyph.height / 2,
      firstLine:
        box.top +
        Number.parseFloat(style.borderTopWidth) +
        Number.parseFloat(style.paddingTop) +
        Number.parseFloat(style.lineHeight) / 2,
    };
  });
  expect(Math.abs(icon - firstLine)).toBeLessThanOrEqual(1);
}
