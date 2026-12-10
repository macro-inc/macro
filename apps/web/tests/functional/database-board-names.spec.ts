import { expect, test } from '@playwright/test';

const fixture = '/tests/functional/database-board-names/index.html';

test("a person's card controls say the person's name, not their avatar's initials", async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
  for (const control of ['Open', 'Move', 'Drag']) {
    await expect(
      page.getByRole('button', {
        name: `${control} Ada Lovelace`,
        exact: true,
      })
    ).toBeVisible();
  }
});
