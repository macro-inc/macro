import { expect, type Page, test } from '@playwright/test';
import { openFixture, serveFromNode } from './serve-from-node';

async function openList(page: Page, tasks?: number) {
  await serveFromNode(page);
  await openFixture(
    page,
    tasks === undefined ? '/tasks-list.html' : `/tasks-list.html?tasks=${tasks}`
  );
}

const check = (page: Page, title: string) =>
  page.getByRole('checkbox', { name: new RegExp(`^(Complete )?${title}`) });

const land = (page: Page) => page.evaluate(() => window.tasksFixture.land());

test.describe('completing a task from the calendar Tasks list', () => {
  // Class web-cal-tasks-list-tick: when this fails, pressing a row's checkbox
  // shows nothing until the list drops the row about a second later.
  test('the checkbox ticks at once and the row leaves when the list lets it go', async ({
    page,
  }) => {
    await openList(page);

    await check(page, 'Book the venue').click();

    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-checked',
      'true'
    );
    await expect(check(page, 'Book the venue')).toHaveAccessibleName(
      'Book the venue, completed'
    );
    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-disabled',
      'true'
    );

    await land(page);
    await expect(check(page, 'Book the venue')).toHaveCount(0);
    await expect(page.getByRole('checkbox')).toHaveCount(2);
  });

  test('a refused completion takes the tick back', async ({ page }) => {
    await openList(page);

    await check(page, 'Book the venue').click();
    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-checked',
      'true'
    );
    await page.evaluate(() => window.tasksFixture.refuse());

    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-checked',
      'false'
    );
    await expect(check(page, 'Book the venue')).not.toHaveAttribute(
      'aria-disabled',
      'true'
    );
  });

  // Class web-cal-tasks-list-focus: when these fail, the keyboard falls to
  // the page body once a row completed with Space leaves the list.
  test('Space moves the keyboard to the next row once the row leaves', async ({
    page,
  }) => {
    await openList(page);

    await check(page, 'Send the invoice').focus();
    await page.keyboard.press('Space');
    await expect(check(page, 'Send the invoice')).toHaveAttribute(
      'aria-checked',
      'true'
    );
    await land(page);

    await expect(check(page, 'Book the venue')).toBeFocused();
    await page.keyboard.press('Space');
    await expect(check(page, 'Book the venue')).toHaveAttribute(
      'aria-checked',
      'true'
    );
  });

  test('the last row hands the keyboard to the row before it', async ({
    page,
  }) => {
    await openList(page);

    await check(page, 'Pay the deposit').focus();
    await page.keyboard.press('Space');
    await land(page);

    await expect(check(page, 'Book the venue')).toBeFocused();
  });

  test('a mouse completion leaves no hidden focus on the next row', async ({
    page,
  }) => {
    await openList(page);

    await check(page, 'Send the invoice').click();
    await land(page);

    await expect(check(page, 'Send the invoice')).toHaveCount(0);
    await expect(check(page, 'Book the venue')).not.toBeFocused();
  });

  test('the only row hands the keyboard to the heading', async ({ page }) => {
    await openList(page, 1);

    await check(page, 'Send the invoice').focus();
    await page.keyboard.press('Space');
    await land(page);

    await expect(page.getByText('No open tasks')).toBeVisible();
    await expect(page.getByRole('button', { name: 'Tasks' })).toBeFocused();
  });
});
