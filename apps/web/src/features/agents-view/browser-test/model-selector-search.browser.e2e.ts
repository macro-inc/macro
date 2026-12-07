import { expect, type Page, test } from '@playwright/test';

async function mockServices(page: Page) {
  // Never reach a real service; the selector reads only the model catalog.
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.route('**/agent-models/load', (route) =>
    route.fulfill({
      json: {
        status: 'available',
        currentModel: 'chat-default',
        models: [
          { id: 'chat-default', name: 'Chat Default' },
          { id: 'chat-fast', name: 'Chat Fast' },
        ],
      },
    })
  );
  await page.route('**/agent-capabilities/discover', (route) =>
    route.fulfill({ json: { configOptions: [] } })
  );
}

test('the selector search draws no second field inside its frame', async ({
  page,
}) => {
  await mockServices(page);
  await page.goto('/');
  const chat = page.getByRole('radio', { name: 'Chat' });
  await page.getByRole('group').filter({ has: chat }).last().click();
  await expect(chat).toBeChecked();

  await page.getByRole('button', { name: 'Choose an agent or model' }).click();
  const card = page.locator('[role=dialog][id^="popover-"]');
  await expect(card).toBeVisible();
  // The model's name opens the searchable list.
  await card.getByRole('button').first().click();

  const search = page.getByRole('textbox', { name: /^Search/ });
  await expect(search).toBeVisible();
  await search.fill('chat');

  // The frame around the field owns its fill, ring and corners; a default
  // outline Input drew its own raised pill over the typed text.
  const style = await search.evaluate((element) => {
    const computed = getComputedStyle(element);
    return {
      boxShadow: computed.boxShadow,
      backgroundColor: computed.backgroundColor,
    };
  });
  expect(style.boxShadow).toBe('none');
  expect(style.backgroundColor).toBe('rgba(0, 0, 0, 0)');
  await page.screenshot({ path: test.info().outputPath('search.png') });
});
