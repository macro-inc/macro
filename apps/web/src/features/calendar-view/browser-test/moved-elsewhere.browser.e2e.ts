import { expect, test } from '@playwright/test';

// The desktop card and the phone drawer follow a move made in another tab or
// on another device onto the occurrence that replaced the event. They must
// stay the same element, so what they have open stays open with the keyboard
// in it.
test('keeps the details and their delete confirmation open when the event moves elsewhere', async ({
  page,
}) => {
  await page.goto('/?follow');
  await page
    .getByRole('button', { name: 'Planning review', exact: true })
    .click();
  const details = page.getByRole('dialog', { name: 'Planning review' });
  await expect(details).toContainText('Oct 29');
  await details.evaluate((element) => {
    element.dataset.openedBeforeMove = 'true';
  });

  await details
    .getByRole('button', { name: 'Delete event', exact: true })
    .click();
  const confirm = page.getByRole('dialog', { name: 'Delete event' });
  await expect(confirm).toBeVisible();
  const keyboardInConfirm = () =>
    confirm.evaluate((element) => element.contains(document.activeElement));
  await expect.poll(keyboardInConfirm).toBe(true);

  // The confirmation hides the details from the accessibility tree.
  const opened = page.locator('[data-opened-before-move]');
  // The details land on the moved occurrence before its chip is drawn, then
  // move onto the chip.
  for (const step of ['moveElsewhere', 'drawMovedChip'] as const) {
    await page.evaluate((name) => window.detailsFixture[name](), step);
    await expect(opened).toContainText('Oct 30');
    await expect(opened).toHaveCount(1);
    await expect(confirm).toBeVisible();
    expect(await keyboardInConfirm()).toBe(true);
  }

  await confirm.getByRole('button', { name: 'Delete', exact: true }).click();
  await expect(
    page.getByRole('status', { name: 'Preview action', includeHidden: true })
  ).toHaveText('Delete event · Preview only');
});
