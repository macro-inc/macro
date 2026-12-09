import type { Locator, Page } from '@playwright/test';
import { type Api, unique } from './harness/api';
import { expect, test } from './harness/fixtures';
import type { Person } from './harness/people';

/**
 * Has Ben write once in each of new channels he shares with Ada, so each is
 * a row of her Notifications inbox, and returns the channels' names. The
 * last named is the newest row, at the top.
 */
async function rowsFromBen(
  ada: Api,
  ben: Api,
  benPerson: Person,
  ...names: string[]
): Promise<string[]> {
  const tag = unique('inbox');
  const made: string[] = [];
  for (const name of names) {
    const channel = await ada.createChannel({
      name: `${tag}-${name}`,
      members: [benPerson],
    });
    await ben.post(channel.id, `about ${name}`);
    made.push(channel.name);
  }
  return made;
}

function inbox(page: Page): Locator {
  return page.getByRole('grid', { name: 'Notifications' });
}

function inboxRow(page: Page, channel: string): Locator {
  return inbox(page).getByRole('row').filter({ hasText: channel });
}

async function openInbox(page: Page, newest: string): Promise<void> {
  await page.goto('/app/notifications');
  await expect(inboxRow(page, newest)).toBeVisible({ timeout: 30_000 });
}

async function centre(target: Locator): Promise<{ x: number; y: number }> {
  const box = await target.boundingBox();
  if (!box) throw new Error('not on screen');
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

/**
 * Moves the pointer over a row and on, off the list, as a hand on its way
 * elsewhere does; nothing is clicked.
 */
async function passOver(page: Page, row: Locator): Promise<void> {
  const over = await centre(row);
  await page.mouse.move(over.x, over.y, { steps: 10 });
  const list = await inbox(page).boundingBox();
  if (!list) throw new Error('the inbox is not on screen');
  await page.mouse.move(list.x + list.width + 200, over.y, { steps: 10 });
}

// If this fails, E marks done the row the pointer last passed over instead
// of the one the person clicked, and that row stays lit after the pointer
// has left.
test('NOTIF-01 E marks done the row I clicked, not one the pointer passed over on its way off the list', async ({
  page,
  ada,
  ben,
  people,
}) => {
  const [first, second, third] = await rowsFromBen(
    ada,
    ben,
    people.ben,
    'first',
    'second',
    'third'
  );
  await openInbox(page, third);

  await inboxRow(page, second).click();
  await expect(inboxRow(page, second)).toHaveAttribute('aria-selected', 'true');
  await passOver(page, inboxRow(page, first));
  await expect(inboxRow(page, first)).toHaveAttribute('aria-selected', 'false');

  await page.keyboard.press('e');
  await expect(inboxRow(page, second)).toHaveCount(0);
  await expect(inboxRow(page, first)).toBeVisible();
  await expect(inboxRow(page, third)).toBeVisible();
});

// If this fails, a row a menu was opened on loses the keyboard to the row
// the pointer crosses afterwards.
test('NOTIF-02 E marks done the row I opened a menu on, not one the pointer passed over afterwards', async ({
  page,
  ada,
  ben,
  people,
}) => {
  const [first, second, third] = await rowsFromBen(
    ada,
    ben,
    people.ben,
    'first',
    'second',
    'third'
  );
  await openInbox(page, third);

  await inboxRow(page, third).click();
  await inboxRow(page, second).click({ button: 'right' });
  await expect(page.getByRole('menu')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('menu')).toHaveCount(0);
  await passOver(page, inboxRow(page, first));

  await page.keyboard.press('e');
  await expect(inboxRow(page, second)).toHaveCount(0);
  await expect(inboxRow(page, first)).toBeVisible();
  await expect(inboxRow(page, third)).toBeVisible();
});

// If this fails, a notification arriving above the row I clicked slides
// another row under my resting pointer, the slightest move of the pointer
// hands the keyboard to that row, and E marks it done instead.
test('NOTIF-03 a notification arriving above the row I clicked does not hand E to the row slid under the pointer', async ({
  page,
  ada,
  ben,
  people,
}) => {
  const [first, second, third] = await rowsFromBen(
    ada,
    ben,
    people.ben,
    'first',
    'second',
    'third'
  );
  await openInbox(page, third);

  const resting = await centre(inboxRow(page, second));
  await page.mouse.move(resting.x, resting.y, { steps: 10 });
  await inboxRow(page, second).click();
  const [arrived] = await rowsFromBen(ada, ben, people.ben, 'arrived');
  await expect(inboxRow(page, arrived)).toBeVisible({ timeout: 30_000 });
  // The rows moved down one; the pointer now rests on the one above.
  await expect
    .poll(async () => (await centre(inboxRow(page, second))).y)
    .toBeGreaterThan(resting.y + 10);
  await page.mouse.move(resting.x + 1, resting.y);

  await page.keyboard.press('e');
  await expect(inboxRow(page, second)).toHaveCount(0);
  await expect(inboxRow(page, third)).toBeVisible();
  await expect(inboxRow(page, first)).toBeVisible();
});

// If this fails, the Undo the notice offers after two dones in a row no
// longer restores the latest one; only the latest is offered, by design.
test('NOTIF-04 after E twice, Undo restores the second row marked done', async ({
  page,
  ada,
  ben,
  people,
}) => {
  const [first, second, third] = await rowsFromBen(
    ada,
    ben,
    people.ben,
    'first',
    'second',
    'third'
  );
  await openInbox(page, third);

  await inboxRow(page, third).click();
  await page.keyboard.press('e');
  await expect(inboxRow(page, third)).toHaveCount(0);
  await page.keyboard.press('e');
  await expect(inboxRow(page, second)).toHaveCount(0);

  await page.getByRole('button', { name: 'Undo', exact: true }).click();
  await expect(inboxRow(page, second)).toBeVisible();
  await expect(inboxRow(page, third)).toHaveCount(0);
  await expect(inboxRow(page, first)).toBeVisible();
});
