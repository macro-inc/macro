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

// AI usage beside the model control, and the notice above the composer once
// it runs low or out (the fixture's `?usage`).
const USAGE_LEVELS = [
  { level: 'ok', query: '', meter: /^AI usage: 40% of this month used/ },
  {
    level: 'low',
    query: 'usage=low',
    meter: /^AI usage: 85% of this month used/,
  },
  { level: 'out', query: 'usage=out', meter: /^You're out of AI usage/ },
] as const;

for (const composer of COMPOSERS.slice(0, 2)) {
  test(`the ${composer.name} composer shows AI usage and warns as it runs out`, async ({
    page,
  }, info) => {
    // Three fixture loads, one per level.
    test.setTimeout(90_000);
    for (const usage of USAGE_LEVELS) {
      await open(page, `${composer.query}&${usage.query}`);
      for (const width of widths(info.project.name)) {
        await page.setViewportSize({ width, height: 800 });
        const meter = page.getByRole('button', { name: usage.meter });
        await expect(meter).toBeVisible();
        await expect(meter).toHaveAttribute('data-usage-level', usage.level);
        const notice = page.getByTestId('chat-usage-notice');
        if (usage.level === 'ok') await expect(notice).toHaveCount(0);
        else {
          await expect(notice).toBeVisible();
          await expect(
            notice.getByRole('button', { name: 'View usage' })
          ).toBeVisible();
        }
        // The meter never pushes Send out of the composer.
        await expectInside(page, 'Send');
        await page.screenshot({
          path: info.outputPath(
            `usage-${usage.level}-${composer.query || 'chat'}-${width}.png`
          ),
        });
      }
    }
  });
}

// The new-conversation composer (Home and the Agents page; the phone's
// floating accessory composer on touch) warns the same way.
test('the new-conversation composer shows AI usage running low', async ({
  page,
}, info) => {
  test.setTimeout(90_000);
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  const touch = info.project.name !== 'desktop';
  await page.goto(touch ? '/?compact&usage=low' : '/?usage=low');
  const notice = page.getByTestId('chat-usage-notice');
  await expect(notice).toBeVisible();
  await expect(notice).toContainText('AI usage is running low');
  // Touch shows the composer's controls once the editor has had focus.
  await page.getByRole('textbox').first().click();
  await expect(
    page.getByRole('button', { name: /^AI usage: 85% of this month used/ })
  ).toBeVisible();
  await page.screenshot({
    path: info.outputPath(`usage-low-new-chat-${info.project.name}.png`),
  });
});
