import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html?previews';

const SIZES = [
  { name: 'desktop', width: 1100, height: 700, touch: false },
  { name: 'phone', width: 390, height: 844, touch: true },
];

/** The rows whose message quotes the message it answers. */
const QUOTING_ROWS = ['dm-reply', 'group-reply', 'reaction-reply'];

async function openInbox(page: Page) {
  await stayLocal(page);
  await page.goto(PAGE);
  // The first load pre-bundles the app's dependencies.
  await expect(page.locator('#dm-image')).toBeVisible({ timeout: 180_000 });
}

const rowText = (page: Page, id: string) => page.locator(`#${id}`).innerText();

for (const size of SIZES) {
  test.describe(size.name, () => {
    test.use({
      viewport: { width: size.width, height: size.height },
      hasTouch: size.touch,
      isMobile: size.touch,
    });

    test('a reply previews its own text and a message of only attachments says what it sent', async ({
      page,
    }) => {
      await openInbox(page);
      // The screenshot comes first, so a failing run still shows the rows.
      await page.screenshot({
        path: test.info().outputPath(`message-previews-${size.name}.png`),
      });

      for (const id of QUOTING_ROWS) {
        const text = await rowText(page, id);
        expect(text, id).toContain('On it, rolling back now');
        expect(text, id).not.toContain('m-reply-target');
        expect(text, id).not.toContain('targetMessageId');
      }
      expect(await rowText(page, 'group-reply')).toContain(
        'Mara: On it, rolling back now'
      );
      expect(await rowText(page, 'reaction-reply')).toContain(
        'Reacted 👍 to: On it, rolling back now'
      );
      expect(await rowText(page, 'dm-image')).toContain('Sent an image');
      expect(await rowText(page, 'group-images')).toContain(
        'Noor: Sent 3 images'
      );
      expect(await rowText(page, 'dm-video')).toContain('Sent a video');
      expect(await rowText(page, 'dm-file')).toContain('Sent a file');
      expect(await rowText(page, 'dm-old-image')).toContain(
        'Sent an attachment'
      );
    });
  });
}
