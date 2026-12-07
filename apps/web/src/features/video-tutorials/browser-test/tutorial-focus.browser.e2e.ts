import { expect, type Page, test } from '@playwright/test';

const fixture =
  '/src/features/video-tutorials/browser-test/tutorial-focus.html';

let pageErrors: string[] = [];

test.afterEach(() => {
  expect(pageErrors).toEqual([]);
});

async function open(page: Page) {
  pageErrors = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.goto(fixture, { waitUntil: 'networkidle' });
  const drive = page.getByRole('region', { name: 'Drive' });
  const tasks = page.getByRole('region', { name: 'Tasks' });
  // The first load of a fresh Vite server transforms the app's modules.
  await expect(tasks.locator('[data-tutorial-entry]')).toBeVisible({
    timeout: 45000,
  });
  const entry = (region: typeof drive, title: RegExp) => {
    const open = region.getByRole('button', { name: title });
    const root = region
      .locator('[data-tutorial-entry]')
      .filter({ has: page.getByRole('button', { name: title }) });
    return { open, dismiss: root.getByRole('button', { name: 'Dismiss' }) };
  };
  const dialog = page.getByRole('dialog');
  return {
    files: page.getByRole('grid', { name: 'Files' }),
    taskList: page.getByRole('grid', { name: 'Tasks' }),
    sidebarEntries: drive.locator('[data-tutorial-entry]'),
    docs: entry(drive, /Macro Docs/),
    spreadsheets: entry(drive, /Macro Spreadsheets/),
    row: entry(tasks, /Macro Tasks/),
    calendarView: page.getByRole('region', { name: 'Calendar' }),
    calendar: entry(
      page.getByRole('region', { name: 'Calendar' }),
      /Macro Calendar/
    ),
    dialog,
    // The dialog has opened once it has taken the keyboard and finished
    // animating in.
    opened: async () => {
      await expect(
        dialog.getByRole('button', { name: 'Close video' })
      ).toBeFocused();
      await dialog.evaluate((element) =>
        Promise.all(
          element
            .getAnimations({ subtree: true })
            .map((animation) => animation.finished)
        )
      );
    },
  };
}

test('Escape on the video gives the keyboard back to the row that opened it', async ({
  page,
}) => {
  const { row, dialog, opened } = await open(page);
  await row.open.focus();
  await page.keyboard.press('Enter');
  await opened();

  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(row.open).toBeFocused();
});

test('After Escape on the video, the view’s own keys answer again', async ({
  page,
}) => {
  const { calendar, dialog, opened } = await open(page);
  await calendar.open.focus();
  await page.keyboard.press('Enter');
  await opened();

  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  await expect(calendar.open).toBeFocused();
  await page.keyboard.press('t');
  await expect(page.getByTestId('calendar-key')).toHaveText('Today');
});

test('Closing the video with its X gives the keyboard back to the sidebar tutorial that opened it', async ({
  page,
}) => {
  const { spreadsheets, dialog, opened } = await open(page);
  await spreadsheets.open.click();
  await opened();

  await dialog.getByRole('button', { name: 'Close video' }).click();
  await expect(dialog).toBeHidden();
  await expect(spreadsheets.open).toBeFocused();
});

test('Dismiss from the keyboard moves it to the next tutorial in the group', async ({
  page,
}) => {
  const { docs, spreadsheets, sidebarEntries } = await open(page);
  await docs.dismiss.focus();
  await page.keyboard.press('Enter');

  await expect(sidebarEntries).toHaveCount(1);
  await expect(spreadsheets.open).toBeFocused();
});

test('Dismiss from the keyboard on the last tutorial in the group moves it to the one before', async ({
  page,
}) => {
  const { docs, spreadsheets, sidebarEntries } = await open(page);
  await spreadsheets.dismiss.focus();
  await page.keyboard.press('Space');

  await expect(sidebarEntries).toHaveCount(1);
  await expect(docs.open).toBeFocused();
});

test('Dismiss from the keyboard on the group’s only tutorial moves it to the list', async ({
  page,
}) => {
  const { docs, files, sidebarEntries } = await open(page);
  await docs.dismiss.focus();
  await page.keyboard.press('Enter');
  await expect(sidebarEntries).toHaveCount(1);

  // The keyboard is on the tutorial that is left; Tab reaches its Dismiss.
  await page.keyboard.press('Tab');
  await page.keyboard.press('Enter');
  await expect(sidebarEntries).toHaveCount(0);
  await expect(files).toBeFocused();
});

test('Dismiss from the keyboard on a list’s tutorial row moves it to that list', async ({
  page,
}) => {
  const { row, taskList } = await open(page);
  await row.dismiss.focus();
  await page.keyboard.press('Enter');

  await expect(row.open).toHaveCount(0);
  await expect(taskList).toBeFocused();
});

test('Dismiss from the keyboard with no list beside the tutorial moves it to the view, whose keys still answer', async ({
  page,
}) => {
  const { calendar, calendarView } = await open(page);
  await calendar.dismiss.focus();
  await page.keyboard.press('Enter');

  await expect(calendar.open).toHaveCount(0);
  await expect(calendarView).toBeFocused();
  await page.keyboard.press('t');
  await expect(page.getByTestId('calendar-key')).toHaveText('Today');
});

test('Dismiss with the mouse leaves the keyboard where it was', async ({
  page,
}) => {
  const { row, taskList } = await open(page);
  await taskList.focus();
  await row.open.hover();
  await row.dismiss.click();

  await expect(row.open).toHaveCount(0);
  await expect(taskList).toBeFocused();
});
