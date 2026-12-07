import { expect, type Page, test } from '@playwright/test';

// The fixture's model: long enough to overflow any phone composer.
const MODEL_NAME =
  'Claude Opus 5.5 Extended Thinking Preview (OpenRouter, 1M context)';

// The Agents view's `ChatSessionInput`, a session block's `AgentInput`, and
// that block on a custom agent, whose trigger names the agent before the model.
const COMPOSERS = [
  { name: 'Agents view session', query: '' },
  { name: 'session block', query: 'block' },
  { name: 'custom agent session block', query: 'block&agent' },
];

/** Phones at each common width; tablets whole and as a narrow split. */
function widths(project: string) {
  if (project === 'phone') return [320, 375, 390, 430];
  if (project === 'tablet') return [500, 768];
  return [1280];
}

async function open(page: Page, query: string) {
  // Never reach a real service: the fixture's selector state is static.
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.goto(`/session-composer.html?${query}`);
  // Touch composers show their controls once the editor has had focus.
  await page.getByRole('textbox').click();
}

/**
 * The control must sit wholly inside the composer and the viewport. Retried:
 * the composers settle their layout from a resize observer after a resize.
 */
async function expectInside(page: Page, name: 'Send' | 'Stop') {
  const control = page.getByRole('button', { name, exact: true });
  await expect(control).toBeVisible();
  await expect(async () => {
    const box = await control.boundingBox();
    const host = await page.getByTestId('composer-host').boundingBox();
    const viewport = page.viewportSize();
    if (!box || !host || !viewport) throw new Error('No layout');
    expect(box.x).toBeGreaterThanOrEqual(host.x);
    expect(box.x + box.width).toBeLessThanOrEqual(host.x + host.width);
    expect(box.x + box.width).toBeLessThanOrEqual(viewport.width);
  }).toPass({ timeout: 5_000 });
}

for (const composer of COMPOSERS) {
  test(`a long model name keeps Send and Stop inside the ${composer.name} composer`, async ({
    page,
  }, info) => {
    const trigger = page.getByRole('button', {
      name: 'Choose an agent or model',
    });
    const label = trigger.getByText(MODEL_NAME, { exact: true });

    await open(page, composer.query);
    for (const width of widths(info.project.name)) {
      await page.setViewportSize({ width, height: 800 });
      expect(await page.evaluate(() => innerWidth)).toBe(width);
      await expectInside(page, 'Send');
      // The name gives up the room, ending in an ellipsis, and stays inside
      // its trigger rather than painting over the controls beside it.
      await expect
        .poll(() =>
          label.evaluate((element) => element.scrollWidth > element.clientWidth)
        )
        .toBe(true);
      const labelBox = await label.boundingBox();
      const triggerBox = await trigger.boundingBox();
      if (!labelBox || !triggerBox) throw new Error('No layout');
      expect(labelBox.x + labelBox.width).toBeLessThanOrEqual(
        triggerBox.x + triggerBox.width
      );
      await page.screenshot({
        path: info.outputPath(
          `${composer.query.replace('&', '-') || 'chat'}-${width}.png`
        ),
      });
    }

    await open(page, `${composer.query}&busy`);
    for (const width of widths(info.project.name)) {
      await page.setViewportSize({ width, height: 800 });
      await expectInside(page, 'Stop');
    }
  });
}

// AI usage beside the model control, and on desktop the notice above the
// composer once it runs low or out (the fixtures' `?usage`; `&light` for the
// light theme). Touch shows only the ring, which opens a dialog.
const USAGE_LEVELS = [
  {
    level: 'ok',
    query: '',
    meter: /^AI usage: 40% of this month used/,
    used: '40% of this month used',
  },
  {
    level: 'low',
    query: 'usage=low',
    meter: /^AI usage: 85% of this month used/,
    used: '85% of this month used',
    full: "You've used 85% of your monthly limit",
    short: 'Low usage',
  },
  {
    level: 'out',
    query: 'usage=out',
    meter: /^Out of AI credits/,
    used: 'Out of AI credits',
    full: 'Out of AI credits',
    short: 'Out of usage',
  },
] as const;
const THEMES = ['dark', 'light'] as const;
const WARNINGS = [USAGE_LEVELS[1], USAGE_LEVELS[2]] as const;

/**
 * The notice is one plain line: its text is the sentence or its short form,
 * shown whole, never wrapped and never cut, with View usage while it fits.
 */
async function expectOneLineNotice(
  page: Page,
  usage: { full: string; short: string }
) {
  const notice = page.getByTestId('chat-usage-notice');
  await expect(notice).toBeVisible();
  await expect(async () => {
    const shown = await notice.evaluate((element) => {
      const text = element.querySelector<HTMLElement>('span.truncate');
      if (!text) throw new Error('No notice text');
      const style = getComputedStyle(element);
      return {
        fit: element.dataset.fit,
        text: text.textContent,
        cut: text.scrollWidth > text.clientWidth,
        lines:
          text.getBoundingClientRect().height /
          parseFloat(getComputedStyle(text).lineHeight),
        // No bubble: nothing painted behind or around the line.
        background: style.backgroundColor,
        border: style.borderTopWidth,
      };
    });
    expect(shown.text).toBe(shown.fit === 'full' ? usage.full : usage.short);
    expect(shown.cut).toBe(false);
    expect(shown.lines).toBeLessThan(1.5);
    expect(shown.background).toBe('rgba(0, 0, 0, 0)');
    expect(shown.border).toBe('0px');
    const link = notice.getByRole('button', { name: 'View usage' });
    expect(await link.count()).toBe(shown.fit === 'short-alone' ? 0 : 1);
  }).toPass({ timeout: 5_000 });
}

/**
 * Touch: no notice line; pressing the ring opens a dialog that says how much
 * is used, and closing it leaves the composer open with the ring focused.
 */
async function expectUsageDialog(
  page: Page,
  usage: { meter: RegExp; used: string },
  shot?: string
) {
  await expect(page.getByTestId('chat-usage-notice')).toHaveCount(0);
  const ring = page.getByRole('button', { name: usage.meter });
  await ring.click();
  const dialog = page.getByRole('dialog', { name: 'AI usage' });
  await expect(dialog).toBeVisible();
  await expect(dialog.getByText(usage.used, { exact: true })).toBeVisible();
  await expect(
    dialog.getByRole('button', { name: 'View usage' })
  ).toBeVisible();
  // Closing before the phone's drawer has slid all the way up wedges the
  // drawer library in its closing state; a person can't be that fast.
  await expect
    .poll(() =>
      dialog.evaluate(
        (element) =>
          !element.hasAttribute('data-transitioning') &&
          new DOMMatrix(getComputedStyle(element).transform).m42 === 0
      )
    )
    .toBe(true);
  if (shot) await page.screenshot({ path: shot });
  // The dialog keeps a composer that collapses on blur open.
  const collapsed = page.locator('[data-composer-collapsed]');
  await expect(collapsed).toHaveCount(0);
  await page.keyboard.press('Escape');
  await expect(dialog).toHaveCount(0);
  await expect(collapsed).toHaveCount(0);
  await expect(ring).toBeFocused();
}

for (const composer of COMPOSERS.slice(0, 2)) {
  test(`the ${composer.name} composer shows AI usage and warns as it runs out`, async ({
    page,
  }, info) => {
    test.setTimeout(150_000);
    for (const usage of USAGE_LEVELS) {
      for (const theme of usage.level === 'ok' ? ['dark'] : THEMES) {
        await open(
          page,
          `${composer.query}&${usage.query}${theme === 'light' ? '&light' : ''}`
        );
        for (const width of widths(info.project.name)) {
          await page.setViewportSize({ width, height: 800 });
          const meter = page.getByRole('button', { name: usage.meter });
          await expect(meter).toBeVisible();
          await expect(meter).toHaveAttribute('data-usage-level', usage.level);
          const notice = page.getByTestId('chat-usage-notice');
          if (info.project.name !== 'desktop')
            await expectUsageDialog(page, usage);
          else if (usage.level === 'ok') await expect(notice).toHaveCount(0);
          else {
            await expectOneLineNotice(page, usage);
            // A desktop composer has room for the whole sentence.
            await expect(notice).toHaveAttribute('data-fit', 'full');
          }
          // The meter never pushes Send out of the composer.
          await expectInside(page, 'Send');
          await page.screenshot({
            path: info.outputPath(
              `usage-${usage.level}-${theme}-${composer.query || 'chat'}-${width}.png`
            ),
          });
        }
      }
    }
  });
}

// The new-conversation composer (Home and the Agents page; the phone's
// floating accessory composer on touch) shows usage the same way.
test('the new-conversation composer shows AI usage running low or out', async ({
  page,
}, info) => {
  test.setTimeout(150_000);
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  const touch = info.project.name !== 'desktop';
  for (const usage of WARNINGS) {
    for (const theme of THEMES) {
      await page.goto(
        `/?${touch ? 'compact&' : ''}${usage.query}${theme === 'light' ? '&light' : ''}`
      );
      if (!touch) await expectOneLineNotice(page, usage);
      // Touch shows the composer's controls once the editor has had focus.
      await page.getByRole('textbox').first().click();
      await expect(
        page.getByRole('button', { name: usage.meter })
      ).toBeVisible();
      if (touch) {
        // The ring alone, with no line above the composer.
        await page.screenshot({
          path: info.outputPath(
            `usage-ring-${usage.level}-${theme}-new-chat-${info.project.name}.png`
          ),
        });
        await expectUsageDialog(
          page,
          usage,
          info.outputPath(
            `usage-dialog-${usage.level}-${theme}-new-chat-${info.project.name}.png`
          )
        );
      }
      await page.screenshot({
        path: info.outputPath(
          `usage-${usage.level}-${theme}-new-chat-${info.project.name}.png`
        ),
      });
    }
  }
});

// Narrower than any phone: the line still never wraps, giving up the
// sentence and then View usage rather than a second line.
test('the usage notice shortens instead of wrapping in a narrow composer', async ({
  page,
}, info) => {
  test.skip(info.project.name !== 'desktop', 'Touch shows no notice.');
  await open(page, 'block&usage=low');
  for (const width of [240, 200, 160]) {
    await page.setViewportSize({ width, height: 800 });
    await expectOneLineNotice(page, WARNINGS[0]);
  }
  await expect(page.getByTestId('chat-usage-notice')).toHaveAttribute(
    'data-fit',
    /short/
  );
});
