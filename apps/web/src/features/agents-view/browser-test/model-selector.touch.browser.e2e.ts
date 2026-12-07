import { expect, type Page, test } from '@playwright/test';

const MODELS = [
  { id: 'chat-default', name: 'Chat Default' },
  { id: 'chat-fast', name: 'Chat Fast' },
  { id: 'chat-deep', name: 'Chat Deep Thinker' },
];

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
        models: MODELS,
      },
    })
  );
  await page.route('**/agent-capabilities/discover', (route) =>
    route.fulfill({ json: { configOptions: [] } })
  );
}

/** A spot on the page that no selector surface or composer covers. */
async function tapOutside(page: Page) {
  const viewport = page.viewportSize();
  if (!viewport) throw new Error('No viewport');
  await page.touchscreen.tap(viewport.width / 2, 24);
}

test('the touch model selector opens on one tap and closes every way, again and again', async ({
  page,
}) => {
  await mockServices(page);
  await page.goto('/?compact');
  await page.getByRole('textbox').tap();
  // Auto has no model to choose; Chat shows the selector. Each icon tab is
  // its own group around a hidden radio, so tap Chat's.
  const chat = page.getByRole('radio', { name: 'Chat' });
  await page.getByRole('group').filter({ has: chat }).last().tap();
  await expect(chat).toBeChecked();

  const trigger = page.getByRole('button', {
    name: 'Choose an agent or model',
  });
  // The card is the popover; the sheet is a drawer.
  const card = page.locator('[role=dialog][id^="popover-"]');
  const sheet = page.locator('[data-corvu-drawer-content]');
  // Nothing of the selector may stay on screen once it closes: a card left
  // behind by the sheet covered the composer and ignored outside taps.
  const expectClosed = async () => {
    await expect(sheet).toHaveCount(0);
    await expect(page.getByRole('dialog')).toHaveCount(0);
    await expect(page.locator('[data-model-selector-overlay]')).toHaveCount(0);
  };
  const openCard = async () => {
    await trigger.tap();
    await expect(card).toBeVisible();
    await expect(sheet).toHaveCount(0);
  };
  const openSheet = async () => {
    await openCard();
    // The model's name opens the sheet.
    await card.getByRole('button').first().tap();
    await expect(sheet).toBeVisible();
    await expect(card).toHaveCount(0);
    // A backdrop tap before the slide starts wedges the drawer library in
    // its closing state; a person can't tap that fast, the test can. Wait
    // until the sheet has slid all the way up.
    await expect
      .poll(() =>
        sheet.evaluate(
          (element) =>
            !element.hasAttribute('data-transitioning') &&
            new DOMMatrix(getComputedStyle(element).transform).m42 === 0
        )
      )
      .toBe(true);
  };

  for (let round = 0; round < 3; round++) {
    // The card closes on a tap outside it.
    await openCard();
    await tapOutside(page);
    await expectClosed();

    // The sheet closes on a backdrop tap, without bringing the card back.
    await openSheet();
    await tapOutside(page);
    await expectClosed();

    // Picking a model closes the sheet and applies it.
    const model = MODELS[(round + 1) % MODELS.length];
    await openSheet();
    await sheet.getByRole('button', { name: 'More models' }).tap();
    await sheet.getByRole('button', { name: model.name, exact: true }).tap();
    await expectClosed();
    await expect(trigger).toContainText(model.name);

    // Back returns to the card, which then closes on a tap outside.
    await openSheet();
    await sheet.getByRole('button').first().tap();
    await expect(sheet).toHaveCount(0);
    await expect(card).toBeVisible();
    await tapOutside(page);
    await expectClosed();
  }
  await page.screenshot({ path: test.info().outputPath('closed.png') });
});
