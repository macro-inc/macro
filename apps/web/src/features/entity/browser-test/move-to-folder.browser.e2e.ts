import { expect, type Page, type Request, test } from '@playwright/test';

const VITE_PORT = process.env.EMAIL_SENDER_TEST_PORT ?? '3510';
const VIEWER = 'macro|viewer@example.com';
const TEAMMATE = 'macro|teammate@example.com';
const folderId = (n: number) =>
  `01a23e68-0000-7000-8000-00000000f${String(n).padStart(3, '0')}`;
const ID = {
  projects: folderId(1),
  archive: folderId(2),
  q4: folderId(3),
  assets: folderId(4),
  projectNotes: folderId(5),
  personal: folderId(6),
  notes: folderId(7),
  team: folderId(8),
  specs: folderId(9),
  created: folderId(10),
};
const DOCUMENT_NAMES: Record<string, string> = {
  '01a23e68-0000-7000-8000-000000000001': 'Launch checklist',
  '01a23e68-0000-7000-8000-000000000002': 'Press kit',
};
const DOCUMENTS = Object.keys(DOCUMENT_NAMES);

type StubFolder = {
  id: string;
  name: string;
  parentId: string | null;
  ownerId: string;
};

const FOLDERS: StubFolder[] = [
  { id: ID.projects, name: 'Projects', parentId: null, ownerId: VIEWER },
  { id: ID.archive, name: 'Archive', parentId: ID.projects, ownerId: VIEWER },
  { id: ID.q4, name: 'Q4 launch', parentId: ID.projects, ownerId: VIEWER },
  { id: ID.assets, name: 'Assets', parentId: ID.q4, ownerId: VIEWER },
  {
    id: ID.projectNotes,
    name: 'Notes',
    parentId: ID.projects,
    ownerId: VIEWER,
  },
  { id: ID.personal, name: 'Personal', parentId: null, ownerId: VIEWER },
  { id: ID.notes, name: 'Notes', parentId: null, ownerId: VIEWER },
  { id: ID.team, name: 'Team space', parentId: null, ownerId: TEAMMATE },
  { id: ID.specs, name: 'Specs', parentId: ID.team, ownerId: TEAMMATE },
];

type MoveInput = { entity: { id: string; type: string }; projectId: unknown };
type CreateBody = { name: string; projectParentId?: string };

/**
 * Answers the folder list, moves and folder creates the way Drive's backend
 * does, and records each write. Every other backend call is refused.
 */
async function stubBackend(page: Page) {
  const folders = [...FOLDERS];
  const moves: MoveInput[] = [];
  const creates: CreateBody[] = [];
  await page.route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    // Vite's modules load through Node: a host network change aborts the
    // browser's own requests (net::ERR_NETWORK_CHANGED), not these. The dev
    // server proxies `/__macro_dev/` to the hosted backend.
    if (
      url.hostname === 'localhost' &&
      !url.pathname.startsWith('/__macro_dev/')
    )
      return route.fulfill({ response: await route.fetch({ maxRetries: 2 }) });
    if (
      url.pathname.endsWith('/items/soup/graphql') &&
      request.method() === 'POST'
    ) {
      const body = request.postDataJSON();
      if (body.operationName === 'DriveFolders')
        return route.fulfill({
          json: {
            data: {
              user: {
                id: VIEWER,
                folders: folders.map((folder) => ({
                  __typename: 'GraphqlSoupProject',
                  ...folder,
                  createdAt: '2026-11-01T10:00:00Z',
                  updatedAt: '2026-11-01T10:00:00Z',
                  viewedAt: null,
                  deletedAt: null,
                })),
              },
            },
          },
        });
      if (body.operationName === 'MoveEntities') {
        const inputs: MoveInput[] = body.variables.inputs;
        moves.push(...inputs);
        return route.fulfill({
          json: {
            data: {
              moveEntities: {
                results: inputs.map(() => ({
                  __typename: 'GraphqlMutationSuccess',
                  effects: [],
                })),
              },
            },
          },
        });
      }
    }
    // The selection chips' names.
    if (url.pathname.endsWith('/dss/documents/preview')) {
      const ids: string[] = request.postDataJSON().document_ids;
      return route.fulfill({
        json: {
          previews: ids.map((id) => ({
            type: 'access',
            document_id: id,
            document_name: DOCUMENT_NAMES[id] ?? id,
            file_type: 'md',
            owner: VIEWER,
          })),
        },
      });
    }
    if (url.pathname.endsWith('/dss/projects/preview')) {
      const ids: string[] = request.postDataJSON().projectIds;
      return route.fulfill({
        json: {
          previews: ids.flatMap((id) => {
            const folder = folders.find((f) => f.id === id);
            return folder
              ? [
                  {
                    access: 'access',
                    id,
                    name: folder.name,
                    owner: VIEWER,
                    path: [],
                  },
                ]
              : [];
          }),
        },
      });
    }
    if (url.pathname.endsWith('/projects') && request.method() === 'POST') {
      const body: CreateBody = request.postDataJSON();
      creates.push(body);
      folders.push({
        id: ID.created,
        name: body.name,
        parentId: body.projectParentId ?? null,
        ownerId: VIEWER,
      });
      return route.fulfill({
        json: { data: { id: ID.created, name: body.name } },
      });
    }
    return route.fulfill({ status: 401, body: '{}' });
  });
  // Vite's own socket stays up: the first load reloads the page through it.
  await page.routeWebSocket(
    (url) => url.port !== VITE_PORT,
    (socket) => socket.close()
  );
  return { moves, creates };
}

const FIXTURE = '/src/features/entity/browser-test/move-to-folder.html';

/** Loads the fixture, again if a host network change cancelled its startup. */
async function openFixture(page: Page, path: string) {
  let networkChanged = false;
  const failed = (request: Request) => {
    if (request.failure()?.errorText === 'net::ERR_NETWORK_CHANGED')
      networkChanged = true;
  };
  page.on('requestfailed', failed);
  try {
    for (let attempt = 0; attempt < 3; attempt++) {
      networkChanged = false;
      await page.goto(path);
      await page.waitForLoadState('networkidle');
      if (!networkChanged) return;
    }
    throw new Error('Host network changes kept cancelling the fixture load.');
  } finally {
    page.off('requestfailed', failed);
  }
}

// The first load pre-bundles the app's dependencies and reloads once; pay
// for it here, not inside a test's own timeout.
test.beforeAll(async ({ browser }) => {
  test.setTimeout(180_000);
  const page = await browser.newPage();
  await stubBackend(page);
  await openFixture(page, FIXTURE);
  await expect(page.getByRole('treeitem', { name: 'Personal' })).toBeVisible({
    timeout: 170_000,
  });
  await page.close();
});

async function openPicker(page: Page, query = '') {
  const backend = await stubBackend(page);
  await openFixture(page, `${FIXTURE}${query}`);
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByRole('treeitem', { name: 'Personal' })).toBeVisible({
    timeout: 30_000,
  });
  const tree = dialog.getByRole('tree');
  return {
    ...backend,
    dialog,
    tree,
    search: dialog.getByRole('combobox'),
    selected: tree.getByRole('treeitem', { selected: true }),
    moveButton: dialog.getByRole('button', { name: 'Move', exact: true }),
    outcome: () => page.evaluate(() => window.moveOutcome),
  };
}

const movedTo = (moves: MoveInput[]) =>
  moves.map(({ entity, projectId }) => [entity.id, projectId]);

test('picks a folder with the keyboard alone, starting on the items’ folder', async ({
  page,
}) => {
  const picker = await openPicker(page);
  const { search, selected, tree } = picker;

  await expect(search).toBeFocused();
  await expect(selected).toHaveAccessibleName('Q4 launch');
  await expect(selected).toHaveAccessibleDescription('Current');
  await expect(picker.moveButton).toBeDisabled();
  await expect(tree.getByRole('treeitem', { name: 'Assets' })).toBeHidden();

  await page.keyboard.press('ArrowUp');
  await expect(selected).toHaveAccessibleName('Notes');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowRight');
  await expect(selected).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('ArrowRight');
  await expect(selected).toHaveAccessibleName('Assets');
  // Inside the items' own folder, yet a place they can go.
  await expect(selected).toBeEnabled();
  await expect(picker.moveButton).toBeEnabled();
  await page.keyboard.press('ArrowLeft');
  await expect(selected).toHaveAccessibleName('Q4 launch');
  await page.keyboard.press('ArrowLeft');
  await expect(selected).toHaveAttribute('aria-expanded', 'false');

  // Shared folders come after My Drive.
  await page.keyboard.press('End');
  await expect(selected).toHaveAccessibleName('Team space');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(selected).toHaveAccessibleName('Specs');
  await expect(search).toHaveAttribute(
    'aria-activedescendant',
    (await selected.getAttribute('id')) ?? ''
  );
  await page.keyboard.press('Enter');

  await expect(picker.dialog).toBeHidden();
  expect(movedTo(picker.moves)).toEqual(DOCUMENTS.map((id) => [id, ID.specs]));
  expect(await picker.outcome()).toEqual({
    kind: 'moved',
    folder: { id: ID.specs, name: 'Specs', count: 2 },
  });
});

test('moves items out of their folders into My Drive', async ({ page }) => {
  const picker = await openPicker(page);

  await page.keyboard.press('Home');
  await expect(picker.selected).toHaveAccessibleName('My Drive');
  await expect(picker.moveButton).toBeEnabled();
  await page.keyboard.press('Enter');

  await expect(picker.dialog).toBeHidden();
  expect(movedTo(picker.moves)).toEqual(DOCUMENTS.map((id) => [id, null]));
  expect(await picker.outcome()).toEqual({
    kind: 'moved',
    folder: { id: null, name: 'My Drive', count: 2 },
  });
});

test('never moves a folder into itself or a folder inside it', async ({
  page,
}) => {
  const picker = await openPicker(page, '?folder');
  const { selected, tree } = picker;
  const projects = tree.getByRole('treeitem', { name: 'Projects' });

  // Projects sits in My Drive, so My Drive is where it already is.
  await expect(selected).toHaveAccessibleName('My Drive');
  await expect(selected).toHaveAccessibleDescription('Current');
  await expect(projects).toHaveAccessibleDescription('Being moved');

  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expect(selected).toHaveAccessibleName('Projects');
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(selected).toHaveAccessibleName('Archive');
  await expect(selected).toHaveAccessibleDescription(
    'Inside a folder being moved'
  );
  await expect(picker.moveButton).toBeDisabled();
  await page.keyboard.press('Enter');
  await tree
    .getByRole('treeitem', { name: 'Archive' })
    .locator('[data-folder-row]')
    .dblclick();
  await expect(picker.dialog).toBeVisible();
  expect(picker.moves).toEqual([]);

  await tree
    .getByRole('treeitem', { name: 'Personal' })
    .locator('[data-folder-row]')
    .click();
  await expect(selected).toHaveAccessibleName('Personal');
  await picker.moveButton.click();

  await expect(picker.dialog).toBeHidden();
  expect(movedTo(picker.moves)).toEqual([[ID.projects, ID.personal]]);
});

test('creates a folder inside the chosen one and moves there', async ({
  page,
}) => {
  const picker = await openPicker(page);
  const { dialog, search, selected, tree } = picker;
  const personal = tree.getByRole('treeitem', { name: 'Personal' });
  const newFolder = dialog.getByRole('button', { name: 'New folder' });
  const nameField = dialog.getByRole('textbox', { name: 'New folder name' });

  // A click chooses a row and leaves the keyboard in the search field.
  await personal.locator('[data-folder-row]').first().click();
  await expect(selected).toHaveAccessibleName('Personal');
  await expect(search).toBeFocused();

  await newFolder.click();
  await expect(personal.getByRole('group').getByRole('textbox')).toBeFocused();
  // Escape closes the name field, not the dialog.
  await page.keyboard.press('Escape');
  await expect(nameField).toBeHidden();
  await expect(dialog).toBeVisible();
  await expect(search).toBeFocused();

  await newFolder.click();
  await nameField.fill('Receipts');
  await page.keyboard.press('Enter');

  const receipts = personal.getByRole('treeitem', { name: 'Receipts' });
  await expect(receipts).toBeVisible();
  await expect(selected).toHaveAccessibleName('Receipts');
  expect(picker.creates).toEqual([
    expect.objectContaining({ name: 'Receipts', projectParentId: ID.personal }),
  ]);
  await expect(search).toBeFocused();
  await page.keyboard.press('Enter');

  await expect(dialog).toBeHidden();
  expect(movedTo(picker.moves)).toEqual(
    DOCUMENTS.map((id) => [id, ID.created])
  );
});

test('Cancel with a new folder’s name typed creates nothing', async ({
  page,
}) => {
  const picker = await openPicker(page);
  const { dialog } = picker;

  await dialog.getByRole('button', { name: 'New folder' }).click();
  // Typed at a person's pace: the field commits on blur once it has settled.
  await dialog
    .getByRole('textbox', { name: 'New folder name' })
    .pressSequentially('Half typed', { delay: 30 });
  await dialog.getByRole('button', { name: 'Cancel' }).click();

  await expect(dialog).toBeHidden();
  expect(await picker.outcome()).toEqual({ kind: 'cancelled' });
  expect(picker.creates).toEqual([]);
  expect(picker.moves).toEqual([]);
});

test('typing switches to a flat list that tells same-named folders apart', async ({
  page,
}) => {
  const picker = await openPicker(page);
  const { dialog, search } = picker;
  const results = dialog.getByRole('listbox');

  await search.fill('notes');
  await expect(dialog.getByRole('tree')).toBeHidden();
  const options = results.getByRole('option');
  await expect(options).toHaveCount(2);
  await expect(results.getByText('My Drive / Projects')).toBeVisible();
  await expect(results.getByText('My Drive', { exact: true })).toBeVisible();

  const chosen = results.getByRole('option', { selected: true });
  await expect(chosen).toHaveCount(1);
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowUp');
  await page.keyboard.press('ArrowDown');
  const target = (await chosen.textContent())?.includes('Projects')
    ? ID.projectNotes
    : ID.notes;

  // A name no folder has offers to create it.
  await search.fill('Invoices');
  await expect(options).toHaveCount(1);
  await expect(options).toHaveAccessibleName('New folder “Invoices”');
  await search.fill('');
  await expect(dialog.getByRole('tree')).toBeVisible();

  await search.fill('notes');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('Enter');

  await expect(dialog).toBeHidden();
  expect(movedTo(picker.moves)).toEqual(DOCUMENTS.map((id) => [id, target]));
});

test('Escape in the search field closes the picker without moving', async ({
  page,
}) => {
  const picker = await openPicker(page);

  await page.keyboard.press('Escape');

  await expect(picker.dialog).toBeHidden();
  expect(picker.moves).toEqual([]);
  expect(await picker.outcome()).toEqual({ kind: 'cancelled' });
});
