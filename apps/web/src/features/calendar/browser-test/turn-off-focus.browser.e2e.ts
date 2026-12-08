import { expect, type Page, test } from '@playwright/test';
import { openFixture } from './serve-from-node';
import { answerSettings } from './settings-routes';

/** The confirmation opens with the keyboard on Cancel. */
async function expectConfirmation(page: Page) {
  const confirm = page.getByRole('dialog', { name: 'Turn off calendar' });
  await expect(confirm).toBeVisible();
  await expect(confirm.getByRole('button', { name: 'Cancel' })).toBeFocused();
  return confirm;
}

// Class web-cal-turn-off-focus: when this fails, closing the turn-off
// confirmation leaves the keyboard on the page instead of the button that
// opened it, so a keyboard user starts over from the top.
test.describe('Settings → Calendar turn-off confirmation', () => {
  test.use({ viewport: { width: 1280, height: 900 } });

  test('gives the keyboard back to Disconnect on Escape and Cancel', async ({
    page,
  }) => {
    await answerSettings(page);
    await openFixture(page, '/settings.html');
    const disconnect = page
      .locator('main')
      .getByRole('button', { name: 'Disconnect', exact: true });

    await disconnect.focus();
    await page.keyboard.press('Enter');
    const confirm = await expectConfirmation(page);
    await page.keyboard.press('Escape');
    await expect(confirm).toHaveCount(0);
    await expect(disconnect).toBeFocused();

    await page.keyboard.press('Enter');
    await expectConfirmation(page);
    await page.keyboard.press('Enter');
    await expect(confirm).toHaveCount(0);
    await expect(disconnect).toBeFocused();

    await disconnect.click();
    await expectConfirmation(page);
    await confirm.getByRole('button', { name: 'Cancel' }).click();
    await expect(confirm).toHaveCount(0);
    await expect(disconnect).toBeFocused();
  });
});

test.describe('the phone Calendar settings turn-off confirmation', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  test('gives the keyboard back to Turn off on Escape and Cancel', async ({
    page,
  }) => {
    await answerSettings(page);
    await openFixture(page, '/settings.html?surface=phone');
    const turnOff = page
      .locator('main')
      .getByRole('button', { name: 'Turn off', exact: true });

    // A sheet takes the keyboard itself as it opens, and answers Escape once
    // it has slid in.
    const confirm = page.getByRole('dialog', { name: 'Turn off calendar' });
    await turnOff.focus();
    await page.keyboard.press('Enter');
    await expect(confirm).toBeFocused();
    await expect(confirm).not.toHaveAttribute('data-transitioning');
    await page.keyboard.press('Escape');
    await expect(confirm).toHaveCount(0);
    await expect(turnOff).toBeFocused();

    await page.keyboard.press('Enter');
    await expect(confirm).toBeFocused();
    await expect(confirm).not.toHaveAttribute('data-transitioning');
    await confirm.getByRole('button', { name: 'Cancel' }).focus();
    await page.keyboard.press('Enter');
    await expect(confirm).toHaveCount(0);
    await expect(turnOff).toBeFocused();
  });
});
