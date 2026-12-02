import { mkdirSync } from 'node:fs';
import { expect, type Page, type TestInfo, test } from '@playwright/test';
import { answerServices, type ServiceLog } from './network';

const FIXTURE = '/src/features/routines/browser-test/usage/index.html';
/** Where the screenshots go, when set. */
const SCREENSHOT_DIR = process.env.ROUTINE_USAGE_SCREENSHOT_DIR;
const THEMES = ['light', 'dark'] as const;
type Theme = (typeof THEMES)[number];

/** A usage amount as the page writes it, e.g. 0.28%, <0.01% or ≥6.4%. */
const AMOUNT = /^[<≥]?[\d.,]+%$/;

async function open(
  page: Page,
  query: Record<string, string>,
  theme: Theme
): Promise<ServiceLog> {
  const log = await answerServices(page);
  const params = new URLSearchParams(query);
  if (theme === 'dark') params.set('dark', '');
  // The first load on a fresh checkout pre-bundles the app's dependencies.
  await page.goto(`${FIXTURE}?${params}`, { timeout: 200_000 });
  const width = await page.evaluate(() => window.innerWidth);
  expect(width).toBe(page.viewportSize()?.width);
  return log;
}

async function shoot(page: Page, info: TestInfo, name: string, theme: Theme) {
  if (!SCREENSHOT_DIR) return;
  mkdirSync(SCREENSHOT_DIR, { recursive: true });
  // Let charts and popovers settle.
  await page.waitForTimeout(300);
  await page.screenshot({
    path: `${SCREENSHOT_DIR}/${info.project.name}-${name}-${theme}.png`,
  });
}

const isPhone = (info: TestInfo) => info.project.name === 'phone';

function runs(page: Page) {
  return page.getByRole('list', { name: 'Routine runs' });
}

for (const theme of THEMES) {
  test.describe(theme, () => {
    test('the Overview says what 30 days spent and opens the summary', async ({
      page,
    }, info) => {
      await open(page, {}, theme);
      const chip = page.getByRole('button', {
        name: /AI usage in the last 30 days: 6\.4% of allowance/,
      });
      await expect(chip).toHaveText(/6\.4% of allowance · 30d/);
      await shoot(page, info, 'overview', theme);

      await chip.click();
      await expect(
        page.getByRole('heading', { name: 'Usage summary' })
      ).toBeVisible();
      await expect(page.getByText('Total usage')).toBeVisible();
      await expect(
        page.getByRole('heading', { name: 'Routines it created' })
      ).toBeVisible();
      await expect(page.getByText('Deleted routine')).toBeVisible();
      await shoot(page, info, 'summary', theme);

      await page.getByText('7d', { exact: true }).click();
      await expect(
        page.getByRole('radio', { name: '7d', checked: true })
      ).toBeVisible();
      if (!isPhone(info)) {
        // The pinned row beside the summary follows its window.
        const pinned = page.getByRole('button', { name: /Usage summary/ });
        await expect(pinned).toContainText('7 days');
        await expect(pinned).not.toContainText('6.4%');
      }
      await shoot(page, info, 'summary-7d', theme);

      // Half a year draws weeks, each bar with room inside the plot, even
      // on a phone.
      await page
        .getByRole('radiogroup', { name: 'Usage window' })
        .getByText('All', { exact: true })
        .click();
      const chart = page.getByRole('list', { name: 'Usage and runs by week' });
      await expect(chart).toBeVisible();
      await chart.scrollIntoViewIfNeeded();
      const plot = await chart.boundingBox();
      const bars = await chart.getByRole('listitem').all();
      expect(bars.length).toBeGreaterThan(20);
      expect(bars.length).toBeLessThanOrEqual(31);
      for (const bar of bars) {
        const box = await bar.boundingBox();
        expect(box?.width).toBeGreaterThan(2);
        expect((box?.x ?? 0) + (box?.width ?? 0)).toBeLessThanOrEqual(
          (plot?.x ?? 0) + (plot?.width ?? 0) + 0.5
        );
      }
      await shoot(page, info, 'summary-all', theme);
    });

    test('runs show their share, and a run’s chip opens its usage', async ({
      page,
    }, info) => {
      await open(page, { tab: 'history' }, theme);
      const invoice = runs(page).getByRole('listitem', {
        name: 'Invoice #4471 is overdue',
      });
      await expect(invoice).toContainText('0.28%');
      await expect(
        runs(page).getByRole('listitem', {
          name: 'Re: Contract renewal for 2027',
        })
      ).toContainText('<0.01%');
      // A skipped run shows its condition check, beside its "12% likely
      // yes", which is the condition's.
      const lunch = runs(page).getByRole('listitem', {
        name: 'Lunch on Friday?',
      });
      await expect(lunch).toContainText('Condition not met');
      await expect(lunch.getByText(AMOUNT)).toHaveText('<0.01%');
      const pinned = page.getByRole('button', { name: /Usage summary/ });
      await expect(pinned).toContainText('30 days');
      await expect(pinned).toContainText('6.4%');
      await shoot(page, info, 'runs', theme);

      // A phone opens the run in place of the list.
      if (isPhone(info)) await invoice.click();
      await page
        .getByRole('button', {
          name: 'AI usage of this run: 0.28% of allowance',
        })
        .click();
      const details = page.getByRole('dialog');
      await expect(
        details.getByText('of your monthly allowance')
      ).toBeVisible();
      await expect(
        details.getByText(/Code · \d+ macro\.ai calls?/)
      ).toBeVisible();
      await expect(details.getByText(/9 tool calls/)).toBeVisible();
      await expect(
        details.getByText('Follow-up chat after the run')
      ).toBeVisible();
      await expect(details.getByText('0.04%, not counted')).toBeVisible();
      await expect(
        details.getByText(
          'Routines this run created bill to Vendor inbox autopilot when they run, not to this run.'
        )
      ).toBeVisible();
      await shoot(page, info, 'run-usage', theme);
    });

    test('the phone and desktop summary open from the pinned row', async ({
      page,
    }, info) => {
      await open(page, { tab: 'history' }, theme);
      const pinned = page.getByRole('button', { name: /Usage summary/ });
      // From the keyboard: a phone's summary replaces the list and takes
      // focus, Back hands it to the row again; beside the list the row
      // keeps it.
      await pinned.focus();
      await page.keyboard.press('Enter');
      await expect(page.getByText('Total usage')).toBeVisible();
      if (isPhone(info)) {
        await expect(
          page.getByRole('heading', { name: 'Usage summary' })
        ).toBeFocused();
        await page
          .getByRole('button', { name: 'Runs & Usage', exact: true })
          .click();
        await expect(pinned).toBeFocused();
        await pinned.click();
      } else await expect(pinned).toBeFocused();
      await expect(page.getByText('Total usage')).toBeVisible();
      const heaviest = page
        .getByRole('heading', { name: 'Heaviest runs' })
        .locator('xpath=ancestor::section[1]');
      await heaviest.scrollIntoViewIfNeeded();
      await shoot(page, info, 'summary-heaviest', theme);
      // A heavy run opens in place of the summary.
      await heaviest
        .getByRole('button', { name: /Halden master services agreement/ })
        .click();
      await expect(page.getByText('Total usage')).toHaveCount(0);
      await expect(
        page.getByRole('heading', {
          name: 'Halden master services agreement, redlines',
        })
      ).toBeVisible();
    });

    test('the routines list shows each routine’s 30 days', async ({
      page,
    }, info) => {
      await open(page, { view: 'list' }, theme);
      const card = (name: string) =>
        // Cards on desktop, table rows on a phone.
        page
          .locator('li, [role=listitem], [role=row]')
          .filter({ hasText: name })
          .first();
      await expect(card('Vendor inbox autopilot')).toContainText('6.4% · 30d');
      await expect(card('Morning briefing')).toContainText('1.2% · 30d');
      await expect(card('Standup notes to the team channel')).toContainText(
        '<0.01% · 30d'
      );
      // A routine that spent nothing says nothing.
      await expect(card('Archive newsletters')).not.toContainText('30d');
      await shoot(page, info, 'list', theme);
    });

    test('with routine usage off, nothing changes and nothing is read', async ({
      page,
    }, info) => {
      const log = await open(page, { flag: 'off' }, theme);
      await expect(page.getByText('Owned by You')).toBeVisible();
      await expect(page.getByText(/of allowance/)).toHaveCount(0);
      await expect(page.getByText('Runs & Usage')).toHaveCount(0);
      await shoot(page, info, 'off-overview', theme);

      const dark = theme === 'dark' ? '&dark' : '';
      await page.goto(`${FIXTURE}?flag=off&tab=history${dark}`);
      await expect(
        runs(page).getByRole('listitem', { name: 'Invoice #4471 is overdue' })
      ).toBeVisible();
      await expect(
        page.getByRole('button', { name: /Usage summary/ })
      ).toHaveCount(0);
      await expect(runs(page).getByText(AMOUNT)).toHaveCount(0);
      await shoot(page, info, 'off-runs', theme);

      await page.goto(`${FIXTURE}?flag=off&view=list${dark}`);
      await expect(page.getByText(/Vendor inbox aut/).first()).toBeVisible();
      await expect(page.getByText(/· 30d/)).toHaveCount(0);
      await shoot(page, info, 'off-list', theme);

      expect(log.filter((call) => /usage/.test(call.path))).toEqual([]);
    });
  });
}
