import { expect, type Locator, type Page, test } from '@playwright/test';
import en from '../../../../lib/i18n/locales/en';
import { CALENDAR_HEADER_BROWSER_PORT } from './port';

const ORIGIN = `http://127.0.0.1:${CALENDAR_HEADER_BROWSER_PORT}`;

// A cold dev server takes most of a minute to serve the sidebar's first load.
test.describe.configure({ timeout: 120_000 });
test.use({ viewport: { width: 900, height: 900 } });

const words = en.calendar;

function sidebar(page: Page) {
  return page.getByRole('complementary', {
    name: words.navigation,
    exact: true,
  });
}

/** Section keys in the order the sidebar shows them. */
function order(page: Page) {
  return sidebar(page)
    .locator('[data-view-sidebar-content] > [data-sidebar-section]')
    .evaluateAll((sections) =>
      sections.map((section) => (section as HTMLElement).dataset.sidebarSection)
    );
}

function heading(page: Page, name: string) {
  return sidebar(page).getByRole('button', { name, exact: true });
}

function dropLine(page: Page) {
  return sidebar(page).locator('[data-sidebar-section-drop]');
}

async function center(locator: Locator) {
  const box = await locator.boundingBox();
  if (!box) throw new Error('Missing drag target');
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

/** Press a section's heading, move onto another section, and hold there. */
async function dragOver(page: Page, source: Locator, target: Locator) {
  const from = await center(source);
  const to = await center(target);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x, from.y + 12, { steps: 3 });
  await page.mouse.move(to.x, to.y, { steps: 12 });
}

async function open(page: Page) {
  await page.goto(`${ORIGIN}/sidebar.html?viewer`);
  await page.evaluate(() => localStorage.clear());
  await page.reload();
  await expect(heading(page, words.upcomingEvents)).toBeVisible();
}

const DEFAULT_ORDER = ['month', 'booking-links', 'upcoming', 'calendars'];

// Class web-sidebar-section-reorder: when this fails, dragging a section by
// its heading shows the drag card, but no line marks where it will land and
// the drop leaves the sections where they were.
test('a section dragged by its heading shows where it lands, moves there and stays after a reload', async ({
  page,
}) => {
  await open(page);
  expect(await order(page)).toEqual(DEFAULT_ORDER);

  await dragOver(
    page,
    heading(page, words.upcomingEvents),
    heading(page, words.bookingLinks)
  );
  await expect(dropLine(page)).toHaveCount(1);
  await expect(
    sidebar(page).locator(
      '[data-sidebar-section="booking-links"] > [data-sidebar-section-drop="top"]'
    )
  ).toBeVisible();
  await page.mouse.up();
  await expect(dropLine(page)).toHaveCount(0);
  await expect
    .poll(() => order(page))
    .toEqual(['month', 'upcoming', 'booking-links', 'calendars']);
  // A drag never toggles the section it started on.
  await expect(heading(page, words.upcomingEvents)).toHaveAttribute(
    'aria-expanded',
    'true'
  );

  await dragOver(
    page,
    heading(page, words.upcomingEvents),
    heading(page, words.calendars)
  );
  await expect(
    sidebar(page).locator(
      '[data-sidebar-section="calendars"] > [data-sidebar-section-drop="bottom"]'
    )
  ).toBeVisible();
  await page.mouse.up();
  await expect
    .poll(() => order(page))
    .toEqual(['month', 'booking-links', 'calendars', 'upcoming']);

  // Above the unnamed month, which takes drops like any other section.
  await dragOver(
    page,
    heading(page, words.calendars),
    sidebar(page).locator('[data-sidebar-section="month"]')
  );
  await expect(
    sidebar(page).locator(
      '[data-sidebar-section="month"] > [data-sidebar-section-drop="top"]'
    )
  ).toBeVisible();
  await page.mouse.up();
  await expect
    .poll(() => order(page))
    .toEqual(['calendars', 'month', 'booking-links', 'upcoming']);

  await page.reload();
  await expect(heading(page, words.upcomingEvents)).toBeVisible();
  expect(await order(page)).toEqual([
    'calendars',
    'month',
    'booking-links',
    'upcoming',
  ]);
});

test('Escape during a drag leaves the sections where they were', async ({
  page,
}) => {
  await open(page);
  await dragOver(
    page,
    heading(page, words.upcomingEvents),
    heading(page, words.bookingLinks)
  );
  await expect(dropLine(page)).toHaveCount(1);
  await page.keyboard.press('Escape');
  await expect(dropLine(page)).toHaveCount(0);
  await page.mouse.up();
  expect(await order(page)).toEqual(DEFAULT_ORDER);
});

test('a section moves by keyboard from its Reorder control and stays after a reload', async ({
  page,
}) => {
  await open(page);
  const control = sidebar(page).getByRole('button', {
    name: en.channelSections.reorderSection.replace(
      '{{name}}',
      words.calendars
    ),
    exact: true,
  });
  await control.focus();
  await page.keyboard.press('ArrowUp');
  await expect
    .poll(() => order(page))
    .toEqual(['month', 'booking-links', 'calendars', 'upcoming']);
  await expect(control).toBeFocused();
  await page.keyboard.press('ArrowUp');
  await expect
    .poll(() => order(page))
    .toEqual(['month', 'calendars', 'booking-links', 'upcoming']);

  await page.reload();
  await expect(heading(page, words.upcomingEvents)).toBeVisible();
  expect(await order(page)).toEqual([
    'month',
    'calendars',
    'booking-links',
    'upcoming',
  ]);
});
