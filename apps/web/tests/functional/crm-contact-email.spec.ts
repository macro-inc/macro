import { expect, test } from '@playwright/test';

const fixture = '/tests/functional/crm-contact-email/index.html';

test('Make primary moves the address to the top with no Primary badge and keeps focus on it', async ({
  page,
}) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());

  await page.goto(fixture);

  const group = page.getByRole('group', { name: 'Email' });
  const addressButtons = group.getByRole('button', {
    name: /^Email options for /,
  });
  await expect(addressButtons).toHaveText([
    'first@example.com',
    'second@example.com',
    'third@example.com',
  ]);
  await expect(group).not.toContainText('Primary');

  const thirdAddress = page.getByRole('button', {
    name: 'Email options for third@example.com',
  });
  await thirdAddress.hover();
  await page
    .getByRole('button', { name: 'Make third@example.com primary' })
    .click();

  await expect(addressButtons).toHaveText([
    'third@example.com',
    'first@example.com',
    'second@example.com',
  ]);
  await expect(
    page.getByRole('button', { name: 'Make third@example.com primary' })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Make first@example.com primary' })
  ).toHaveCount(1);
  await expect(thirdAddress).toBeFocused();
});
