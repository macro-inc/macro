import { expect, type Page, test } from '@playwright/test';

type Block = {
  block_id: string;
  reactions: { emoji: string; users: string[]; count: number }[];
};

const VIEWER = 'macro|viewer@example.com';

test.describe.configure({ timeout: 180_000 });

const isReactionsRequest = (url: URL) =>
  /\/messages\/document\/[^/]+\/block-reactions/.test(url.pathname);

/** Serves block reactions from memory, as the document storage service would. */
async function serveReactions(page: Page, initial: Block[] = []) {
  let blocks = initial;
  let writes = 0;
  await page.route(isReactionsRequest, async (route) => {
    const request = route.request();
    const blockId = decodeURIComponent(
      new URL(request.url()).pathname.split('/block-reactions/')[1] ?? ''
    );
    if (request.method() === 'GET') {
      return route.fulfill({ json: blocks });
    }
    writes += 1;
    if (request.method() === 'DELETE') {
      blocks = blocks.filter((block) => block.block_id !== blockId);
      return route.fulfill({ status: 204 });
    }
    const { emoji, add } = request.postDataJSON() as {
      emoji: string;
      add: boolean;
    };
    const block = blocks.find((item) => item.block_id === blockId) ?? {
      block_id: blockId,
      reactions: [],
    };
    const users = new Set(
      block.reactions.find((item) => item.emoji === emoji)?.users
    );
    if (add) users.add(VIEWER);
    else users.delete(VIEWER);
    const others = block.reactions.filter((item) => item.emoji !== emoji);
    // Sorted by emoji, as the service lists them.
    const reactions = (
      users.size
        ? [...others, { emoji, users: [...users], count: users.size }]
        : others
    ).sort((a, b) => (a.emoji < b.emoji ? -1 : 1));
    blocks = [
      ...blocks.filter((item) => item.block_id !== blockId),
      ...(reactions.length ? [{ block_id: blockId, reactions }] : []),
    ];
    return route.fulfill({ status: 204 });
  });
  return {
    blocks: () => blocks,
    /** Requests that changed reactions. */
    writes: () => writes,
    setBlocks: (next: Block[]) => {
      blocks = next;
    },
  };
}

async function openFixture(page: Page, search = '') {
  await page.route('**/*', async (route) => {
    const url = new URL(route.request().url());
    if (isReactionsRequest(url)) return route.fallback();
    if (url.hostname === 'localhost' && !url.pathname.includes('/__macro_dev/'))
      return route.continue();
    return route.abort();
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  const server = await serveReactions(page);
  await page.goto(
    `/src/features/block-md/comments/browser-test/image-comments.html${search}`
  );
  const editor = page.getByRole('textbox', { name: 'Document' });
  // A cold dev server compiles the editor on the first visit.
  await expect(editor).toBeVisible({ timeout: 150_000 });
  await page.getByRole('button', { name: 'Insert image' }).click();
  const image = editor.getByRole('img', { name: 'Chart' });
  await expect(image).toBeVisible();
  return { editor, image, server };
}

test('an image takes comments and reactions from its toolbar', async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name === 'phone', 'Covered on desktop.');
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  const { image, server } = await openFixture(page);
  const toolbar = page.getByRole('toolbar', { name: 'Image' });
  const reactions = page.getByRole('group', { name: 'Reactions' });

  // Nothing shows under or over an image nobody has reacted to.
  await expect(reactions).toHaveCount(0);
  await expect(page.locator('[data-image-comment-count]')).toHaveCount(0);

  // Comment opens a discussion on the whole image.
  await image.click();
  await toolbar.getByRole('button', { name: 'Comment', exact: true }).click();
  await expect(page.getByTestId('commented')).not.toHaveText('');
  const count = page.getByRole('button', { name: '1 comment' });
  await expect(count).toBeVisible();
  await count.click();
  await expect(page.getByTestId('active-thread')).not.toHaveText('');

  // React opens the picker under the image, and the pick becomes a chip.
  await image.click();
  await toolbar.getByRole('button', { name: 'React', exact: true }).click();
  await expect(reactions).toBeVisible();
  await page.getByRole('searchbox', { name: 'Search emojis' }).fill('rocket');
  await page.getByRole('option', { name: '🚀' }).first().click();
  const chip = reactions.getByRole('button', { name: /🚀/ });
  await expect(chip).toHaveAttribute('aria-pressed', 'true');
  await expect
    .poll(() => server.blocks().flatMap((block) => block.reactions))
    .toEqual([{ emoji: '🚀', users: [VIEWER], count: 1 }]);
  await page.mouse.move(0, 0);
  await page.screenshot({ path: testInfo.outputPath('reacted.png') });

  // The chip takes the reaction back, and the row goes with it.
  await chip.click();
  await expect(reactions).toHaveCount(0);
  await expect.poll(() => server.blocks()).toEqual([]);
  expect(errors).toEqual([]);
});

test('someone who can only read sees reactions without controls', async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name === 'phone', 'Hover is desktop only.');
  const { image, server } = await openFixture(page, '?role=reader');
  const blockId = await page.getByTestId('image-id').textContent();
  expect(blockId).toBeTruthy();
  server.setBlocks([
    {
      block_id: blockId ?? '',
      reactions: [
        { emoji: '👍', users: ['macro|writer@example.com'], count: 1 },
      ],
    },
  ]);
  await page.getByRole('button', { name: 'Reload reactions' }).click();
  const reactions = page.getByRole('group', { name: 'Reactions' });
  const chip = reactions.getByRole('button', { name: /👍/ });
  await expect(chip).toBeVisible();
  await expect(chip).toBeDisabled();
  await expect(
    reactions.getByRole('button', { name: 'Add reaction' })
  ).toHaveCount(0);
  await chip.click({ force: true });

  // The hover toolbar opens with its other actions, without these two.
  await image.hover();
  await expect(page.getByRole('toolbar', { name: 'Image' })).toBeVisible();
  await expect(
    page.getByRole('button', { name: 'Comment', exact: true })
  ).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'React', exact: true })
  ).toHaveCount(0);
  expect(server.writes()).toBe(0);
  await page.screenshot({ path: testInfo.outputPath('reader.png') });
});

test('someone who can comment but not edit reacts from the hover toolbar', async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name === 'phone', 'Hover is desktop only.');
  const { image, server } = await openFixture(page, '?role=commenter');
  const blockId = (await page.getByTestId('image-id').textContent()) ?? '';
  server.setBlocks([
    {
      block_id: blockId,
      reactions: [
        { emoji: '👍', users: ['macro|writer@example.com'], count: 1 },
      ],
    },
  ]);
  await page.getByRole('button', { name: 'Reload reactions' }).click();
  const toolbar = page.getByRole('toolbar', { name: 'Image' });
  await image.hover();
  await toolbar.getByRole('button', { name: 'React', exact: true }).click();
  await page.getByRole('searchbox', { name: 'Search emojis' }).fill('rocket');
  await page.getByRole('option', { name: '🚀' }).first().click();
  const reactions = page.getByRole('group', { name: 'Reactions' });
  await expect(reactions.getByRole('button', { name: /🚀/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect.poll(() => server.blocks().length).toBe(1);

  // From the keyboard: a chip keeps focus while its count changes, and
  // removing a chip moves focus to the add button.
  const thumbs = reactions.getByRole('button', { name: /👍/ });
  await thumbs.focus();
  await page.keyboard.press('Enter');
  await expect(thumbs).toHaveAttribute('aria-pressed', 'true');
  await expect(thumbs).toBeFocused();
  const rocket = reactions.getByRole('button', { name: /🚀/ });
  await rocket.focus();
  await page.keyboard.press('Enter');
  await expect(rocket).toHaveCount(0);
  await expect(
    reactions.getByRole('button', { name: 'Add reaction' })
  ).toBeFocused();

  await image.hover();
  await toolbar.getByRole('button', { name: 'Comment', exact: true }).click();
  await expect(page.getByRole('button', { name: '1 comment' })).toBeVisible();
});
