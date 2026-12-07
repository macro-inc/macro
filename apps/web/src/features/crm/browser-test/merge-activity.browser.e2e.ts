import { expect, type Locator, type Page, test } from '@playwright/test';

// A cold Vite server compiles the app's shared modules for the first page.
test.setTimeout(120_000);

// How much of an element shows: the row clips what runs past it, so only the
// part left of every box that clips it is seen.
function shownOf(element: Element) {
  let visibleRight = Number.POSITIVE_INFINITY;
  for (
    let box = element.parentElement;
    box && !box.hasAttribute('data-activity-row');
    box = box.parentElement
  ) {
    if (getComputedStyle(box).overflowX !== 'visible') {
      visibleRight = Math.min(visibleRight, box.getBoundingClientRect().right);
    }
  }
  const own = element.getBoundingClientRect();
  return {
    width: own.width,
    visible: Math.max(0, Math.min(own.right, visibleRight) - own.left),
    clipped: element.scrollWidth > element.clientWidth,
    inside: own.right <= visibleRight + 0.5,
  };
}

// A row fits its record to the line on the frame after the line resizes.
function nextFrame(page: Page) {
  return page.evaluate(
    () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      )
  );
}

// The line keeps the person's whole icon and at least `letters` px of the name.
async function expectPersonShown(row: Locator, letters: number, label = '') {
  const name = row.getByText('Sam Rivera');
  const icon = await name
    .locator('xpath=preceding-sibling::*[1]')
    .evaluate(shownOf);
  expect(
    icon.visible,
    `${label}the person's icon shows whole`
  ).toBeGreaterThanOrEqual(icon.width - 0.5);
  expect(
    (await name.evaluate(shownOf)).visible,
    `${label}the person keeps its first letters`
  ).toBeGreaterThanOrEqual(letters);
}

// Words of an Activity line that draw over the next one, left to right.
function overlapsOf(row: Element) {
  const words = [...row.querySelectorAll('span, time')].filter(
    (element) =>
      element.children.length === 0 &&
      element.textContent?.trim() &&
      !element.classList.contains('sr-only')
  );
  const shown = words
    .map((element) => {
      let visibleRight = Number.POSITIVE_INFINITY;
      for (
        let box = element.parentElement;
        box && box !== row;
        box = box.parentElement
      ) {
        if (getComputedStyle(box).overflowX !== 'visible') {
          visibleRight = Math.min(
            visibleRight,
            box.getBoundingClientRect().right
          );
        }
      }
      const own = element.getBoundingClientRect();
      return {
        text: element.textContent!.trim(),
        left: own.left,
        right: Math.min(own.right, visibleRight),
      };
    })
    .filter((word) => word.right - word.left > 0.5);
  return shown.flatMap((word, index) => {
    const next = shown[index + 1];
    return next && word.right > next.left + 0.5
      ? [`${word.text} over ${next.text}`]
      : [];
  });
}

const REGIONS = [
  'North America enterprise accounts',
  'Europe and Middle East mid-market',
  'Asia Pacific channel partners',
  'Latin America direct sales through regional distributors',
];

const DEVICES = [
  { name: 'desktop', width: 1280, height: 800, hasTouch: false },
  { name: 'phone', width: 390, height: 844, hasTouch: true },
] as const;

for (const device of DEVICES) {
  test.describe(device.name, () => {
    // A phone's screen is narrow already; a desktop's is narrow in a split.
    const narrowScreen = device.hasTouch
      ? 'Activity screen'
      : 'Activity screen in a narrow split';
    test.use({
      viewport: { width: device.width, height: device.height },
      hasTouch: device.hasTouch,
    });

    test('a merge in Activity shows the whole address that tells namesakes apart', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page
        .getByRole('region', { name: 'Activity', exact: true })
        .locator('[data-activity-action="record-merged"]');
      await expect(row).toContainText(
        'merged Robin Okafor (r.okafor.namesake@mail.example.com) into this',
        { timeout: 30_000 }
      );
      const phrase = row.getByText(/merged Robin Okafor/);
      const clipped = await phrase.evaluate(
        (element) =>
          element.scrollWidth > element.clientWidth ||
          element.scrollHeight > element.clientHeight
      );
      expect(clipped, 'the line wraps instead of cutting the address').toBe(
        false
      );
      const panel = await page
        .getByRole('region', { name: 'Activity', exact: true })
        .boundingBox();
      const box = await phrase.boundingBox();
      expect(box!.x + box!.width).toBeLessThanOrEqual(panel!.x + panel!.width);
      await expect(row.locator('time')).toBeVisible();
      const dropped = page.locator('[data-activity-merge-dropped] li');
      await expect(dropped).toContainText(
        'dropped from Robin Okafor (r.okafor.namesake@mail.example.com)'
      );
      const droppedClipped = await dropped.evaluate(
        (element) =>
          element.scrollWidth > element.clientWidth ||
          element.scrollHeight > element.clientHeight
      );
      expect(
        droppedClipped,
        'the dropped value wraps instead of cutting the address'
      ).toBe(false);
      await page.screenshot({
        path: test.info().outputPath('merge-activity.png'),
      });
    });

    test('the Activity screen names the CRM person or company each row is on', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const screen = page.getByRole('region', {
        name: 'Activity screen',
        exact: true,
      });
      const change = screen
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Expected Story Points' });
      await expect(change.getByText('Sam Rivera')).toBeVisible({
        timeout: 30_000,
      });
      await expect(change.getByText('on', { exact: true })).toBeVisible();
      const merge = screen.locator('[data-activity-action="record-merged"]');
      await expect(merge).toContainText('merged Old Co');
      await expect(merge.getByText('into', { exact: true })).toBeVisible();
      await expect(merge.getByText('Acme')).toBeVisible();
      await expect(merge).not.toContainText('into this');
      await page.screenshot({
        path: test.info().outputPath('screen-names-records.png'),
      });
    });

    test('a property change in Activity shows its new value, its name giving way first', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page
        .getByRole('region', { name: 'Activity', exact: true })
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Expected Story Points' });
      await expect(row).toContainText('2 changes', { timeout: 30_000 });
      const value = row.getByText('3', { exact: true });
      const shown = await value.evaluate(shownOf);
      expect(shown.width, 'the new value keeps its width').toBeGreaterThan(0);
      expect(shown.clipped, 'the new value is not cut').toBe(false);
      expect(shown.inside, 'the new value is inside the row').toBe(true);
      const name = row.getByText('Expected Story Points', { exact: true });
      expect(
        await name.evaluate(
          (element) => element.scrollWidth > element.clientWidth
        ),
        'the property name gives way'
      ).toBe(true);
    });

    test('a change to several long options in the side panel lists them under its line', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const panel = page.getByRole('region', { name: 'Activity', exact: true });
      const row = panel
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Regions covered' });
      await expect(
        row.getByText('Regions covered', { exact: true })
      ).toBeVisible({ timeout: 30_000 });
      await expect(row).toContainText('4 changes');
      await expect(row.getByText(REGIONS[0], { exact: true })).toHaveCount(0);
      const values = panel
        .locator('[data-activity-property-values]')
        .filter({ hasText: REGIONS[3] });
      await expect(values).toContainText('to');
      await expect(values).not.toContainText('from');
      const edge = await panel.boundingBox();
      for (const region of REGIONS) {
        const option = values.getByText(region, { exact: true });
        await expect(option).toBeVisible();
        expect(
          await option.evaluate(
            (element) => element.scrollWidth > element.clientWidth
          ),
          `${region} shows whole`
        ).toBe(false);
        const box = await option.boundingBox();
        expect(box!.x + box!.width).toBeLessThanOrEqual(edge!.x + edge!.width);
      }
      await page.screenshot({
        path: test.info().outputPath('several-options-panel.png'),
      });
    });

    test('adding one option to several in the side panel lists both sides under its line', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const panel = page.getByRole('region', { name: 'Activity', exact: true });
      const values = panel
        .locator('[data-activity-property-values]')
        .filter({ hasText: 'Urgent' });
      await expect(values).toContainText('from', { timeout: 30_000 });
      await expect(values).toContainText('to');
      await expect(values.getByText('Bug', { exact: true })).toHaveCount(2);
      await expect(values.getByText('Urgent', { exact: true })).toHaveCount(1);
    });

    test('a change to several long options on the Activity screen shows the first and how many more', async ({
      page,
    }) => {
      test.skip(device.hasTouch, 'a phone lists them under the line');
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const screen = page.getByRole('region', {
        name: 'Activity screen',
        exact: true,
      });
      const row = screen
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Regions covered' });
      await expect(row).toContainText('4 changes', { timeout: 30_000 });
      const first = row.getByText(REGIONS[0], { exact: true });
      await expect(first).toBeVisible({ timeout: 30_000 });
      const firstShown = await first.evaluate(shownOf);
      expect(
        firstShown.visible,
        'the first option shows its first letters'
      ).toBeGreaterThanOrEqual(20);
      const more = row.getByText('+3', { exact: true });
      await expect(more).toBeVisible();
      const moreShown = await more.evaluate(shownOf);
      expect(moreShown.clipped, 'the count is not cut').toBe(false);
      expect(moreShown.inside, 'the count is inside the row').toBe(true);
      const named = await row
        .getByText(REGIONS.slice(1).join(', '))
        .boundingBox();
      expect(
        named!.width,
        'the other options are named for screen readers'
      ).toBeLessThanOrEqual(1);
      await more.hover();
      await expect(page.getByRole('tooltip')).toHaveText(REGIONS.join(', '));
      await page.screenshot({
        path: test.info().outputPath('several-options-screen.png'),
      });
      await page.mouse.move(0, 0);
      await expect(page.getByRole('tooltip')).toHaveCount(0);
      for (let press = 0; press < 40; press++) {
        await page.keyboard.press('Tab');
        const focused = await page.evaluate(
          () => document.activeElement?.textContent ?? ''
        );
        if (focused.includes('+3')) break;
      }
      await expect(
        page.locator(':focus'),
        'the count is reachable by keyboard'
      ).toContainText('+3');
      await expect(page.getByRole('tooltip')).toHaveText(REGIONS.join(', '));
    });

    test('a narrow Activity screen lists several long options under the line', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const screen = page.getByRole('region', {
        name: narrowScreen,
        exact: true,
      });
      const row = screen
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Regions covered' });
      await expect(row).toContainText('4 changes', { timeout: 30_000 });
      await expect(row.getByText(REGIONS[0], { exact: true })).toHaveCount(0);
      await expect(row.getByText('Sam Rivera')).toBeVisible();
      const values = screen
        .locator('[data-activity-property-values]')
        .filter({ hasText: REGIONS[3] });
      const edge = await screen.boundingBox();
      for (const region of REGIONS) {
        const option = values.getByText(region, { exact: true });
        await expect(option).toBeVisible();
        expect(
          await option.evaluate(
            (element) => element.scrollWidth > element.clientWidth
          ),
          `${region} shows whole`
        ).toBe(false);
        const box = await option.boundingBox();
        expect(box!.x + box!.width).toBeLessThanOrEqual(edge!.x + edge!.width);
      }
      await page.screenshot({
        path: test.info().outputPath('several-options-narrow-screen.png'),
      });
    });

    test('a property change on a narrow Activity screen lists its value under the line and keeps the person', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page
        .getByRole('region', { name: narrowScreen, exact: true })
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Expected Story Points' });
      await expect(row).toContainText('2 changes', { timeout: 30_000 });
      await expect(row.getByText('3', { exact: true })).toHaveCount(0);
      const values = row
        .locator('xpath=following-sibling::*[1]')
        .locator('[data-activity-property-values]');
      await expect(values.getByText('3', { exact: true })).toBeVisible();
      const name = row.getByText('Expected Story Points', { exact: true });
      expect(
        await name.evaluate(
          (element) => element.scrollWidth > element.clientWidth
        ),
        'the property name gives way'
      ).toBe(true);
      await expectPersonShown(row, 20);
      await page.screenshot({
        path: test.info().outputPath('single-value-screen.png'),
      });
    });

    test('a long single option on a narrow Activity screen is listed whole under the line, which keeps the person', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const feed = page.getByRole('region', {
        name: narrowScreen,
        exact: true,
      });
      const row = feed
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Expected renewal stage this quarter' });
      const value = row
        .locator('xpath=following-sibling::*[1]')
        .getByText('Negotiation underway', { exact: true });
      await expect(value).toBeVisible({ timeout: 30_000 });
      // Below 390px the line can't hold every floor, so it clips at its edge.
      for (const [width, letters] of [
        [390, 20],
        [360, 0],
      ]) {
        await feed.evaluate((element, px) => {
          (element as HTMLElement).style.width = `${px}px`;
        }, width);
        await expect
          .poll(() => feed.evaluate((element) => element.clientWidth))
          .toBe(width);
        expect(
          await value.evaluate(
            (element) => element.scrollWidth > element.clientWidth
          ),
          `${width}px: the option shows whole`
        ).toBe(false);
        const edge = await feed.boundingBox();
        const box = await value.boundingBox();
        expect(box!.x + box!.width).toBeLessThanOrEqual(edge!.x + edge!.width);
        await expectPersonShown(row, letters, `${width}px: `);
        expect(
          (await row.getByText('Sam Rivera').evaluate(shownOf)).clipped,
          `${width}px: the person's name ends in an ellipsis`
        ).toBe(true);
        expect(
          await row.evaluate(overlapsOf),
          `${width}px: no word draws over the next`
        ).toEqual([]);
      }
    });

    test('no line on the Activity screens or cards draws one word over another', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      await expect(
        page.locator('[data-activity-action="property-changed"]').first()
      ).toBeVisible({ timeout: 30_000 });
      const widths: Record<string, number[]> = {
        'Activity screen': [],
        'Activity screen in a narrow split': [400, 360, 320, 300],
        'Activity card': [340, 300, 260],
      };
      for (const [name, steps] of Object.entries(widths)) {
        const feed = page.getByRole('region', { name, exact: true });
        for (const width of steps.length > 0 ? steps : [undefined]) {
          if (width !== undefined) {
            await feed.evaluate((element, px) => {
              (element as HTMLElement).style.width = `${px}px`;
            }, width);
            await expect
              .poll(() => feed.evaluate((element) => element.clientWidth))
              .toBeLessThanOrEqual(width);
          }
          for (const row of await feed.locator('[data-activity-row]').all()) {
            expect(
              await row.evaluate(overlapsOf),
              `${name} at ${width ?? 'full'} width: ${await row.innerText()}`
            ).toEqual([]);
          }
        }
      }
    });

    test('a cut record name on a narrow Activity screen ends in an ellipsis, its count shortening on a phone', async ({
      page,
    }) => {
      // Tall enough that the narrow feed is on screen for its screenshots.
      await page.setViewportSize({ width: device.width, height: 2400 });
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      await expect(
        page.locator('[data-activity-action="property-changed"]').first()
      ).toBeVisible({ timeout: 30_000 });
      const widths: Record<string, number[]> = {
        'Activity screen in a narrow split': [400, 390, 375, 360],
      };
      for (const [name, steps] of Object.entries(widths)) {
        const feed = page.getByRole('region', { name, exact: true });
        for (const width of steps) {
          await feed.evaluate((element, px) => {
            (element as HTMLElement).style.width = `${px}px`;
          }, width);
          await expect
            .poll(() => feed.evaluate((element) => element.clientWidth))
            .toBeLessThanOrEqual(width);
          await nextFrame(page);
          const rows = feed
            .locator('[data-activity-action="property-changed"]')
            .filter({ hasText: 'Sam Rivera' });
          expect(await rows.count()).toBeGreaterThan(0);
          for (const row of await rows.all()) {
            const label = `${name} at ${width}px, ${await row.innerText()}: `;
            const shown = await row.getByText('Sam Rivera').evaluate(shownOf);
            expect(
              shown.inside,
              `${label}the person's name, or its ellipsis when cut, ends inside the line`
            ).toBe(true);
            expect(
              shown.width,
              `${label}the person's name has room for its ellipsis`
            ).toBeGreaterThanOrEqual(10);
            await expectPersonShown(row, 0, label);
          }
          const run = rows.filter({ hasText: 'Regions covered' });
          const short = run.getByText('×4', { exact: true });
          const words = run.getByText('4 changes', { exact: true });
          if (width >= 400) {
            await expect(
              short,
              `${width}px: a line with room keeps the count's words`
            ).toBeHidden();
          }
          if (width <= 375) {
            await expect(
              short,
              `${width}px: the count drops its word for the record's ellipsis`
            ).toBeVisible();
            expect(
              (await words.evaluate(shownOf)).width,
              `${width}px: the count's words stay for screen readers only`
            ).toBeLessThanOrEqual(1);
          }
          const spoken = await run.ariaSnapshot();
          expect(
            spoken,
            `${width}px: screen readers hear the count's words`
          ).toContain('4 changes');
          expect(spoken).not.toContain('×4');
          await feed.screenshot({
            path: test.info().outputPath(`cut-record-names-${width}.png`),
          });
        }
      }
    });

    test("a change to a deleted property keeps 'a property' whole until the person is down to its icon and the count to its number", async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const feed = page.getByRole('region', {
        name: 'Activity screen',
        exact: true,
      });
      const row = feed
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'a property' });
      await expect(row).toContainText('2 changes', { timeout: 30_000 });
      for (const [width, whole, words] of [
        [440, true, true],
        [390, true, false],
        [360, false, false],
      ] as const) {
        await feed.evaluate((element, px) => {
          (element as HTMLElement).style.width = `${px}px`;
        }, width);
        await expect
          .poll(() => feed.evaluate((element) => element.clientWidth))
          .toBe(width);
        await nextFrame(page);
        const phrase = await row
          .getByText('a property', { exact: true })
          .evaluate(shownOf);
        const person = await row.getByText('Sam Rivera').evaluate(shownOf);
        await expectPersonShown(row, 0, `${width}px: `);
        expect(
          person.inside,
          `${width}px: the person's name, or its ellipsis, ends inside the line`
        ).toBe(true);
        expect(
          person.width,
          `${width}px: the person's name has room for its ellipsis`
        ).toBeGreaterThanOrEqual(10);
        expect(person.clipped, `${width}px: the person gives way first`).toBe(
          true
        );
        expect(
          phrase.clipped,
          whole
            ? `${width}px: 'a property' keeps its words`
            : `${width}px: 'a property' shortens once the person is down to its icon`
        ).toBe(!whole);
        await expect(
          row.getByText('×2', { exact: true }),
          words
            ? `${width}px: the count keeps its words`
            : `${width}px: the count drops its word before 'a property' shortens`
        ).toBeVisible({ visible: !words });
      }
    });

    test("a person's short name stays whole on a narrow Activity screen, the property's name making room", async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const feed = page.getByRole('region', {
        name: 'Activity screen for a short name',
        exact: true,
      });
      const row = feed.locator('[data-activity-action="property-changed"]');
      await expect(row).toContainText('Li', { timeout: 30_000 });
      // Down to 320px the property's name has room to give; past that the line clips.
      for (const width of [400, 360, 340, 320]) {
        await feed.evaluate((element, px) => {
          (element as HTMLElement).style.width = `${px}px`;
        }, width);
        await expect
          .poll(() => feed.evaluate((element) => element.clientWidth))
          .toBe(width);
        await nextFrame(page);
        const person = await row
          .getByText('Li', { exact: true })
          .evaluate(shownOf);
        expect(
          person.inside && !person.clipped,
          `${width}px: the person's name shows whole inside the line`
        ).toBe(true);
      }
    });

    test('screen readers hear an Activity row without its dots', async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const rows = page
        .getByRole('region', { name: 'Activity screen', exact: true })
        .locator('[data-activity-action]');
      await expect(rows.first()).toBeVisible({ timeout: 30_000 });
      for (const row of await rows.all()) {
        const spoken = await row.ariaSnapshot();
        expect(spoken, `${spoken}: the row is read`).toContain('You');
        expect(spoken, `${spoken}: the dots are not read`).not.toContain('·');
      }
    });

    test('adding one option to several on the Activity screen names the one added', async ({
      page,
    }) => {
      test.skip(device.hasTouch, 'a phone lists both sides under the line');
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page
        .getByRole('region', { name: 'Activity screen', exact: true })
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Tags' });
      const added = row.getByText('Urgent', { exact: true });
      await expect(added).toBeVisible({ timeout: 30_000 });
      const shown = await added.evaluate(shownOf);
      expect(shown.visible, 'the added option shows').toBeGreaterThanOrEqual(
        20
      );
      await expect(row.getByText('+1', { exact: true })).toBeVisible();
      const before = await row.getByText('Bug', { exact: true }).all();
      expect(
        before,
        'the option already there shows once, before'
      ).toHaveLength(1);
    });

    test("an Activity card keeps the record's icon and first letters beside several long options", async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const card = page.getByRole('region', { name: 'Activity card' });
      const row = card
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Regions covered' });
      const first = row.getByText(REGIONS[0], { exact: true });
      await expect(first).toBeVisible({ timeout: 30_000 });
      await card.evaluate((element) => {
        (element as HTMLElement).style.maxWidth = '480px';
        (element as HTMLElement).style.width = '480px';
      });
      await expect
        .poll(() => card.evaluate((element) => element.clientWidth))
        .toBeLessThanOrEqual(480);
      const name = row.getByText('Regions covered', { exact: true });
      expect(
        await name.evaluate(
          (element) => element.scrollWidth > element.clientWidth
        ),
        'the property name gives way first'
      ).toBe(true);
      await expectPersonShown(row, 40);
      expect(
        (await first.evaluate(shownOf)).visible,
        'the first option keeps its first letters'
      ).toBeGreaterThanOrEqual(20);
      await page.screenshot({
        path: test.info().outputPath('record-beside-options-card.png'),
      });
    });

    test("an Activity card too narrow for several options keeps the first one's letters", async ({
      page,
    }) => {
      await page.routeWebSocket('**', (socket) => socket.close());
      await page.route('https://**', (route) => route.abort());
      await page.route('**/__macro_dev/**', (route) => route.abort());
      await page.goto('/src/features/crm/browser-test/merge-activity.html');
      const row = page
        .getByRole('region', { name: 'Activity card' })
        .locator('[data-activity-action="property-changed"]')
        .filter({ hasText: 'Regions covered' });
      const first = row.getByText(REGIONS[0], { exact: true });
      await expect(first).toBeVisible({ timeout: 30_000 });
      const shown = await first.evaluate(shownOf);
      expect(
        shown.visible,
        'the first option keeps its first letters'
      ).toBeGreaterThanOrEqual(20);
      await page.screenshot({
        path: test.info().outputPath('several-options-card.png'),
      });
    });
  });
}
