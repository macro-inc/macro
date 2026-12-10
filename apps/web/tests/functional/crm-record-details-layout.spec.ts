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
