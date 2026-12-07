import { expect, test } from '@playwright/test';

test.use({ deviceScaleFactor: 2 });

// The search field's frame belongs to its wrapper; the input inside it must
// not paint its own pill (the outline Input's elevated edge and shadow).
test('the model selector search field draws one frame, not a pill inside it', async ({
  page,
}, info) => {
  // Never reach a real service: the fixture's selector state is static.
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.goto('/session-composer.html');
  await page.getByRole('textbox').click();
  await page.getByRole('button', { name: 'Choose an agent or model' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button').first().click();

  const search = dialog.getByRole('textbox');
  await expect(search).toBeFocused();
  const style = await search.evaluate((element) => {
    const computed = getComputedStyle(element);
    return {
      boxShadow: computed.boxShadow,
      background: computed.backgroundColor,
      borderColor: computed.borderTopColor,
    };
  });
  await search
    .locator('..')
    .screenshot({ path: info.outputPath('model-search-field.png') });
  expect(style.boxShadow).toBe('none');
  expect(style.background).toBe('rgba(0, 0, 0, 0)');
  expect(style.borderColor).toBe('rgba(0, 0, 0, 0)');
});
