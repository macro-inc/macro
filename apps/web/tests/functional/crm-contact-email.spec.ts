import { expect, test } from '@playwright/test';

const fixture = '/tests/functional/crm-contact-email/index.html';

test.beforeEach(async ({ page }) => {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
});

test('ContactEmailList renders primary first with no Primary badge and Make primary moves the address to the top while keeping focus', async ({
  page,
}) => {
  const section = page.getByRole('region', { name: 'Contact email list' });
  const group = section.getByRole('group', { name: 'Email' });
  const addressButtons = group.getByRole('button', {
    name: /^Email options for /,
  });
  await expect(addressButtons).toHaveText([
    'first@example.com',
    'second@example.com',
    'third@example.com',
  ]);
  await expect(group).not.toContainText('Primary');
  await expect(
    group.getByRole('button', { name: 'Make first@example.com primary' })
  ).toHaveCount(0);
  await expect(
    group.getByRole('button', { name: 'Make second@example.com primary' })
  ).toHaveCount(1);
  await expect(
    group.getByRole('button', { name: 'Make third@example.com primary' })
  ).toHaveCount(1);

  const thirdAddress = group.getByRole('button', {
    name: 'Email options for third@example.com',
  });
  await thirdAddress.hover();
  await group
    .getByRole('button', { name: 'Make third@example.com primary' })
    .click();

  await expect(addressButtons).toHaveText([
    'third@example.com',
    'second@example.com',
    'first@example.com',
  ]);
  await expect(
    group.getByRole('button', { name: 'Make third@example.com primary' })
  ).toHaveCount(0);
  await expect(
    group.getByRole('button', { name: 'Make first@example.com primary' })
  ).toHaveCount(1);
  await expect(thirdAddress).toBeFocused();
});

test('ContactEmailEditor renders the primary address first with no Primary badge', async ({
  page,
}) => {
  const section = page.getByRole('region', { name: 'Contact email editor' });
  const list = section.getByRole('list', { name: 'Email' });
  await expect(list.getByRole('listitem')).toHaveText([
    'first@example.com',
    'second@example.com',
  ]);
  await expect(list).not.toContainText('Primary');
  await expect(
    list.getByRole('button', { name: 'Make first@example.com primary' })
  ).toHaveCount(0);
  await expect(
    list.getByRole('button', { name: 'Make second@example.com primary' })
  ).toHaveCount(1);
});

test('CompanyDomainList renders the primary domain first with no Primary badge', async ({
  page,
}) => {
  const section = page.getByRole('region', { name: 'Company domain list' });
  const group = section.getByRole('group', { name: 'Domains' });
  const domainButtons = group.getByRole('button', {
    name: /^Domain options for /,
  });
  await expect(domainButtons).toHaveText([
    'primary.example',
    'secondary.example',
  ]);
  await expect(group).not.toContainText('Primary');
});
