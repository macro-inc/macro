import { expect, type Locator, test } from '@playwright/test';

const fixture =
  '/tests/functional/crm-record-unavailable/index.html?record=contact&phase=loaded&edits=refused';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.route('**/dss/**', (route) => route.abort());
});

/** The vertical middle of an element's text, without its padding. */
function textMiddle(element: Locator) {
  return element.evaluate((node) => {
    const range = document.createRange();
    range.selectNodeContents(node);
    const box = range.getBoundingClientRect();
    return box.y + box.height / 2;
  });
}

// The touch layout spaces the rows for a finger, as on a phone.
for (const layout of ['mouse', 'touch'] as const) {
  for (const { label, value } of [
    { label: 'Role', value: 'Owner' },
    { label: 'LinkedIn', value: 'linkedin.com/in/example' },
  ]) {
    test(`${layout} layout keeps the ${label} label on its value's line while a refusal shows under it`, async ({
      page,
    }) => {
      await page.goto(layout === 'mouse' ? `${fixture}&touch=0` : fixture);
      const group = page.getByRole('group', { name: label, exact: true });
      const valueLine = group.getByText(value, { exact: true });
      await expect(valueLine).toBeVisible();
      const labelCell = group.locator(
        'xpath=parent::div/preceding-sibling::span[1]'
      );
      await expect(labelCell).toHaveText(label);

      await valueLine.hover();
      await group.getByRole('button', { name: /^Remove/ }).click();
      await expect(group.getByRole('alert')).toBeVisible();

      const offset =
        (await textMiddle(labelCell)) - (await textMiddle(valueLine));
      expect(Math.abs(offset)).toBeLessThanOrEqual(1);
    });
  }
}

// 959px is a 1280px window's pane beside the default sidebar.
for (const { record, details } of [
  { record: 'company', details: 'Company details' },
  { record: 'contact', details: 'Contact details' },
] as const) {
  for (const width of [900, 959]) {
    test(`mouse layout opens the ${record}'s details beside a ${width}px pane, clear of the record`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 800 });
      await page.goto(
        `/tests/functional/crm-record-unavailable/index.html?record=${record}&phase=loaded&touch=0`
      );
      const card = page.getByRole('complementary', { name: 'Block details' });
      await expect(card).toBeVisible();
      await expect(page.locator('[data-side-panel-scrim]')).toHaveCount(0);

      const cardBox = await card.boundingBox();
      const recordBox = await page
        .getByLabel(details, { exact: true })
        .boundingBox();
      expect(cardBox).not.toBeNull();
      expect(recordBox).not.toBeNull();
      if (!cardBox || !recordBox) return;
      expect(recordBox.x + recordBox.width).toBeLessThanOrEqual(cardBox.x);
    });
  }
}

test('mouse layout closes the details under a 900px pane and reopens them at 900px', async ({
  page,
}) => {
  await page.setViewportSize({ width: 900, height: 800 });
  await page.goto(
    '/tests/functional/crm-record-unavailable/index.html?record=contact&phase=loaded&touch=0'
  );
  const card = page.getByRole('complementary', { name: 'Block details' });
  await expect(card).toBeVisible();

  await page.setViewportSize({ width: 899, height: 800 });
  await expect(card).toHaveCount(0);

  await page.setViewportSize({ width: 900, height: 800 });
  await expect(card).toBeVisible();
});
