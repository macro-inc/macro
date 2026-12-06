import { expect, type Locator, type Page, test } from '@playwright/test';
import {
  openFixture,
  serveFromNode,
} from '../../calendar/browser-test/serve-from-node';

test.beforeEach(({ page }) => serveFromNode(page));

const deliverJoinRequests = (page: Page) =>
  page.evaluate(() => window.calendarPreview.deliverJoinRequests());
const deliverContacts = (page: Page) =>
  page.evaluate(() => window.calendarPreview.deliverContacts());

// The two guest editors in the attendees header share one popover (a sheet
// on phones): Add guests for whoever may invite, Forward invitation for a
// guest who may not.
const GUEST_EDITORS = [
  {
    kind: 'add',
    label: 'Add guests',
    added: 'New guests',
    action: 'Send invitations',
  },
  {
    kind: 'forward',
    label: 'Forward invitation',
    added: 'Forward to',
    action: 'Forward',
  },
] as const;
type GuestEditor = (typeof GUEST_EDITORS)[number];

async function openDetails(page: Page, query: string) {
  await openFixture(page, `/?${query}`);
  const anchor = page.getByRole('button', {
    name: 'Planning review',
    exact: true,
  });
  await anchor.click();
  const details = page.getByRole('dialog', { name: 'Planning review' });
  await expect(details).toBeVisible();
  // Kobalte places the popover after it mounts; wait until it is beside the anchor.
  await expect
    .poll(async () => (await details.boundingBox())?.x ?? 0)
    .toBeGreaterThan(((await anchor.boundingBox())?.x ?? 0) + 1);
  return { anchor, details };
}

async function box(locator: Locator) {
  const rect = await locator.boundingBox();
  if (!rect) throw new Error('Expected a laid-out element');
  return { ...rect, bottom: rect.y + rect.height };
}

async function openGuestEditor(page: Page, editor: GuestEditor, query: string) {
  const { anchor, details } = await openDetails(
    page,
    `guests=${editor.kind}&${query}`
  );
  const trigger = details.getByRole('button', {
    name: editor.label,
    exact: true,
  });
  await trigger.click();
  const dialog = page.getByRole('dialog', { name: editor.label });
  await expect(dialog).toBeVisible();
  return { anchor, trigger, dialog };
}

/** A point on empty Saturday time that neither popover covers. */
async function emptyTime(page: Page) {
  const point = await page.evaluate(() => {
    const column = document
      .querySelector('.fc-timegrid-col[data-date="2026-10-31"]')
      ?.getBoundingClientRect();
    if (!column) return null;
    const x = column.x + column.width / 2;
    for (const lane of document.querySelectorAll('.fc-timegrid-slot-lane')) {
      const rect = lane.getBoundingClientRect();
      const y = rect.y + rect.height / 2;
      if (y < innerHeight * 0.6 || y > innerHeight * 0.9) continue;
      const hit = document.elementFromPoint(x, y);
      if (hit?.closest('.fc') && !hit.closest('[role="dialog"]'))
        return { x, y };
    }
    return null;
  });
  if (!point) throw new Error('Expected empty grid time beside the popovers');
  return point;
}

/** Picks two people, then checks the picker, both of them and the action are fully visible. */
async function expectGuestEditorUsable(
  page: Page,
  editor: GuestEditor,
  dialog: ReturnType<Page['getByRole']>
) {
  for (const name of ['Avery Park', 'Blake Chen']) {
    await dialog.getByRole('option', { name }).click();
  }
  const added = dialog
    .getByRole('list', { name: editor.added })
    .getByRole('listitem');
  await expect(added).toHaveCount(2);
  await expect(dialog.getByPlaceholder('Add guests...')).toBeInViewport({
    ratio: 1,
  });
  for (const row of await added.all()) {
    await expect(row).toBeInViewport({ ratio: 1 });
  }
  await expect(
    dialog.getByRole('button', { name: editor.action, exact: true })
  ).toBeInViewport({ ratio: 1 });
  const viewport = page.viewportSize();
  const editorBox = await box(dialog);
  expect(editorBox.y).toBeGreaterThanOrEqual(0);
  expect(editorBox.bottom).toBeLessThanOrEqual(viewport?.height ?? 0);
}

test.describe('desktop popover', () => {
  test.skip(({ isMobile }) => isMobile, 'The phone shows a drawer');

  test.describe('tall window', () => {
    test.use({ viewport: { width: 1280, height: 1000 } });

    test('stays below the event when join requests arrive after opening', async ({
      page,
    }) => {
      const loaded = await openDetails(page, 'requests=loaded');
      const withRequests = (await box(loaded.details)).height;
      const pending = await openDetails(page, '');
      const opened = await box(pending.details);
      const withoutRequests = opened.height;
      // Where a start-aligned popover sits relative to its event's top.
      const startOffset = opened.y - (await box(pending.anchor)).y;
      expect(withRequests).toBeGreaterThan(withoutRequests + 40);

      // Leave enough room above for the full card at its current natural height.
      // The initial card fits below the event, but its expanded version does not.
      const viewportHeight = Math.ceil(withRequests * 2 + 64);
      await page.setViewportSize({ width: 1280, height: viewportHeight });
      const top = Math.round(
        viewportHeight - 8 - (withRequests + withoutRequests) / 2
      );
      const { anchor, details } = await openDetails(page, `top=${top}`);
      const event = await box(anchor);
      expect(event.bottom).toBeGreaterThan(withRequests + 16);
      const before = await box(details);
      expect(Math.abs(before.y - event.y - startOffset)).toBeLessThanOrEqual(1);

      await deliverJoinRequests(page);
      await expect(
        details.getByRole('region', { name: 'Requests to join' })
      ).toBeVisible();
      await expect
        .poll(async () => Math.abs((await box(details)).height - withRequests))
        .toBeLessThan(2);
      // The card resizes before Floating UI has updated its position.
      await expect
        .poll(async () => (await box(details)).bottom)
        .toBeLessThanOrEqual(viewportHeight);
      const after = await box(details);
      // It slides up by what no longer fits instead of flipping above the event.
      expect(before.y - after.y).toBeLessThanOrEqual(
        after.height - before.height + 1
      );
      expect(after.bottom).toBeGreaterThan(event.bottom + 1);
      await expect(
        details.getByRole('button', { name: 'Add as guest', exact: true })
      ).toBeInViewport({ ratio: 1 });
    });
  });

  test.describe('short window', () => {
    test.use({ viewport: { width: 1280, height: 560 } });

    test('slides the popover into view beside an event near the bottom', async ({
      page,
    }) => {
      const { anchor, details } = await openDetails(
        page,
        'requests=loaded&top=470'
      );
      const event = await box(anchor);
      const popover = await box(details);
      expect(popover.y).toBeGreaterThanOrEqual(0);
      expect(popover.bottom).toBeLessThanOrEqual(560);
      expect(popover.x).toBeGreaterThanOrEqual(event.x + event.width);
      await expect(
        details.getByRole('button', { name: 'Close event details' })
      ).toBeInViewport({ ratio: 1 });
      await expect(
        details.getByRole('button', { name: 'Add as guest', exact: true })
      ).toBeInViewport({ ratio: 1 });
    });
  });
});

test.describe('desktop guest editors', () => {
  test.skip(({ isMobile }) => isMobile, 'The phone shows a sheet');

  for (const editor of GUEST_EDITORS) {
    test.describe(editor.label, () => {
      test.describe('tall window', () => {
        test.use({ viewport: { width: 1280, height: 1000 } });

        test('moves above its button instead of squeezing when contacts arrive after it opens', async ({
          page,
        }) => {
          // Measure the editor before and after its suggestions arrive, and
          // where its button sits relative to the event.
          const measured = await openGuestEditor(page, editor, 'contacts=late');
          const empty = (await box(measured.dialog)).height;
          await deliverContacts(page);
          await expect
            .poll(async () => (await box(measured.dialog)).height)
            .toBeGreaterThan(empty + 100);
          const full = (await box(measured.dialog)).height;
          const buttonBottom =
            (await box(measured.trigger)).bottom -
            (await box(measured.anchor)).y;

          // Put the event where the editor fits below its button until the
          // suggestions arrive, with room above for the whole editor.
          const room = Math.round((empty + full) / 2);
          const top = Math.round(1000 - 8 - 4 - room - buttonBottom);
          const { anchor, trigger, dialog } = await openGuestEditor(
            page,
            editor,
            `contacts=late&top=${top}`
          );
          const button = await box(trigger);
          expect(
            Math.abs(button.bottom - (await box(anchor)).y - buttonBottom)
          ).toBeLessThanOrEqual(1);
          expect((await box(dialog)).y).toBeGreaterThan(button.bottom);

          await deliverContacts(page);
          await expect
            .poll(async () => (await box(dialog)).bottom)
            .toBeLessThan(button.y);
          await expectGuestEditorUsable(page, editor, dialog);
        });
      });

      test.describe('short window', () => {
        test.use({ viewport: { width: 1280, height: 560 } });

        test('slides into view beside an event near the bottom', async ({
          page,
        }) => {
          const { dialog } = await openGuestEditor(page, editor, 'top=470');
          await expectGuestEditorUsable(page, editor, dialog);
        });
      });

      test.describe('over the grid', () => {
        test.use({ viewport: { width: 1280, height: 1000 } });

        test('a click on empty time closes it without starting an event', async ({
          page,
        }) => {
          const { dialog } = await openGuestEditor(page, editor, 'grid');
          // Opening the editor schedules outside-press handling and autofocus.
          await expect(dialog.getByPlaceholder('Add guests...')).toBeFocused();
          const details = page.getByRole('dialog', { name: 'Planning review' });
          const created = page
            .getByRole('list', { name: 'New events' })
            .getByRole('listitem');
          const slot = await emptyTime(page);

          await page.mouse.click(slot.x, slot.y);
          await expect(dialog).toBeHidden();
          await expect(details).toBeVisible();
          await expect(created).toHaveCount(0);

          await page.mouse.click(slot.x, slot.y);
          await expect(details).toBeHidden();
          await expect(created).toHaveCount(0);

          await page.mouse.click(slot.x, slot.y);
          await expect(created).toHaveCount(1);
        });
      });
    });
  }
});

test('the phone sheets keep the picker, the chosen people and the action in view', async ({
  page,
  isMobile,
}) => {
  test.skip(!isMobile, 'Desktop shows a popover');
  for (const editor of GUEST_EDITORS) {
    await openFixture(page, `/?guests=${editor.kind}`);
    await page
      .getByRole('button', { name: 'Planning review', exact: true })
      .click();
    const drawer = page.getByRole('dialog', { name: 'Planning review' });
    await expect(drawer).toBeVisible();
    await drawer
      .getByRole('button', { name: editor.label, exact: true })
      .click();
    const sheet = page.getByRole('dialog', { name: editor.label });
    await expect(sheet).toBeVisible();
    await expectGuestEditorUsable(page, editor, sheet);
  }
});

test('the phone drawer shows join requests that arrive after it opens', async ({
  page,
  isMobile,
}) => {
  test.skip(!isMobile, 'Desktop shows a popover');
  await openFixture(page, '/');
  await page
    .getByRole('button', { name: 'Planning review', exact: true })
    .click();
  const drawer = page.getByRole('dialog', { name: 'Planning review' });
  await expect(drawer).toBeVisible();
  await expect(
    drawer.getByRole('region', { name: 'Requests to join' })
  ).toHaveCount(0);

  await deliverJoinRequests(page);
  const requests = drawer.getByRole('region', { name: 'Requests to join' });
  await expect(requests).toBeVisible();
  await requests
    .getByRole('button', { name: 'Add as guest', exact: true })
    .click();
  // The modal drawer hides the page behind it from the accessibility tree.
  await expect(page.locator('[aria-label="Preview action"]')).toHaveText(
    'Invited member@example.com'
  );
  await expect(requests).toHaveCount(0);
});

// The fixture's `?addresses=long` guests: one with a name, one known only by
// address. Neither address has a space to break at.
const NAMED_GUEST = {
  name: 'Rowan Field',
  address:
    'quarterly.planning.review.coordinator.northeast@facilities-and-operations.example.com',
};
const ADDRESS_ONLY_GUEST =
  'shared.conference.room.booking.notifications@resource-scheduling.example.com';

/** The address text, not just its row, wraps inside the details. */
async function expectAddressWraps(details: Locator, address: string) {
  const text = details.getByText(address, { exact: true });
  await expect(text).toHaveCount(1);
  await text.scrollIntoViewIfNeeded();
  const inside = await box(details);
  const line = await box(text);
  expect(line.x).toBeGreaterThanOrEqual(inside.x);
  expect(line.x + line.width).toBeLessThanOrEqual(inside.x + inside.width);
  expect(line.y).toBeGreaterThanOrEqual(inside.y);
  expect(line.bottom).toBeLessThanOrEqual(inside.bottom);
  const layout = await text.evaluate((element) => ({
    overflow: element.scrollWidth - element.clientWidth,
    lines:
      element.getBoundingClientRect().height /
      Number.parseFloat(getComputedStyle(element).lineHeight),
  }));
  expect(layout.overflow).toBeLessThanOrEqual(0);
  expect(layout.lines).toBeGreaterThan(1.5);
  return line;
}

test('long guest addresses wrap inside the popover and the phone drawer', async ({
  page,
  isMobile,
}) => {
  let details: Locator;
  if (isMobile) {
    await openFixture(page, '/?addresses=long');
    await page
      .getByRole('button', { name: 'Planning review', exact: true })
      .click();
    details = page.getByRole('dialog', { name: 'Planning review' });
    await expect(details).toBeVisible();
  } else {
    ({ details } = await openDetails(page, 'addresses=long'));
  }

  const name = details.getByText(NAMED_GUEST.name, { exact: true });
  await expect(name).toHaveCount(1);
  const address = await expectAddressWraps(details, NAMED_GUEST.address);
  expect(address.y).toBeGreaterThanOrEqual((await box(name)).bottom - 1);
  await expectAddressWraps(details, ADDRESS_ONLY_GUEST);
});

async function openSeries(page: Page, isMobile: boolean, query = 'series') {
  if (!isMobile) return (await openDetails(page, query)).details;
  await openFixture(page, `/?${query}`);
  await page
    .getByRole('button', { name: 'Planning review', exact: true })
    .click();
  const details = page.getByRole('dialog', { name: 'Planning review' });
  await expect(details).toBeVisible();
  return details;
}

// `?series` repeats on Thursdays at 9 pm in New York. Its occurrence comes
// without a zone, as the server sends it, so only the series names New York.
test.describe('a New York series read in UTC', () => {
  test.use({ timezoneId: 'UTC' });

  test("repeats on the reader's Fridays and gives its own time", async ({
    page,
    isMobile,
  }) => {
    const details = await openSeries(page, isMobile);

    await expect(
      details.getByText('Weekly on Friday', { exact: true })
    ).toBeVisible();
    await expect(details.getByText(/^Original time:/)).toHaveText(
      /^Original time: 9:00\sPM EDT · America\/New_York$/
    );
  });
});

test.describe('a New York series read in New York', () => {
  test.use({ timezoneId: 'America/New_York' });

  test('repeats on Thursdays without repeating its time', async ({
    page,
    isMobile,
  }) => {
    const details = await openSeries(page, isMobile);

    await expect(
      details.getByText('Weekly on Thursday', { exact: true })
    ).toBeVisible();
    await expect(details.getByText(/^Original time:/)).toHaveCount(0);
  });
});

// `?series=utc` keeps the series in UTC with its rule on Fridays, as Outlook
// keeps some meetings it imported from another calendar's invitation.
test.describe('a series Outlook keeps in UTC, read in New York', () => {
  test.use({ timezoneId: 'America/New_York' });

  test("repeats on the reader's Thursdays and names no original time", async ({
    page,
    isMobile,
  }) => {
    const details = await openSeries(page, isMobile, 'series=utc');

    await expect(
      details.getByText('Weekly on Thursday', { exact: true })
    ).toBeVisible();
    await expect(details.getByText(/^Original time:/)).toHaveCount(0);
  });
});
