import { CALENDAR_PERIODS } from '@app/features/calendar/core/periods';
import type { CalendarPeriodView } from '@app/features/calendar/types';
import { expect, type Page, test } from '@playwright/test';
import { CALENDAR_HEADER_BROWSER_PORT } from './port';

const ORIGIN = `http://127.0.0.1:${CALENDAR_HEADER_BROWSER_PORT}`;

type Sidebar = 'open' | 'closed';
type Setup = {
  width: number;
  sidebar: Sidebar;
  month?: string;
  view?: CalendarPeriodView;
  search?: boolean;
};
type Layout = {
  title: string;
  titleCut: boolean;
  rows: number;
  endsAtRight: boolean;
  height: number;
  gridTop: number;
  outside: string[];
  collapsed: string[];
};
type Measured = Setup & { header: Layout; skeleton: Layout };

// One page for every case: each relays it out in place, and loading it is
// most of the cost.
test.describe.configure({ mode: 'serial', timeout: 120_000 });

let page: Page;

test.beforeAll(async ({ browser }) => {
  page = await browser.newPage({ viewport: { width: 1960, height: 480 } });
  await page.goto(ORIGIN);
  await expect(
    page.locator('[data-fixture-pane="header"]').getByRole('heading')
  ).toBeVisible();
  await page.evaluate(async () => {
    await document.fonts.ready;
  });
});

test.afterAll(async () => {
  await page.close();
});

// Lays the page out for each setup in turn, in place, and measures the header
// and its skeleton two frames later: each collapses its labels when a resize
// observer reports the new width, in the first. Rows are counted from where
// the wrapping row's items sit, leaving out the hidden widest-month copy.
function measure(setups: Setup[]): Promise<Measured[]> {
  return page.evaluate(async (setups) => {
    const settle = () =>
      new Promise<void>((resolve) =>
        requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
      );
    const collapsedLabels = (bar: HTMLElement) => {
      const shown = [...bar.querySelectorAll<HTMLElement>('button')].filter(
        (button) => button.getClientRects().length > 0
      );
      const named = (prefix: string) =>
        shown.find((button) =>
          (button.getAttribute('aria-label') ?? '').startsWith(prefix)
        );
      const searchWidth = bar
        .querySelector('[data-calendar-header-search]')
        ?.getBoundingClientRect().width;
      return [
        searchWidth !== undefined && searchWidth <= 40 && 'search',
        !bar.querySelector('input[type="radio"]') && 'views',
        !named('New event')?.textContent?.includes('New') && 'new',
        named('Go to today')?.textContent?.trim() !== 'Today' && 'today',
      ].filter((name) => typeof name === 'string');
    };
    const layout = (pane: 'header' | 'skeleton') => {
      const root = document.querySelector(`[data-fixture-pane="${pane}"]`);
      const bar = root?.querySelector<HTMLElement>('[data-view-shell-top-bar]');
      const wrap = bar?.querySelector<HTMLElement>('.flex-wrap');
      const title =
        pane === 'header'
          ? bar?.querySelector<HTMLElement>('h1 button span')
          : [
              ...(bar?.querySelectorAll<HTMLElement>('[data-title-label]') ??
                []),
            ].find((label) => label.getClientRects().length > 0);
      if (!bar || !wrap || !title) throw new Error(`No ${pane} bar`);
      const box = bar.getBoundingClientRect();
      const row = wrap.getBoundingClientRect();
      const last = wrap.lastElementChild?.getBoundingClientRect();
      const centers = new Set(
        [...wrap.children]
          .map((item) => item.getBoundingClientRect())
          .filter((rect) => rect.height > 0)
          .map((rect) => Math.round((rect.top + rect.height / 2) / 8))
      );
      const outside = [
        ...bar.querySelectorAll<HTMLElement>(
          'button, .skeleton, [data-calendar-header-search], h1'
        ),
      ]
        .filter((control) => !control.closest('[data-month-title-width]'))
        // Search keeps both faces mounted: its icon hidden while the field
        // shows, and its field inert and clipped while collapsed.
        .filter((control) => control.getClientRects().length > 0)
        .filter((control) => !control.closest('[inert]'))
        .filter((control) => {
          const rect = control.getBoundingClientRect();
          return rect.left < box.left - 0.5 || rect.right > box.right + 0.5;
        })
        .map(
          (control) =>
            control.getAttribute('aria-label') ?? control.textContent ?? ''
        );
      const grid = root?.querySelector<HTMLElement>('[data-fixture-grid]');
      return {
        title: title.textContent ?? '',
        titleCut: title.scrollWidth > title.clientWidth,
        rows: centers.size,
        endsAtRight: Math.abs((last?.right ?? 0) - row.right) < 1,
        height: Math.round(box.height),
        gridTop: Math.round(grid?.getBoundingClientRect().top ?? 0),
        outside,
        collapsed: pane === 'header' ? collapsedLabels(bar) : [],
      };
    };
    const measured = [];
    for (const setup of setups) {
      window.calendarHeader.setWidth(setup.width);
      window.calendarHeader.setSidebarClosed(setup.sidebar === 'closed');
      window.calendarHeader.setSearchEnabled(setup.search ?? true);
      if (setup.month) window.calendarHeader.setMonth(setup.month);
      window.calendarHeader.setView(setup.view ?? 'dayGridMonth');
      await settle();
      measured.push({
        ...setup,
        header: layout('header'),
        skeleton: layout('skeleton'),
      });
    }
    return measured;
  }, setups);
}

const widths = (from: number, to: number, step: number) =>
  Array.from(
    { length: Math.floor((to - from) / step) + 1 },
    (_, index) => from + index * step
  );

// 1100-1920px windows: the sidebar takes 256px, and the app around the pane
// 65px.
const WINDOW_PANES: Setup[] = [
  ...[...widths(779, 1599, 4), 1599].map((width) => ({
    width,
    sidebar: 'open' as const,
  })),
  ...[...widths(1035, 1855, 4), 1855].map((width) => ({
    width,
    sidebar: 'closed' as const,
  })),
];

test('keeps the whole month and year on one row in 1100-1920px windows', async () => {
  for (const search of [true, false]) {
    const measured = await measure(
      WINDOW_PANES.map((pane) => ({ ...pane, search, month: '2026-09' }))
    );
    for (const { width, sidebar, header } of measured)
      expect(
        header,
        `${width}px, sidebar ${sidebar}, search ${search}`
      ).toMatchObject({
        title: 'September 2026',
        titleCut: false,
        rows: 1,
        endsAtRight: true,
        outside: [],
      });
  }
});

const NARROW_PANES = [400, 420, 440, 460, 480, 520, 560, 620, 700, 779, 860];

test('pages from January into the next year without moving the grid', async () => {
  const next = page.getByRole('button', { name: 'Next month' });
  for (const sidebar of ['open', 'closed'] as const) {
    for (const width of [...NARROW_PANES, 1040, 1119]) {
      const setup = { width, sidebar };
      const [january] = await measure([{ ...setup, month: '2026-01' }]);
      if (!january) throw new Error('Not measured');
      expect(
        january.header.rows,
        `${width}px, sidebar ${sidebar}`
      ).toBeLessThan(3);
      for (let month = 1; month <= 12; month++) {
        await next.click();
        const [shown] = await measure([setup]);
        if (!shown) throw new Error('Not measured');
        const { rows, endsAtRight, height, gridTop, outside } = shown.header;
        expect(
          { rows, endsAtRight, height, gridTop, outside },
          `${shown.header.title} at ${width}px, sidebar ${sidebar}`
        ).toEqual({
          rows: january.header.rows,
          endsAtRight: true,
          height: january.header.height,
          gridTop: january.header.gridTop,
          outside: january.header.outside,
        });
      }
    }
  }
});

// Every view from a 260px pane up, measured once per sidebar and Search setup
// for the checks below. Once the view tabs collapse, the view menu shows the
// current view's name, so each view is measured there.
const SWEEP_PANES = CALENDAR_PERIODS.flatMap((view) =>
  (view === 'dayGridMonth'
    ? [...widths(260, 1300, 4), 1599, 1855]
    : widths(260, 900, 4)
  ).map((width) => ({ width, view }))
);
const sweeps = new Map<string, Promise<Measured[]>>();
function sweep(sidebar: Sidebar, search: boolean) {
  const key = `${sidebar} ${search}`;
  const measured =
    sweeps.get(key) ??
    measure(SWEEP_PANES.map((pane) => ({ ...pane, sidebar, search })));
  sweeps.set(key, measured);
  return measured;
}

// The skeleton drops its labels where the header does, so it shows the
// header's title, "September 2026", "Sep 2026" or "Sep", and takes its rows.
// Within 8px of where the header changes either, subpixel rounding decides,
// so that check is skipped there.
for (const search of [true, false]) {
  for (const sidebar of ['open', 'closed'] as const) {
    test(`the loading skeleton takes the header's title and rows, sidebar ${sidebar}, search ${search ? 'on' : 'off'}`, async () => {
      const measured = await sweep(sidebar, search);
      measured.forEach(({ width, view, header, skeleton }, index) => {
        const near = measured
          .slice(Math.max(0, index - 2), index + 3)
          .filter((other) => other.view === view);
        const label = `${view} at ${width}px`;
        if (near.every((other) => other.header.title === header.title))
          expect(skeleton.title, label).toBe(header.title);
        if (near.every((other) => other.header.rows === header.rows))
          expect(skeleton.rows, label).toBe(header.rows);
      });
    });
  }
}

// Each label drops at one pane width and stays dropped in every narrower pane:
// a narrower pane never shows Today, New, the view tabs, inline Search or a
// longer title that a wider pane has dropped.
for (const search of [true, false]) {
  for (const sidebar of ['open', 'closed'] as const) {
    test(`a narrower pane keeps every label a wider one dropped, sidebar ${sidebar}, search ${search ? 'on' : 'off'}`, async () => {
      const measured = await sweep(sidebar, search);
      for (const view of CALENDAR_PERIODS) {
        const panes = measured
          .filter((pane) => pane.view === view)
          .sort((a, b) => a.width - b.width);
        panes.slice(1).forEach((wider, index) => {
          const narrower = panes[index];
          if (!narrower) return;
          const label = `${view} at ${narrower.width}px against ${wider.width}px`;
          expect(narrower.header.collapsed, label).toEqual(
            expect.arrayContaining(wider.header.collapsed)
          );
          expect(narrower.header.title.length, label).toBeLessThanOrEqual(
            wider.header.title.length
          );
        });
      }
    });
  }
}

// An open Search covers the controls of a one-row header, and opening it
// re-measures the header: the controls under it stay hidden and out of reach
// through every collapse step, tight gaps included.
test('an open Search hides the controls it covers in a one-row pane', async () => {
  const pane = page.locator('[data-fixture-pane="header"]');
  const [before] = await measure([
    { width: 420, sidebar: 'open', search: true, month: '2026-09' },
  ]);
  expect(before?.header).toMatchObject({ rows: 1 });
  expect(before?.header.collapsed).toContain('search');
  await pane.getByRole('button', { name: 'Search events' }).click();
  await expect(
    pane.getByRole('searchbox', { name: 'Search events' })
  ).toBeVisible();
  const reachable = await page.evaluate(async () => {
    for (let frame = 0; frame < 4; frame++)
      await new Promise((resolve) => requestAnimationFrame(resolve));
    const bar = document.querySelector<HTMLElement>(
      '[data-fixture-pane="header"] [data-view-shell-top-bar]'
    );
    const row = bar?.querySelector<HTMLElement>('.flex-wrap');
    if (!bar || !row) throw new Error('No header bar');
    return {
      gap: getComputedStyle(row).columnGap,
      shown: [...bar.querySelectorAll<HTMLElement>('button')]
        .filter((button) => button.getClientRects().length > 0)
        .filter((button) => !button.closest('[data-calendar-header-search]'))
        .filter((button) => !button.closest('[data-month-title-width]'))
        .filter((button) => {
          const style = getComputedStyle(button);
          return (
            style.visibility !== 'hidden' || style.pointerEvents !== 'none'
          );
        })
        .map(
          (button) => button.getAttribute('aria-label') ?? button.textContent
        ),
    };
  });
  expect(reachable).toEqual({ gap: '4px', shown: [] });
  await page.reload();
  await expect(pane.getByRole('heading')).toBeVisible();
});

// Escape in an open Search hands the keyboard back to the Search icon, and the
// collapse measure that follows starts again from nothing collapsed, showing
// the field for a moment: the icon must come out of it still focused, so Tab
// and Shift+Tab go on from it. Where Search is a field, Escape leaves the field
// and Tab and Shift+Tab go on from there.
test('Escape from Search keeps the keyboard at Search in every collapse state', async () => {
  const pane = page.locator('[data-fixture-pane="header"]');
  const icon = pane.getByRole('button', { name: 'Search events' });
  const field = pane.getByRole('searchbox', { name: 'Search events' });
  const settle = () =>
    page.evaluate(async () => {
      for (let frame = 0; frame < 4; frame++)
        await new Promise((resolve) => requestAnimationFrame(resolve));
    });
  const focused = () =>
    page.evaluate(() => {
      const active = document.activeElement;
      return {
        name: active?.getAttribute('aria-label') ?? active?.tagName,
        inHeader: !!active?.closest(
          '[data-fixture-pane="header"] [data-view-shell-top-bar]'
        ),
        inSearch: !!active?.closest('[data-calendar-header-search]'),
      };
    });
  const views: CalendarPeriodView[] = [
    'timeGridWeek',
    'timeGridDay',
    'dayGridMonth',
  ];
  const layouts = new Set<string>();
  for (const sidebar of ['open', 'closed'] as const) {
    for (const view of views) {
      for (const width of [400, 436, 480, 560, 700, 860, 1040, 1599]) {
        const [shown] = await measure([
          { width, view, sidebar, search: true, month: '2026-09' },
        ]);
        if (!shown) throw new Error('Not measured');
        const label = `${view} at ${width}px, sidebar ${sidebar}`;
        const collapsed = shown.header.collapsed.includes('search');
        if (!collapsed) layouts.add('field');
        else
          layouts.add(shown.header.rows > 1 ? 'icon, rows' : 'icon, one row');
        await (collapsed ? icon : field).click();
        await expect(field, label).toBeFocused();
        await page.keyboard.press('Escape');
        await settle();
        if (collapsed) await expect(icon, label).toBeFocused();
        else expect(await focused(), label).toMatchObject({ name: 'BODY' });
        await page.keyboard.press('Shift+Tab');
        const before = await focused();
        expect(before, `${label}: ${before.name}`).toMatchObject({
          inHeader: true,
          inSearch: false,
        });
        await page.keyboard.press('Tab');
        await expect(collapsed ? icon : field, label).toBeFocused();
        if (!collapsed) await page.keyboard.press('Escape');
        await page.evaluate(() =>
          (document.activeElement as HTMLElement | null)?.blur()
        );
        await settle();
      }
    }
  }
  expect([...layouts].sort()).toEqual(['field', 'icon, one row', 'icon, rows']);
});

// Escape inside Search's results closes them and whatever in them held focus:
// focus goes back to what opened them, the field or the Search icon. On the
// page body, the next Tab would start again from the top of the page.
test('Escape from inside the results gives the keyboard back to Search', async () => {
  const pane = page.locator('[data-fixture-pane="header"]');
  const icon = pane.getByRole('button', { name: 'Search events' });
  const field = pane.getByRole('searchbox', { name: 'Search events' });
  const results = page.getByRole('dialog');
  for (const width of [1599, 436]) {
    const [shown] = await measure([
      { width, view: 'timeGridWeek', sidebar: 'closed', search: true },
    ]);
    const collapsed = !!shown?.header.collapsed.includes('search');
    const label = `${width}px, ${collapsed ? 'icon' : 'field'}`;
    expect(collapsed, label).toBe(width === 436);
    await (collapsed ? icon : field).click();
    await page.keyboard.type('lunch');
    // A press on the results' empty space focuses them, as the preview of an
    // event outside the calendar's range takes focus when it opens.
    await results.click({ position: { x: 4, y: 4 } });
    await expect(results, label).toBeFocused();

    await page.keyboard.press('Escape');
    await expect(results, label).toBeHidden();
    await expect(collapsed ? icon : field, label).toBeFocused();
    if (!collapsed) {
      await expect(field, label).toHaveValue('lunch');
      // Enter has no result to open while they're closed; an arrow opens them.
      await page.keyboard.press('Enter');
      await expect(results, label).toBeHidden();
      await expect(field, label).toBeFocused();
      await page.keyboard.press('ArrowDown');
      await expect(results, label).toBeVisible();
      await expect(field, label).toBeFocused();
      await page.keyboard.press('Escape');
      await expect(results, label).toBeHidden();
      await page.keyboard.press('Tab');
      await expect(
        pane.getByRole('button', { name: 'Exact match' }),
        label
      ).toBeFocused();
    }

    await (collapsed ? icon : field).click();
    await field.fill('');
    await page.keyboard.press('Escape');
  }
});

// The first letter typed into an open Search adds its exact-match button, and
// the header measures again from nothing collapsed, which takes Search from
// open to inline and back: only a closed Search opening may select the field's
// text, or the next letter replaces what was typed.
test('keeps every letter typed into an open Search in a narrow pane', async () => {
  const pane = page.locator('[data-fixture-pane="header"]');
  const field = pane.getByRole('searchbox', { name: 'Search events' });
  for (const view of ['timeGridWeek', 'dayGridMonth'] as const) {
    const [shown] = await measure([
      { width: 436, view, sidebar: 'closed', search: true, month: '2026-09' },
    ]);
    expect(shown?.header.collapsed).toContain('search');
    await pane.getByRole('button', { name: 'Search events' }).click();
    await expect(field).toBeFocused();
    await expect(field).toHaveValue('');
    for (const letter of 'lunch') {
      await page.keyboard.type(letter);
      await page.evaluate(async () => {
        for (let frame = 0; frame < 4; frame++)
          await new Promise((resolve) => requestAnimationFrame(resolve));
      });
    }
    await expect(field, view).toHaveValue('lunch');
    await expect(field, view).toBeFocused();
    await field.fill('');
    await page.keyboard.press('Escape');
  }
});

// A row found through a guest or its organizer names them under its time,
// marking the typed word; a row found by its title names nobody.
test('names the person a result was found by', async () => {
  const pane = page.locator('[data-fixture-pane="header"]');
  const field = pane.getByRole('searchbox', { name: 'Search events' });
  await measure([
    {
      width: 1400,
      view: 'timeGridWeek',
      sidebar: 'closed',
      search: true,
      month: '2026-09',
    },
  ]);
  await page.evaluate(() =>
    window.calendarHeader.setSearchResults([
      {
        name: 'Design review',
        people: ['<macro_em>Wren</macro_em> Halloway'],
      },
      { name: 'Wren onboarding' },
    ])
  );
  await field.click();
  await field.fill('wren');

  const found = page.locator('[data-result-index="0"]');
  const people = found.locator('[data-calendar-search-people]');
  await expect(people).toHaveText('Wren Halloway');
  await expect(people.locator('.search-match')).toHaveText('Wren');
  const titleOnly = page.locator('[data-result-index="1"]');
  await expect(titleOnly).toContainText('Wren onboarding');
  await expect(titleOnly.locator('[data-calendar-search-people]')).toHaveCount(
    0
  );

  const everyone = Array.from(
    { length: 12 },
    (_, index) => `Wren Halloway ${index + 1}`
  );
  await page.evaluate(
    (names) =>
      window.calendarHeader.setSearchResults([
        {
          name: 'Design review',
          people: names.map((name) =>
            name.replace('Wren', '<macro_em>Wren</macro_em>')
          ),
        },
      ]),
    everyone
  );
  await found.hover();
  await expect(page.getByRole('tooltip')).toHaveText(everyone.join(', '));

  await page.mouse.move(0, 0);
  await page.evaluate(() => window.calendarHeader.setSearchResults([]));
  await field.fill('');
  await page.keyboard.press('Escape');
});
