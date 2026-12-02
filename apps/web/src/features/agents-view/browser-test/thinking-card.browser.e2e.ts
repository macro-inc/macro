import { existsSync } from 'node:fs';
import { copyFile } from 'node:fs/promises';
import { expect, type Locator, type Page, test } from '@playwright/test';

const ARTIFACTS = '/opt/cursor/artifacts';

async function openCard(page: Page) {
  await page.getByRole('button', { name: 'Choose an agent or model' }).click();
  return page.getByRole('dialog');
}

async function saveCard(card: Locator, name: string) {
  const path = test.info().outputPath(name);
  await card.screenshot({ path });
  if (!existsSync(ARTIFACTS)) return;
  await copyFile(path, `${ARTIFACTS}/${name}`);
}

test('hides Thinking on models without effort and keeps the slider when advertised', async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.goto('/thinking-card.html');
  let card = await openCard(page);
  await expect(
    card.getByRole('button', { name: 'Gemini 4 Hydrogen' })
  ).toBeVisible();
  await expect(card.getByText('Thinking')).toHaveCount(0);
  await expect(card.getByText('Not available for this model')).toHaveCount(0);
  await saveCard(card, 'picker-hydrogen-no-thinking.png');

  await card.getByRole('button', { name: 'Gemini 4 Hydrogen' }).click();
  await page.getByRole('button', { name: 'Sonnet 5.5' }).click();
  card = page.getByRole('dialog');
  if (!(await card.getByRole('slider', { name: 'Thinking' }).isVisible())) {
    card = await openCard(page);
  }
  await expect(card.getByRole('slider', { name: 'Thinking' })).toBeVisible();
  await saveCard(card, 'picker-sonnet-thinking.png');
});
