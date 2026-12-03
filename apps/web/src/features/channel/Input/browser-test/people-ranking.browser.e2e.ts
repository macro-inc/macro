import { expect, test } from '@playwright/test';

for (const mobile of [false, true]) {
  test(`a first-name match leads recent fuzzy people and CRM contacts on ${mobile ? 'phone' : 'desktop'}`, async ({
    browser,
  }, testInfo) => {
    const context = await browser.newContext({
      viewport: mobile
        ? { width: 390, height: 844 }
        : { width: 1280, height: 900 },
      isMobile: mobile,
      hasTouch: mobile,
    });
    const page = await context.newPage();
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.route('**/*', async (route) => {
      const request = route.request();
      const url = new URL(request.url());
      if (request.postData()?.includes('query CrmContacts')) {
        await route.fulfill({
          json: {
            data: {
              user: {
                id: 'viewer',
                soup: {
                  items: [
                    {
                      __typename: 'GraphqlSoupCrmContact',
                      id: 'contact',
                      contactTeamId: 'team',
                      companyId: 'company',
                      companyName: 'Acme company',
                      crmContactName: 'Alex',
                      email: 'external@example.com',
                      hidden: false,
                      firstInteraction: null,
                      lastInteraction: null,
                      createdAt: '2026-01-01T00:00:00Z',
                      updatedAt: '2026-01-01T00:00:00Z',
                      viewedAt: null,
                    },
                  ],
                  nextCursor: null,
                },
              },
            },
          },
        });
      } else if (
        url.hostname === 'localhost' &&
        !url.pathname.startsWith('/__macro_dev/')
      ) {
        await route.continue();
      } else {
        await route.fulfill({
          status: 401,
          contentType: 'application/json',
          body: '{"responses":[]}',
        });
      }
    });
    await page.routeWebSocket('**/*', (socket) => socket.close());
    await page.goto(
      `http://localhost:${process.env.CHANNEL_DRAFT_TEST_PORT ?? '3006'}/src/features/channel/Input/browser-test/mention-ranking.html?people`
    );
    const editor = page.locator('[data-markdown-editable]');
    await expect(editor).toBeVisible({ timeout: 60_000 });
    await editor.click();
    await page.keyboard.type('@alex');
    const menu = page.locator('.menu-surface');
    await expect(menu.getByTitle('Alex', { exact: true })).toBeVisible();
    await expect(menu.locator('.group').first()).toContainText('Alex Rowan');
    await page.screenshot({
      path: testInfo.outputPath(
        `people-ranking-${mobile ? 'phone' : 'desktop'}.png`
      ),
    });
    if (mobile) await menu.getByTitle('Alex Rowan').tap();
    else await page.keyboard.press('Enter');
    await expect(menu).toHaveCount(0);
    await expect(page.getByTestId('draft')).toContainText(
      'macro|alex@example.com'
    );
    expect(errors).toEqual([]);
    await context.close();
  });
}

// Android keyboards commit each key as text, with no keydown naming the
// symbol, so the @ menu opens from beforeinput. The browser has already fixed
// that event's target range at the caret before the menu's search, where
// Lexical used to put the @ and keep the caret, so the name went outside the
// search and stayed beside the chosen mention.
test('a software keyboard types the name into the @ search, not before it', async ({
  browser,
}) => {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    isMobile: true,
    hasTouch: true,
  });
  const page = await context.newPage();
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (
      url.hostname === 'localhost' &&
      !url.pathname.startsWith('/__macro_dev/')
    ) {
      await route.continue();
    } else {
      await route.fulfill({
        status: 401,
        contentType: 'application/json',
        body: '{"responses":[]}',
      });
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  await page.goto(
    `http://localhost:${process.env.CHANNEL_DRAFT_TEST_PORT ?? '3006'}/src/features/channel/Input/browser-test/mention-ranking.html?people`
  );
  const editor = page.locator('[data-markdown-editable]');
  await expect(editor).toBeVisible({ timeout: 60_000 });
  await editor.tap();
  for (const key of 'Hi @al') await page.keyboard.insertText(key);

  const menu = page.locator('.menu-surface');
  await expect(menu.locator('.group').first()).toContainText('Alina Ellis');
  await menu.getByTitle('Alina Ellis').tap();
  await expect(menu).toHaveCount(0);
  for (const key of ' hello') await page.keyboard.insertText(key);

  await expect(page.getByTestId('draft')).toHaveText(
    'Hi <m-user-mention>{"userId":"macro|alina@example.com","email":"alina@example.com","displayName":"Alina"}</m-user-mention> hello'
  );
  expect(errors).toEqual([]);
  await context.close();
});

// Keyboards that compose words (Gboard on most phones, Samsung) compose the
// search term after @ and are still composing when a person is picked; the
// steps below are the events one sent on an Android emulator. The composition
// used to outlive the search, so the next word lost its first letter. The
// keyboard also reads the editor's text, chip labels included: with the caret
// touching `@Alina` it recomposed the label with the next word, and the name
// was typed again beside the chip (`@AlinaAlinaok`). Chromium can't play the
// keyboard's choice, so the test checks what it reads beside the chip.
test('a composing keyboard types after a chosen mention as a new word', async ({
  browser,
}) => {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    isMobile: true,
    hasTouch: true,
    userAgent:
      'Mozilla/5.0 (Linux; Android 16) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36',
  });
  const page = await context.newPage();
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (
      url.hostname === 'localhost' &&
      !url.pathname.startsWith('/__macro_dev/')
    ) {
      await route.continue();
    } else {
      await route.fulfill({
        status: 401,
        contentType: 'application/json',
        body: '{"responses":[]}',
      });
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  await page.goto(
    `http://localhost:${process.env.CHANNEL_DRAFT_TEST_PORT ?? '3006'}/src/features/channel/Input/browser-test/mention-ranking.html?people`
  );
  const editor = page.locator('[data-markdown-editable]');
  await expect(editor).toBeVisible({ timeout: 60_000 });
  await editor.tap();
  const cdp = await context.newCDPSession(page);
  for (const key of 'Hi @') await page.keyboard.insertText(key);
  for (const text of ['a', 'al']) {
    await cdp.send('Input.imeSetComposition', {
      text,
      selectionStart: text.length,
      selectionEnd: text.length,
    });
  }

  const menu = page.locator('.menu-surface');
  await expect(menu.locator('.group').first()).toContainText('Alina Ellis');
  await menu.getByTitle('Alina Ellis').tap();
  await expect(menu).toHaveCount(0);
  for (const text of ['o', 'ok']) {
    await cdp.send('Input.imeSetComposition', {
      text,
      selectionStart: text.length,
      selectionEnd: text.length,
    });
  }
  await cdp.send('Input.insertText', { text: 'ok' });
  await page.keyboard.insertText(' ');

  await expect(page.getByTestId('draft')).toHaveText(
    'Hi <m-user-mention>{"userId":"macro|alina@example.com","email":"alina@example.com","displayName":"Alina"}</m-user-mention>ok '
  );

  // The keyboard reads the chip's label as text: an image on each side of it
  // reads as a word break, so the caret beside it touches no word.
  const chipEdges = await page
    .locator('[data-markdown-editable] [data-lexical-decorator]')
    .evaluate((chip) => {
      const leaves = [...chip.querySelectorAll('*')].filter(
        (element) =>
          element.childNodes.length === 0 || element.tagName === 'IMG'
      );
      return [leaves[0]?.tagName, leaves.at(-1)?.tagName];
    });
  expect(chipEdges).toEqual(['IMG', 'IMG']);
  expect(errors).toEqual([]);
  await context.close();
});

// Android keyboards move the caret and delete by text offsets, which can land
// inside a chip's label: Gboard's space bar slides the caret through it, and
// AOSP keyboards delete with `deleteSurroundingText`, a `beforeinput` whose
// target range holds the label's last letter. Lexical has no selection inside
// a chip, so the caret was dropped and typing and deleting did nothing.
test('an Android keyboard types and deletes beside a chip', async ({
  browser,
}) => {
  const context = await browser.newContext({
    viewport: { width: 390, height: 844 },
    isMobile: true,
    hasTouch: true,
    userAgent:
      'Mozilla/5.0 (Linux; Android 16) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36',
  });
  const page = await context.newPage();
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (
      url.hostname === 'localhost' &&
      !url.pathname.startsWith('/__macro_dev/')
    ) {
      await route.continue();
    } else {
      await route.fulfill({
        status: 401,
        contentType: 'application/json',
        body: '{"responses":[]}',
      });
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  await page.goto(
    `http://localhost:${process.env.CHANNEL_DRAFT_TEST_PORT ?? '3006'}/src/features/channel/Input/browser-test/mention-ranking.html?people`
  );
  const editor = page.locator('[data-markdown-editable]');
  await expect(editor).toBeVisible({ timeout: 60_000 });
  await editor.tap();
  for (const key of 'Hi @al') await page.keyboard.insertText(key);
  const menu = page.locator('.menu-surface');
  await expect(menu.locator('.group').first()).toContainText('Alina Ellis');
  await menu.getByTitle('Alina Ellis').tap();
  await expect(menu).toHaveCount(0);
  for (const key of ' end') await page.keyboard.insertText(key);
  const mention =
    '<m-user-mention>{"userId":"macro|alina@example.com","email":"alina@example.com","displayName":"Alina"}</m-user-mention>';

  // The caret lands at the end of the label.
  await editor.evaluate((root) => {
    const chip = root.querySelector('[data-lexical-decorator]');
    const walker = document.createTreeWalker(chip!, NodeFilter.SHOW_TEXT);
    let label: Node | null = null;
    while (walker.nextNode()) {
      if (walker.currentNode.textContent?.includes('Alina')) {
        label = walker.currentNode;
      }
    }
    getSelection()!.collapse(label, label!.textContent!.length);
  });
  await page.keyboard.insertText('x');
  await expect(page.getByTestId('draft')).toHaveText(`Hi ${mention}x end`);

  // The keyboard deletes the label's last letter.
  await editor.evaluate((root) => {
    const chip = root.querySelector('[data-lexical-decorator]');
    const walker = document.createTreeWalker(chip!, NodeFilter.SHOW_TEXT);
    let label: Node | null = null;
    while (walker.nextNode()) {
      if (walker.currentNode.textContent?.includes('Alina')) {
        label = walker.currentNode;
      }
    }
    const length = label!.textContent!.length;
    root.dispatchEvent(
      new InputEvent('beforeinput', {
        inputType: 'deleteContentBackward',
        bubbles: true,
        cancelable: true,
        targetRanges: [
          new StaticRange({
            startContainer: label!,
            startOffset: length - 1,
            endContainer: label!,
            endOffset: length,
          }),
        ],
      })
    );
  });
  await expect(page.getByTestId('draft')).toHaveText('Hi x end');
  expect(errors).toEqual([]);
  await context.close();
});
