import { expect, type Locator, type Page, test } from '@playwright/test';

// A cold Vite server compiles the app's shared modules for the first page.
test.setTimeout(120_000);

const DEVICES = [
  { name: 'desktop', width: 1280, height: 800, hasTouch: false },
  { name: 'phone', width: 390, height: 844, hasTouch: true },
] as const;

type Device = (typeof DEVICES)[number];

async function open(page: Page, query: string) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route(/^http:\/\/localhost:\d+\//, async (route) => {
    await route.fulfill({ response: await route.fetch({ maxRetries: 2 }) });
  });
  await page.route('**/__macro_dev/**', (route) => route.abort());
  // Local container network changes can cancel Vite's initial module requests.
  // Retry only that startup failure, never an interaction.
  let networkChanged = false;
  page.on('requestfailed', (request) => {
    if (request.failure()?.errorText === 'net::ERR_NETWORK_CHANGED')
      networkChanged = true;
  });
  for (let attempt = 0; attempt < 3; attempt++) {
    networkChanged = false;
    await page.goto(
      `/src/features/crm/browser-test/merge-review.html?${query}`
    );
    await page.waitForLoadState('networkidle');
    if (!networkChanged) break;
  }
  await expect(page.getByRole('dialog')).toBeVisible({ timeout: 30_000 });
}

// The open dialog hides the page from the accessibility tree on desktop.
const calls = (page: Page) => page.getByLabel('Merge calls').locator('li');

async function press(device: Device, target: Locator) {
  if (device.hasTouch) await target.tap();
  else await target.click();
}

async function reviewKeeping(page: Page, device: Device, name: string) {
  // The radio input is visually hidden; its label covers the card and takes
  // the press.
  await press(
    device,
    page.getByRole('dialog').locator('label', { hasText: name })
  );
  await expect(
    page.getByRole('radio', { name: new RegExp(name) })
  ).toBeChecked();
  await press(device, page.getByRole('button', { name: 'Review merge' }));
}

for (const device of DEVICES) {
  test.describe(device.name, () => {
    test.use({
      viewport: { width: device.width, height: device.height },
      hasTouch: device.hasTouch,
      isMobile: device.hasTouch,
    });

    test('a company review that gets no answer offers Try again, and a confirm that gets none merges on the next try', async ({
      page,
    }) => {
      await open(page, 'kind=company&drop=review,commit');
      if (device.name === 'phone')
        expect(await page.evaluate(() => innerWidth)).toBe(390);
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');

      await expect(
        dialog.getByText('We couldn’t load the review. Try again.')
      ).toBeVisible();
      await expect(dialog.getByText('Nothing has changed.')).toBeVisible();
      await expect(
        dialog.getByText('These companies couldn’t be merged.')
      ).toHaveCount(0);
      await expect(dialog.getByRole('button', { name: 'Close' })).toHaveCount(
        0
      );
      await page.screenshot({
        path: test.info().outputPath('company-review-unanswered.png'),
      });

      await press(device, dialog.getByRole('button', { name: 'Try again' }));
      const confirm = dialog.getByRole('button', { name: 'Merge 2 companies' });
      await expect(confirm).toBeEnabled();
      await expect(dialog).toContainText('Northwind Ltd goes away.');
      await expect(calls(page)).toHaveText(['review:dropped', 'review:ok']);

      await press(device, confirm);
      await expect(
        dialog.getByText(
          'We couldn’t confirm the merge. Merge again to finish it; it won’t run twice.'
        )
      ).toBeVisible();
      await expect(confirm).toBeEnabled();
      await page.screenshot({
        path: test.info().outputPath('company-confirm-unanswered.png'),
      });

      await press(device, confirm);
      await expect(dialog).toBeHidden();
      await expect(page.getByLabel('Merged')).toHaveText(
        'Northwind Ltd into Northwind Ceramics'
      );
      // Merging again sends the request key of the try that got no answer.
      const [, , first, second] = await calls(page).allTextContents();
      expect(first).toMatch(/^commit:dropped:/);
      expect(second).toMatch(/^commit:ok:/);
      expect(second?.split(':')[2]).toBe(first?.split(':')[2]);
    });

    test('a review of people that gets no answer offers Try again', async ({
      page,
    }) => {
      await open(page, 'kind=contact&drop=review');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Imani Oduya');

      await expect(
        dialog.getByText('We couldn’t load the review. Try again.')
      ).toBeVisible();
      await expect(
        dialog.getByText('These people couldn’t be merged.')
      ).toHaveCount(0);
      await page.screenshot({
        path: test.info().outputPath('people-review-unanswered.png'),
      });

      await press(device, dialog.getByRole('button', { name: 'Try again' }));
      await expect(
        dialog.getByRole('button', { name: 'Merge 2 people' })
      ).toBeEnabled();
      await expect(dialog).toContainText('Imani O. goes away.');
    });

    test('people with one name are told apart by address in the review and once merged', async ({
      page,
    }) => {
      await open(page, 'kind=contact&namesakes=1');
      const dialog = page.getByRole('dialog');
      // Both cards read Imani Oduya; the address tells them apart.
      await reviewKeeping(page, device, 'imani@northwind.example');
      await expect(dialog).toContainText(
        'Imani Oduya (imani.o@home.example) goes away. Links to them open Imani Oduya (imani@northwind.example).'
      );
      // The dropped title names whose it was; its address wraps in the
      // column instead of running past it.
      const conflicts = dialog.locator('[data-merge-conflicts]');
      const owner = conflicts.getByText('Imani Oduya (imani.o@home.example)');
      await expect(owner).toBeVisible();
      expect(
        await conflicts.evaluate(
          (element) => element.scrollWidth <= element.clientWidth
        ),
        'the values table does not scroll sideways'
      ).toBe(true);
      const cell = await owner.evaluate((element) => {
        const box = element.getBoundingClientRect();
        const column = element.closest('span.min-w-0')!.getBoundingClientRect();
        return { right: box.right, columnRight: column.right };
      });
      expect(cell.right).toBeLessThanOrEqual(cell.columnRight + 0.5);
      await page.screenshot({
        path: test.info().outputPath('namesakes-review.png'),
      });
      await press(
        device,
        dialog.getByRole('button', { name: 'Merge 2 people' })
      );
      await expect(dialog).toBeHidden();
      await expect(page.getByLabel('Merged')).toHaveText(
        'Imani Oduya (imani.o@home.example) into Imani Oduya (imani@northwind.example)'
      );
      await expect(page.getByLabel('Announced')).toHaveText(
        'Imani Oduya (imani.o@home.example) is merged into Imani Oduya (imani@northwind.example).'
      );
    });

    test('companies told apart in the review name the people they share the same way', async ({
      page,
    }) => {
      await open(page, 'kind=company&people=1&namesakes=1');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');
      const imani = dialog.getByRole('radiogroup', {
        name: 'Person to keep for imani@northwind.example',
      });
      await expect(
        imani.getByRole('radio', {
          name: /Imani Oduya in Northwind Ceramics \(northwind\.example\)/,
        })
      ).toBeChecked();
      await expect(
        dialog.locator('label', {
          hasText: 'Samuel Reyes in Northwind Ltd (northwind-ltd.example)',
        })
      ).toBeVisible();
    });

    test('a refused review keeps its message, with Close and no Try again', async ({
      page,
    }) => {
      await open(page, 'kind=contact&refuse=record_hidden');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Imani Oduya');

      await expect(
        dialog.getByText('One of these people is archived. Restore them first.')
      ).toBeVisible();
      await expect(
        dialog.getByRole('button', { name: 'Try again' })
      ).toHaveCount(0);
      await press(device, dialog.getByRole('button', { name: 'Close' }));
      await expect(dialog).toBeHidden();
    });

    test('keyboard focus stays in the dialog at every step, Tab cycles in it, and Escape closes it', async ({
      page,
    }) => {
      // Touch sheets keep focus on themselves; this is the desktop keyboard.
      test.skip(device.hasTouch, 'desktop keyboard');
      await open(page, 'kind=company&drop=review');
      const dialog = page.getByRole('dialog');
      const focusInDialog = () =>
        page.evaluate(() =>
          document
            .querySelector('[role=dialog]')
            ?.contains(document.activeElement)
        );
      await press(
        device,
        dialog.locator('label', { hasText: 'Northwind Ceramics' })
      );
      await dialog.getByRole('button', { name: 'Review merge' }).focus();
      await page.keyboard.press('Enter');

      // The review gets no answer: Try again takes focus, and Enter retries.
      const tryAgain = dialog.getByRole('button', { name: 'Try again' });
      await expect(tryAgain).toBeFocused();
      await page.keyboard.press('Enter');

      // A ready review lands on Back, never on the merge itself.
      const confirm = dialog.getByRole('button', { name: 'Merge 2 companies' });
      await expect(confirm).toBeEnabled();
      await expect(dialog.getByRole('button', { name: 'Back' })).toBeFocused();
      for (let i = 0; i < 6; i++) {
        await page.keyboard.press('Tab');
        expect(await focusInDialog()).toBe(true);
      }
      // Back from the review lands on the record kept.
      await dialog.getByRole('button', { name: 'Back' }).focus();
      await page.keyboard.press('Enter');
      await expect(
        dialog.getByRole('radio', { name: /Northwind Ceramics/ })
      ).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(dialog).toBeHidden();
    });

    test('a confirm made offline says so, closes, and still merges once', async ({
      page,
      context,
    }) => {
      await open(page, 'kind=company');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');
      const confirm = dialog.getByRole('button', { name: 'Merge 2 companies' });
      await expect(confirm).toBeEnabled();

      await context.setOffline(true);
      await press(device, confirm);
      await expect(
        dialog.getByText(
          'You’re offline. The merge finishes when you’re back online, and you can close this.'
        )
      ).toBeVisible();
      await expect(dialog.getByRole('button', { name: 'Back' })).toHaveCount(0);
      await page.screenshot({
        path: test.info().outputPath('confirm-waiting-offline.png'),
      });
      await press(device, dialog.getByRole('button', { name: 'Close' }));
      await expect(dialog).toBeHidden();
      await expect(page.getByLabel('Merged')).toHaveText('');

      await context.setOffline(false);
      await expect(page.getByLabel('Merged')).toHaveText(
        'Northwind Ltd into Northwind Ceramics'
      );
      const log = await calls(page).allTextContents();
      expect(log.filter((call) => call.startsWith('commit:ok'))).toHaveLength(
        1
      );
      expect(log).toContain('commit:held');
    });

    test('a merge closed while offline that is refused afterwards says so', async ({
      page,
      context,
    }) => {
      await open(page, 'kind=company&commitRefuse=record_already_merged');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');
      const confirm = dialog.getByRole('button', { name: 'Merge 2 companies' });
      await expect(confirm).toBeEnabled();

      await context.setOffline(true);
      await press(device, confirm);
      await press(device, dialog.getByRole('button', { name: 'Close' }));
      await expect(dialog).toBeHidden();
      await context.setOffline(false);
      await expect(
        page.getByText(
          'The merge into Northwind Ceramics didn’t finish. One of these companies was already merged into another.'
        )
      ).toBeVisible();
      await page.screenshot({
        path: test.info().outputPath('closed-merge-refused-toast.png'),
      });
    });

    test('a merge held while online says so after a moment, closes, and still merges once', async ({
      page,
    }) => {
      await open(page, 'kind=company&holdOnline=1');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');
      const confirm = dialog.getByRole('button', { name: 'Merge 2 companies' });
      await expect(confirm).toBeEnabled();

      await press(device, confirm);
      await expect(
        dialog.getByRole('button', { name: 'Merging…' })
      ).toBeVisible();
      // Held only for a moment, a merge says nothing and can't be closed yet.
      await expect(dialog.getByRole('button', { name: 'Close' })).toHaveCount(
        0
      );
      const notice = dialog.getByText(
        'Sending the merge is taking longer than usual. It finishes on its own, and you can close this.'
      );
      await expect(notice).toBeVisible({ timeout: 5_000 });
      await page.screenshot({
        path: test.info().outputPath('confirm-held-online.png'),
      });
      await press(device, dialog.getByRole('button', { name: 'Close' }));
      await expect(dialog).toBeHidden();
      await expect(page.getByLabel('Merged')).toHaveText('');

      await page.evaluate(() =>
        window.dispatchEvent(new Event('release-held'))
      );
      await expect(page.getByLabel('Merged')).toHaveText(
        'Northwind Ltd into Northwind Ceramics'
      );
      const log = await calls(page).allTextContents();
      expect(log).toContain('commit:held-online');
      expect(log.filter((call) => call.startsWith('commit:ok'))).toHaveLength(
        1
      );
    });

    test('after a merge, focus lands on the row of the company kept', async ({
      page,
    }) => {
      // Phone sheets leave focus as it was.
      test.skip(device.hasTouch, 'desktop keyboard');
      await open(page, 'kind=company');
      const dialog = page.getByRole('dialog');
      // The merge started from Northwind Ceramics; Northwind Ltd stays.
      await reviewKeeping(page, device, 'Northwind Ltd');
      const confirm = dialog.getByRole('button', { name: 'Merge 2 companies' });
      await expect(confirm).toBeEnabled();
      await confirm.focus();
      await page.keyboard.press('Enter');

      await expect(dialog).toBeHidden();
      await expect(
        page.locator('[data-record-row="northwind-ltd"]')
      ).toBeFocused();
    });

    test('closed without merging, focus lands on the row it was opened from', async ({
      page,
    }) => {
      test.skip(device.hasTouch, 'desktop keyboard');
      await open(page, 'kind=company');
      const dialog = page.getByRole('dialog');
      await expect(
        dialog.getByRole('button', { name: 'Review merge' })
      ).toBeVisible();
      await page.keyboard.press('Escape');

      await expect(dialog).toBeHidden();
      await expect(page.locator('[data-record-row="northwind"]')).toBeFocused();
    });

    test('people the companies share an address with merge with them, kept as chosen', async ({
      page,
    }) => {
      await open(page, 'kind=company&people=1');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');

      const people = dialog.getByRole('heading', {
        name: 'People in more than one of these companies',
      });
      await expect(people).toBeVisible();
      await expect(
        dialog.getByText('Two people here have the same email address')
      ).toHaveCount(0);
      const imani = dialog.getByRole('radiogroup', {
        name: 'Person to keep for imani@northwind.example',
      });
      await expect(
        imani.getByRole('radio', { name: /Imani Oduya in Northwind Ceramics/ })
      ).toBeChecked();
      const confirm = dialog.getByRole('button', { name: 'Merge 2 companies' });
      await expect(confirm).toBeEnabled();
      await people.scrollIntoViewIfNeeded();
      await page.screenshot({
        path: test.info().outputPath('people-merged-with-companies.png'),
      });

      // Keeping the other Sam reviews that people merge again, in place.
      await press(
        device,
        dialog.locator('label', { hasText: 'Samuel Reyes in Northwind Ltd' })
      );
      await expect(calls(page)).toHaveText([
        'review:ok',
        'review:ok:keep=sam-ltd',
      ]);
      await expect(dialog.getByText('Moves to Samuel Reyes')).toBeVisible();
      await dialog.getByText('Moves to Samuel Reyes').scrollIntoViewIfNeeded();
      await page.screenshot({
        path: test.info().outputPath('people-keep-chosen.png'),
      });

      await press(device, confirm);
      await expect(dialog).toBeHidden();
      const log = await calls(page).allTextContents();
      expect(log).toContain('commit:people:imani-ceramics<-imani-ltd:keep');
      expect(log).toContain('commit:people:sam-ltd<-sam-ceramics:keep');
      expect(log.filter((call) => call.startsWith('commit:ok'))).toHaveLength(
        1
      );
    });

    test('Tab stops once in each group of people, on the person kept, and wraps there', async ({
      page,
    }) => {
      test.skip(device.hasTouch, 'desktop keyboard');
      await open(page, 'kind=company&people=1');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');
      // Keeping the second Imani leaves the dialog's first radio unchecked.
      await dialog
        .locator('label', { hasText: 'Imani Oduya in Northwind Ltd' })
        .click();
      await expect(calls(page)).toHaveText([
        'review:ok',
        'review:ok:keep=imani-ltd',
      ]);
      const confirm = dialog.getByRole('button', { name: 'Merge 2 companies' });
      await expect(confirm).toBeEnabled();
      const kept = dialog.getByRole('radio', {
        name: /Imani Oduya in Northwind Ltd/,
      });

      // Tab past the last control wraps to the person kept, and Shift+Tab
      // from there wraps back.
      await confirm.focus();
      await page.keyboard.press('Tab');
      await expect(kept).toBeFocused();
      await page.keyboard.press('Shift+Tab');
      await expect(confirm).toBeFocused();

      // A full lap stops once in each group.
      const stops: string[] = [];
      for (let i = 0; i < 12; i++) {
        await page.keyboard.press('Tab');
        stops.push(
          await page.evaluate(() => {
            const active = document.activeElement;
            const group = active?.closest('[role=radiogroup]');
            return group
              ? `group:${group.getAttribute('aria-label')}`
              : `${active?.tagName}:${active?.textContent?.trim()}`;
          })
        );
      }
      const lap = stops.slice(0, stops.indexOf(stops[0]!, 1));
      expect(lap).toEqual([
        'group:Person to keep for imani@northwind.example',
        'group:Their sharing',
        'group:Person to keep for sam@northwind.example',
        'BUTTON:Back',
        'BUTTON:Merge 2 companies',
      ]);

      // Arrows still move the choice within a group.
      await kept.focus();
      await page.keyboard.press('ArrowUp');
      await expect(
        dialog.getByRole('radio', { name: /Imani Oduya in Northwind Ceramics/ })
      ).toBeChecked();
    });

    test('a group’s choice to stop sharing holds when the group grows between reviews', async ({
      page,
    }) => {
      await open(page, 'kind=company&people=grows');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');

      await press(
        device,
        dialog.locator('label', { hasText: 'Stop sharing it' })
      );
      const stop = dialog.getByRole('radio', { name: 'Stop sharing it' });
      await expect(stop).toBeChecked();

      // Choosing the other Sam reviews again; meanwhile a third Imani was
      // filed with the address, so her group has grown.
      await press(
        device,
        dialog.locator('label', { hasText: 'Samuel Reyes in Northwind Ltd' })
      );
      await expect(calls(page)).toHaveText([
        'review:ok',
        'review:ok:keep=sam-ltd',
      ]);
      await expect(
        dialog
          .getByRole('radiogroup', {
            name: 'Person to keep for imani@northwind.example',
          })
          .getByRole('radio', { name: /Imani O\. in Northwind Ltd/ })
      ).toBeVisible();
      await expect(stop).toBeChecked();
      await stop.scrollIntoViewIfNeeded();
      await page.screenshot({
        path: test.info().outputPath('people-group-grew-stop-kept.png'),
      });

      await press(
        device,
        dialog.getByRole('button', { name: 'Merge 2 companies' })
      );
      await expect(dialog).toBeHidden();
      const log = await calls(page).allTextContents();
      expect(log).toContain(
        'commit:people:imani-ceramics<-imani-ltd,imani-new:stop'
      );
      expect(log).toContain('commit:people:sam-ltd<-sam-ceramics:keep');
    });

    test('a group with an archived person keeps the block until Restore in the review', async ({
      page,
    }) => {
      await open(page, 'kind=company&people=archived');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');

      await expect(
        dialog.getByText('Two people here have the same email address')
      ).toBeVisible();
      await expect(
        dialog.getByText(
          'Restore Imani Oduya to merge them with these companies.'
        )
      ).toBeVisible();
      await expect(
        dialog.getByRole('button', { name: /^Merge \d/ })
      ).toHaveCount(0);
      await page.screenshot({
        path: test.info().outputPath('people-group-blocked.png'),
      });

      // Restore in the review files her back and reviews the merge again.
      await press(
        device,
        dialog.getByRole('button', { name: 'Restore Imani Oduya' })
      );
      await expect(calls(page)).toHaveText([
        'review:ok',
        'restore:imani-ltd:show',
        'review:ok',
      ]);
      await expect(
        dialog.getByRole('heading', {
          name: 'People in more than one of these companies',
        })
      ).toBeVisible();
      await expect(
        dialog.getByRole('button', { name: 'Merge 2 companies' })
      ).toBeEnabled();
      await page.screenshot({
        path: test.info().outputPath('people-group-restored.png'),
      });
    });

    test('a restore refused in the review says so and keeps the block', async ({
      page,
    }) => {
      await open(page, 'kind=company&people=archived&restoreFails=1');
      const dialog = page.getByRole('dialog');
      await reviewKeeping(page, device, 'Northwind Ceramics');

      const restore = dialog.getByRole('button', {
        name: 'Restore Imani Oduya',
      });
      await press(device, restore);
      await expect(
        dialog.getByText('Couldn’t restore Imani Oduya. Try again.')
      ).toBeVisible();
      await expect(calls(page)).toHaveText([
        'review:ok',
        'restore:failed:imani-ltd',
      ]);
      await expect(restore).toBeEnabled();
      if (!device.hasTouch) await expect(restore).toBeFocused();
      await expect(
        dialog.getByRole('button', { name: /^Merge \d/ })
      ).toHaveCount(0);
    });
  });
}
