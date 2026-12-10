import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/settings-navigation/index.html';

async function openFixture(
  page: Page,
  width: number,
  height: number,
  url = fixture
) {
  await page.setViewportSize({ width, height });
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(url);
}

test('closes the narrow navigation overlay and reveals the target when picking a search result', async ({
  page,
}) => {
  await openFixture(page, 390, 844);

  await page.getByRole('button', { name: 'Show navigation' }).click();
  await expect(
    page.getByRole('button', { name: 'Close navigation backdrop' })
  ).toBeVisible();

  await page.getByRole('searchbox').fill('blocked');
  await page.getByRole('button', { name: /^Blocked domains/ }).click();

  await expect(
    page.getByRole('button', { name: 'Close navigation backdrop' })
  ).toHaveCount(0);
  const target = page.locator('[data-settings-target="blocked-domains"]');
  await expect(target).toBeFocused();
  await expect(target).toBeInViewport();
});

for (const reducedMotion of ['no-preference', 'reduce'] as const) {
  test(`closes the narrow overlay on pointer section selection without click-through (${reducedMotion})`, async ({
    page,
  }) => {
    await page.emulateMedia({ reducedMotion });
    await openFixture(page, 390, 844);

    await page.getByRole('button', { name: 'Show navigation' }).click();
    await expect(
      page.getByRole('button', { name: 'Close navigation backdrop' })
    ).toBeVisible();

    await page.getByRole('button', { name: 'CRM', exact: true }).click();

    await expect(
      page.getByRole('button', { name: 'Close navigation backdrop' })
    ).toHaveCount(0);
    await expect(
      page.getByRole('heading', { name: 'CRM', level: 1 })
    ).toBeVisible();
    await expect(page.getByText('Underneath clicks: 0')).toBeVisible();
    await expect(page.locator('[data-settings-panel]')).toBeFocused();
  });
}

test('closes the narrow overlay on keyboard section selection and keeps panel focus', async ({
  page,
}) => {
  await openFixture(page, 390, 844);

  await page.getByRole('button', { name: 'Show navigation' }).click();
  const crmButton = page.getByRole('button', { name: 'CRM', exact: true });
  await crmButton.focus();
  await page.keyboard.press('Enter');

  await expect(
    page.getByRole('button', { name: 'Close navigation backdrop' })
  ).toHaveCount(0);
  await expect(
    page.getByRole('heading', { name: 'CRM', level: 1 })
  ).toBeVisible();
  await expect(page.locator('[data-settings-panel]')).toBeFocused();
});

test('keeps docked navigation open on wide viewports when picking a search result or section', async ({
  page,
}) => {
  await openFixture(page, 1280, 800);

  await expect(
    page.getByRole('button', { name: 'Hide navigation' })
  ).toBeVisible();

  await page.getByRole('searchbox').fill('blocked');
  await page.getByRole('button', { name: /^Blocked domains/ }).click();

  await expect(
    page.getByRole('button', { name: 'Hide navigation' })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Show navigation' })
  ).toHaveCount(0);
  await expect(
    page.locator('[data-settings-target="blocked-domains"]')
  ).toBeFocused();

  await page.getByRole('searchbox').fill('');
  await page.getByRole('button', { name: 'Account', exact: true }).click();

  await expect(
    page.getByRole('heading', { name: 'Account', level: 1 })
  ).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Hide navigation' })
  ).toBeVisible();
});

for (const theme of ['dark', 'light']) {
  test(`keeps typing in launcher search through rollover and focus changes in ${theme} mode`, async ({
    page,
    baseURL,
  }, info) => {
    await page.route('**/*', (route) => {
      const request = route.request();
      const origin = new URL(request.url()).origin;
      return request.method() === 'GET' && origin === baseURL
        ? route.continue()
        : route.abort();
    });
    await page.route('**/launcher-flags', (route) =>
      route.fulfill({ body: 'off' })
    );
    await openFixture(page, 1440, 900, `${fixture}?launcher&theme=${theme}`);

    const workspace = page.locator('[data-launcher-fixture]');
    await expect(workspace).toHaveAttribute('data-launcher-fixture', 'false');
    await expect(page.locator('html')).toHaveAttribute(
      'data-theme-light',
      String(theme === 'light')
    );
    const dialog = page.getByRole('dialog', { name: 'Create New' });
    const search = dialog.getByRole('textbox', {
      name: 'Search create options',
    });

    // Use real key rollover: D goes down before C comes up.
    await page.keyboard.down('c');
    await page.keyboard.down('d');
    await page.keyboard.up('c');
    await page.keyboard.up('d');
    await expect(workspace).toHaveAttribute('data-markdown-creates', '0');
    await expect(dialog).toBeVisible();
    await expect.soft(search).toHaveValue('d', { timeout: 1_000 });

    const toggle = dialog.getByRole('switch', { name: /Search mode/i });
    await toggle.focus();
    await expect(toggle).toBeFocused();
    await page.keyboard.press('o');
    await page.keyboard.press('c');
    await expect.soft(search).toHaveValue('doc', { timeout: 1_000 });

    await dialog.focus();
    await expect(dialog).toBeFocused();
    for (const key of ['u', 'm', 'e', 'n', 't']) {
      await page.keyboard.press(key);
    }
    await expect.soft(search).toHaveValue('document', { timeout: 1_000 });
    await expect.soft(search).toBeFocused({ timeout: 1_000 });
    await expect
      .soft(dialog.getByRole('option', { name: /^Document\b/ }))
      .toBeVisible({ timeout: 1_000 });
    await expect(workspace).toHaveAttribute('data-markdown-creates', '0');
    await page.screenshot({
      path: info.outputPath(`launcher-${theme}-search-keys.png`),
      animations: 'disabled',
    });

    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await page.keyboard.press('c');
    await expect(search).toBeFocused();
    await page.keyboard.press('/');
    await expect(search).toHaveCount(0);
    await page.keyboard.press('d');
    await expect(workspace).toHaveAttribute('data-markdown-creates', '1');
  });

  for (const flags of ['off', 'on', 'late']) {
    test(`opens one usable launcher with C in ${theme} mode (flags ${flags})`, async ({
      page,
    }, info) => {
      const flagsResponse = Promise.withResolvers<void>();
      const layoutResponse = Promise.withResolvers<void>();
      await page.route('**/launcher-flags', async (route) => {
        await flagsResponse.promise;
        await route.fulfill({ body: flags === 'off' ? 'off' : 'on' });
      });
      // Keep the old first-open chunks pending. The fixed launcher can render
      // without either request. When flags arrive during the first open,
      // keep the current menu and apply the new layout on the next open.
      const delayedLayout =
        flags === 'off' ? 'DetailsLauncher' : 'CarouselLauncher';
      const layoutRequest = new RegExp(
        `/${delayedLayout}(?:-[^/]+)?\\.[jt]sx?(?:\\?|$)`
      );
      await page.route(layoutRequest, async (route) => {
        await layoutResponse.promise;
        await route.continue();
      });

      if (flags !== 'late') flagsResponse.resolve();

      try {
        await openFixture(
          page,
          1440,
          900,
          `${fixture}?launcher&theme=${theme}`
        );
        const workspace = page.locator('[data-launcher-fixture]');
        await expect(workspace).toHaveAttribute(
          'data-launcher-fixture',
          flags === 'late' ? 'pending' : String(flags === 'on')
        );
        await expect(page.locator('html')).toHaveAttribute(
          'data-theme-light',
          String(theme === 'light')
        );
        const dialog = page.getByRole('dialog', { name: 'Create New' });
        await expect(dialog).toBeHidden();
        const search = dialog.getByRole('textbox', {
          name: 'Search create options',
        });
        const details = dialog.getByRole('listbox', { name: 'Create options' });
        const carousel = dialog.getByRole('button', {
          name: 'Next create option',
        });
        const pane = '.create-menu-pane';
        const fallback = '[data-launcher-fallback], [aria-busy="true"]';

        await page.evaluate(
          ({ pane, fallback }) => {
            const root = document.documentElement;
            const sample = () => {
              const count = document.querySelectorAll(pane).length;
              root.dataset.launcherMaxPanes = String(
                Math.max(count, Number(root.dataset.launcherMaxPanes ?? 0))
              );
              if (document.querySelector(fallback)) {
                root.dataset.launcherSawFallback = 'true';
              }
            };
            new MutationObserver(sample).observe(document.body, {
              childList: true,
              subtree: true,
            });
            sample();
          },
          { pane, fallback }
        );

        await page.keyboard.press('c');
        await expect(dialog).toBeVisible();
        if (flags === 'late') {
          await expect(details).toBeVisible();
          await search.evaluate((input) => {
            input.setAttribute('data-first-launcher-input', '');
          });
        }
        await page.screenshot({
          path: info.outputPath(`launcher-${theme}-${flags}-first-open.png`),
          animations: 'disabled',
        });
        await expect
          .soft(dialog.locator(pane))
          .toHaveCount(1, { timeout: 1_000 });
        await expect
          .soft(dialog.locator(fallback))
          .toHaveCount(0, { timeout: 1_000 });
        await expect.soft(search).toBeFocused({ timeout: 1_000 });
        await expect
          .soft(flags === 'on' ? carousel : details)
          .toBeVisible({ timeout: 1_000 });
        await page.keyboard.type('document');
        await expect.soft(search).toHaveValue('document', { timeout: 1_000 });
        await expect
          .soft(
            flags === 'on'
              ? dialog.getByRole('button', { name: 'Create Document' })
              : details.getByRole('option', { name: /^Document\b/ })
          )
          .toBeVisible({ timeout: 1_000 });
        if (flags === 'late') {
          const change = Promise.race([
            page.waitForRequest(layoutRequest),
            page.locator('[data-launcher-fixture="true"]').waitFor({
              state: 'attached',
            }),
          ]);
          flagsResponse.resolve();
          await change;
          await page.screenshot({
            path: info.outputPath(`launcher-${theme}-late-flags-arrived.png`),
            animations: 'disabled',
          });
          await expect
            .soft(dialog.locator(pane))
            .toHaveCount(1, { timeout: 1_000 });
          await expect
            .soft(dialog.locator(fallback))
            .toHaveCount(0, { timeout: 1_000 });
          layoutResponse.resolve();
          await expect(workspace).toHaveAttribute(
            'data-launcher-fixture',
            'true'
          );
          await expect.soft(details).toBeVisible({ timeout: 1_000 });
          await expect.soft(carousel).toBeHidden({ timeout: 1_000 });
          const firstInput = dialog.locator('[data-first-launcher-input]');
          await expect.soft(firstInput).toBeFocused({ timeout: 1_000 });
          await expect
            .soft(firstInput)
            .toHaveValue('document', { timeout: 1_000 });
        } else {
          layoutResponse.resolve();
          await expect(flags === 'off' ? details : carousel).toBeVisible();
        }

        await page.keyboard.press('Escape');
        await expect(page.locator(pane)).toHaveCount(0);
        if (flags === 'late') {
          await page.keyboard.press('c');
          await expect(carousel).toBeVisible();
          await expect(search).toBeFocused();
          await expect(search).toHaveValue('');
          await page.screenshot({
            path: info.outputPath(`launcher-${theme}-late-reopen.png`),
            animations: 'disabled',
          });
          await page.keyboard.press('Escape');
          await expect(page.locator(pane)).toHaveCount(0);
        }
        await expect(page.locator('html')).toHaveAttribute(
          'data-launcher-max-panes',
          '1'
        );
        expect(
          await page.locator('html').getAttribute('data-launcher-saw-fallback')
        ).toBeNull();
      } finally {
        flagsResponse.resolve();
        layoutResponse.resolve();
      }
    });
  }
}
