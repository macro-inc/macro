import {
  expect,
  type Locator,
  type Page,
  type Request,
  test,
} from '@playwright/test';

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
  reviews: folderId(11),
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

type StubOptions = {
  extra?: StubFolder[];
  /** Holds the folder list until it resolves. */
  foldersLoaded?: Promise<void>;
  /** Holds every move until it resolves. */
  movesLanded?: Promise<void>;
  /** Holds every folder create until it resolves. */
  createsLanded?: Promise<void>;
};

/**
 * Answers the folder list, moves and folder creates the way Drive's backend
 * does, and records each write. Every other backend call is refused.
 */
async function stubBackend(page: Page, options: StubOptions = {}) {
  const folders = [...FOLDERS, ...(options.extra ?? [])];
  const moves: MoveInput[] = [];
  const creates: CreateBody[] = [];
  let foldersAnswered = 0;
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
      if (body.operationName === 'DriveFolders') {
        await options.foldersLoaded;
        await route.fulfill({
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
        foldersAnswered++;
        return;
      }
      if (body.operationName === 'MoveEntities') {
        const inputs: MoveInput[] = body.variables.inputs;
        moves.push(...inputs);
        await options.movesLanded;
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
      await options.createsLanded;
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
  return { moves, creates, foldersAnswered: () => foldersAnswered };
}

const FIXTURE = '/src/features/entity/browser-test/move-to-folder.html';

/**
 * Loads the fixture, again if a host network change cancelled its startup.
 * `ready` waits for the load; by default, for the network to go quiet.
 */
async function openFixture(
  page: Page,
  path: string,
  ready: () => Promise<unknown> = () => page.waitForLoadState('networkidle')
) {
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
      try {
        await ready();
      } catch (error) {
        if (!networkChanged) throw error;
      }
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

/** A promise and the call that resolves it. */
function gate() {
  let open = () => {};
  const opened = new Promise<void>((resolve) => {
    open = resolve;
  });
  return { opened, open };
}

function pickerParts(page: Page) {
  const dialog = page.getByRole('dialog');
  const tree = dialog.getByRole('tree');
  return {
    dialog,
    tree,
    search: dialog.getByRole('combobox'),
    selected: tree.getByRole('treeitem', { selected: true }),
    moveButton: dialog.getByRole('button', { name: 'Move', exact: true }),
    outcome: () => page.evaluate(() => window.moveOutcome),
  };
}

async function openPicker(page: Page, query = '', options: StubOptions = {}) {
  const backend = await stubBackend(page, options);
  await openFixture(page, `${FIXTURE}${query}`);
  const parts = pickerParts(page);
  await expect(
    parts.tree.getByRole('treeitem', { name: 'Personal' })
  ).toBeVisible({ timeout: 30_000 });
  return { ...backend, ...parts };
}

const movedTo = (moves: MoveInput[]) =>
  moves.map(({ entity, projectId }) => [entity.id, projectId]);

/**
 * Expects the search field to point at the row. A row that can't take the
 * items is reached this way but never selected.
 */
async function expectReached(search: Locator, row: Locator) {
  await expect(search).toHaveAttribute(
    'aria-activedescendant',
    (await row.getAttribute('id')) ?? 'no row'
  );
}

test('picks a folder with the keyboard alone, starting on the items’ folder', async ({
  page,
}) => {
  const picker = await openPicker(page);
  const { search, selected, tree } = picker;
  const q4 = tree.getByRole('treeitem', { name: 'Q4 launch' });

  await expect(search).toBeFocused();
  await expectReached(search, q4);
  await expect(q4).toHaveAccessibleDescription('Current');
  await expect(selected).toHaveCount(0);
  await expect(picker.moveButton).toBeDisabled();
  await expect(tree.getByRole('treeitem', { name: 'Assets' })).toBeHidden();

  await page.keyboard.press('ArrowUp');
  await expect(selected).toHaveAccessibleName('Notes');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowRight');
  await expect(q4).toHaveAttribute('aria-expanded', 'true');
  await page.keyboard.press('ArrowRight');
  await expect(selected).toHaveAccessibleName('Assets');
  // Inside the items' own folder, yet a place they can go.
  await expect(selected).toBeEnabled();
  await expect(picker.moveButton).toBeEnabled();
  await page.keyboard.press('ArrowLeft');
  await expectReached(search, q4);
  await page.keyboard.press('ArrowLeft');
  await expect(q4).toHaveAttribute('aria-expanded', 'false');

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
    folder: { id: ID.specs, name: 'Specs', count: 2, afterClose: false },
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
    folder: { id: null, name: 'My Drive', count: 2, afterClose: false },
  });
});

test('never moves a folder into itself or a folder inside it', async ({
  page,
}) => {
  const picker = await openPicker(page, '?folder');
  const { search, selected, tree } = picker;
  const myDrive = tree.getByRole('treeitem', { name: 'My Drive' });
  const projects = tree.getByRole('treeitem', { name: 'Projects' });
  const archive = tree.getByRole('treeitem', { name: 'Archive' });

  // Projects sits in My Drive, so My Drive is where it already is.
  await expectReached(search, myDrive);
  await expect(myDrive).toHaveAccessibleDescription('Current');
  await expect(selected).toHaveCount(0);
  await expect(projects).toHaveAccessibleDescription('Being moved');

  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await page.keyboard.press('ArrowDown');
  await expectReached(search, projects);
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expectReached(search, archive);
  await expect(archive).toHaveAccessibleDescription(
    'Inside a folder being moved'
  );
  await expect(selected).toHaveCount(0);
  await expect(picker.moveButton).toBeDisabled();
  await page.keyboard.press('Enter');
  await archive.locator('[data-folder-row]').dblclick();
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
  // Other branches still open and close while the field is in a folder
  // with none of its own.
  const projects = tree.getByRole('treeitem', { name: 'Projects' });
  await expect(projects).toHaveAttribute('aria-expanded', 'true');
  await projects.locator('[data-folder-row]').first().locator('button').click();
  await expect(projects).toHaveAttribute('aria-expanded', 'false');
  await expect(nameField).toHaveValue('Receipts');
  await nameField.press('Enter');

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

test('search and the tree wait while a new folder is being written', async ({
  page,
}) => {
  const landed = gate();
  const picker = await openPicker(page, '', { createsLanded: landed.opened });
  const { dialog, search, selected } = picker;
  const nameField = dialog.getByRole('textbox', { name: 'New folder name' });

  await dialog.getByRole('button', { name: 'New folder' }).click();
  await nameField.fill('Receipts');
  await page.keyboard.press('Enter');
  await expect.poll(() => picker.creates.length).toBe(1);
  // Results would replace the tree, and the field whose write is running.
  await expect(search).toBeDisabled();
  await expect(nameField).toBeVisible();
  // So would closing the branch the field is in.
  const myDrive = picker.tree.getByRole('treeitem', { name: 'My Drive' });
  await myDrive.locator('[data-folder-row]').first().locator('button').click();
  await expect(myDrive).toHaveAttribute('aria-expanded', 'true');
  await expect(nameField).toBeVisible();

  landed.open();
  await expect(selected).toHaveAccessibleName('Receipts');
  await expect(search).toBeEnabled();
  await expect(search).toBeFocused();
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

test('Tab to Cancel with a new folder’s name typed creates nothing', async ({
  page,
}) => {
  const picker = await openPicker(page);
  const { dialog } = picker;
  const nameField = dialog.getByRole('textbox', { name: 'New folder name' });
  const cancel = dialog.getByRole('button', { name: 'Cancel' });

  await dialog.getByRole('button', { name: 'New folder' }).click();
  await nameField.pressSequentially('Half typed', { delay: 30 });
  for (let step = 0; step < 5; step++) {
    if (await cancel.evaluate((button) => button === document.activeElement))
      break;
    await page.keyboard.press('Tab');
  }
  await expect(cancel).toBeFocused();
  // Leaving the field kept the name for Enter, not created it.
  await expect(nameField).toHaveValue('Half typed');
  expect(picker.creates).toEqual([]);
  await page.keyboard.press('Enter');

  await expect(dialog).toBeHidden();
  expect(await picker.outcome()).toEqual({ kind: 'cancelled' });
  expect(picker.creates).toEqual([]);
  expect(picker.moves).toEqual([]);
});

test('Cancel during a move reports it as finished after close', async ({
  page,
}) => {
  const landed = gate();
  const picker = await openPicker(page, '', { movesLanded: landed.opened });

  await page.keyboard.press('Home');
  await picker.moveButton.click();
  await expect.poll(() => picker.moves.length).toBe(DOCUMENTS.length);
  await picker.dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(picker.dialog).toBeHidden();
  expect(await picker.outcome()).toEqual({ kind: 'cancelled' });

  landed.open();
  // The caller still hears of the move, marked so it leaves focus alone.
  await expect
    .poll(() => picker.outcome())
    .toEqual({
      kind: 'moved',
      folder: { id: null, name: 'My Drive', count: 2, afterClose: true },
    });
});

test('Cancel while a new folder is being made moves nothing there', async ({
  page,
}) => {
  const landed = gate();
  const picker = await openPicker(page, '', { createsLanded: landed.opened });

  // The search's New folder row makes the folder, then moves there.
  await picker.search.fill('Invoices');
  await page.keyboard.press('Enter');
  await expect.poll(() => picker.creates.length).toBe(1);
  await picker.dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(picker.dialog).toBeHidden();

  // The create records the folder in history, then reads the folder list
  // the fixture keeps mounted again; a move would follow that answer.
  const answered = picker.foldersAnswered();
  landed.open();
  await expect.poll(() => picker.foldersAnswered()).toBeGreaterThan(answered);
  // Nothing to wait for when nothing follows: give a move time to start.
  await page.waitForTimeout(500);
  expect(picker.moves).toEqual([]);
  expect(await picker.outcome()).toEqual({ kind: 'cancelled' });
});

test('typing a search while naming a new folder leaves the name field', async ({
  page,
}) => {
  const picker = await openPicker(page);
  const { dialog, search } = picker;
  const nameField = dialog.getByRole('textbox', { name: 'New folder name' });

  await dialog.getByRole('button', { name: 'New folder' }).click();
  await nameField.pressSequentially('Half typed', { delay: 30 });
  await search.click();
  await search.pressSequentially('personal');

  // The results replace the tree and the field with it: Move works again.
  await expect(nameField).toBeHidden();
  await expect(
    dialog.getByRole('listbox').getByRole('option', { selected: true })
  ).toHaveAccessibleName(/^Personal/);
  await expect(picker.moveButton).toBeEnabled();
  await page.keyboard.press('Enter');

  await expect(dialog).toBeHidden();
  expect(picker.creates).toEqual([]);
  expect(movedTo(picker.moves)).toEqual(
    DOCUMENTS.map((id) => [id, ID.personal])
  );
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

test('a folder list that loads after typing never changes what Enter moves to', async ({
  page,
}) => {
  const loaded = gate();
  const backend = await stubBackend(page, { foldersLoaded: loaded.opened });
  const { dialog, search, moveButton } = pickerParts(page);
  const results = dialog.getByRole('listbox');
  const chosen = results.getByRole('option', { selected: true });
  // The held folder list keeps the network busy: wait for the field instead.
  await openFixture(page, FIXTURE, () =>
    expect(search).toBeFocused({ timeout: 30_000 })
  );

  await search.fill('Personal');
  await expect(chosen).toHaveAccessibleName('New folder “Personal”');

  // The folder exists after all: its row replaces the offer to create it.
  loaded.open();
  await expect(results.getByText('Personal', { exact: true })).toBeVisible();
  await expect(chosen).toHaveCount(0);
  await expect(moveButton).toBeDisabled();
  await page.keyboard.press('Enter');
  await expect(dialog).toBeVisible();
  expect(backend.creates).toEqual([]);
  expect(backend.moves).toEqual([]);

  await page.keyboard.press('ArrowDown');
  await expect(chosen).toContainText('Personal');
  await page.keyboard.press('Enter');

  await expect(dialog).toBeHidden();
  expect(movedTo(backend.moves)).toEqual(
    DOCUMENTS.map((id) => [id, ID.personal])
  );
});

test('hovering a cut-short result shows its whole path', async ({ page }) => {
  const name = 'Quarterly planning, retrospectives and roadmap reviews';
  const picker = await openPicker(page, '', {
    extra: [{ id: ID.reviews, name, parentId: ID.specs, ownerId: TEAMMATE }],
  });

  await picker.search.fill('retrospectives');
  // The chosen result shows all of itself; move off it to cut this one short.
  await page.keyboard.press('ArrowDown');
  await expect(
    picker.dialog.getByRole('option', { selected: true })
  ).toHaveAccessibleName('New folder “retrospectives”');
  await picker.dialog.getByRole('option').getByText(name).hover();

  // The dialog hides the rest of the page from the accessibility tree, the
  // portalled tooltip included, so find it by its role attribute.
  const tooltip = page.locator('[role="tooltip"]');
  await expect(tooltip).toBeVisible();
  await expect(tooltip).toHaveText(
    `Shared folders / Team space / Specs / ${name}`
  );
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
