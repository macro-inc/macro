import { expect, type Page, test } from '@playwright/test';

const fixture =
  '/src/lib/core/component/LexicalMarkdown/component/decorator/browser-test/system-notification.html';
const screenshots = process.env.SYSTEM_NOTIFICATION_SCREENSHOT_DIR;

const LAYOUTS = [
  { name: 'desktop', width: 1280, height: 900, touch: false },
  { name: 'phone', width: 390, height: 844, touch: true },
];

async function open(page: Page, layout: (typeof LAYOUTS)[number]) {
  await page.route('https://**', (route) => route.abort());
  // Link unfurls go through the dev server's hosted-dev proxy; keep the
  // fixture off the network.
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.setViewportSize({ width: layout.width, height: layout.height });
  await page.goto(fixture);
}

function card(page: Page, label: string) {
  return page
    .getByRole('region', { name: label, exact: true })
    .locator('[data-system-notification]');
}

for (const layout of LAYOUTS) {
  test.describe(layout.name, () => {
    test.use({ hasTouch: layout.touch, isMobile: layout.touch });

    test('a GitHub comment notification reads as the comment, collapsed', async ({
      page,
    }) => {
      await open(page, layout);
      const comment = card(page, 'Pull request comment');
      await expect(comment).toBeVisible({ timeout: 30_000 });
      if (screenshots) {
        await comment.screenshot({
          path: `${screenshots}/${layout.name}-collapsed.png`,
        });
      }

      // The body is GitHub markdown, not the escaped XML Cursor sends.
      await expect(comment).not.toContainText('&lt;');
      await expect(comment).not.toContainText('<!--');
      await expect(comment).not.toContainText('**Source mode**');
      await expect(comment).toContainText(
        'Currently processing new changes in this PR.'
      );
      await expect(comment.locator('details summary').first()).toContainText(
        'Review info'
      );

      // Who and what: the sender in the header, the pull request as a chip,
      // and no bookkeeping chips.
      await expect(comment).toContainText('coderabbitai');
      await expect(comment).toContainText('Pull request comment');
      await expect(comment.getByText('#13199', { exact: true })).toBeVisible();
      await expect(comment).not.toContainText('pr: https://');
      await expect(comment).not.toContainText('commentUrl:');
      await expect(comment).not.toContainText('action:');
      await expect(comment).not.toContainText('Pull request pr');

      // Long bodies start collapsed and open in place.
      const body = comment.locator('[data-notification-body]');
      const collapsed = (await body.boundingBox())!.height;
      expect(collapsed).toBeLessThanOrEqual(260);
      await comment.getByRole('button', { name: 'Show more' }).click();
      await expect(
        comment.getByRole('button', { name: 'Show less' })
      ).toBeVisible();
      expect((await body.boundingBox())!.height).toBeGreaterThan(collapsed);
      if (screenshots) {
        await comment.screenshot({
          path: `${screenshots}/${layout.name}-expanded.png`,
        });
      }

      const overflow = await page
        .getByTestId('pane')
        .evaluate((pane) => pane.scrollWidth - pane.clientWidth);
      expect(overflow).toBe(0);
    });

    test('a one-line CI notification keeps its summary and needs no Show more', async ({
      page,
    }) => {
      await open(page, layout);
      const ci = card(page, 'CI result');
      await expect(ci).toBeVisible({ timeout: 30_000 });
      await expect(ci).toContainText(
        'All 27 CI checks completed without failures.'
      );
      await expect(ci).toContainText('CI checks');
      await expect(ci).toContainText('macro-inc/macro');
      await expect(ci.getByRole('button', { name: 'Show more' })).toHaveCount(
        0
      );
      if (screenshots) {
        await ci.screenshot({ path: `${screenshots}/${layout.name}-ci.png` });
      }
    });
  });
}
