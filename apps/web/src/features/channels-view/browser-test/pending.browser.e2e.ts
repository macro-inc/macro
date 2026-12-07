import { expect, test } from '@playwright/test';

// Sections hold rows f0-f5, t0-t13 and c0-c29 (as `channel:<id>`), each
// followed by an empty status row. Steps marked `transition` stay pending
// for 120ms, like a navigation waiting on its route; `suspend` shows the
// sidebar's fallback, with its rows detached, for 120ms.
type Step =
  | { op: 'top'; section: number; id: string; transition: boolean }
  | { op: 'remove'; section: number; id: string }
  | { op: 'status'; section: number; height: number }
  | { op: 'scroll'; top: number }
  | { op: 'suspend' }
  | { op: 'wait'; ms: number };

const cases: Record<string, Step[]> = {
  'a status row grows while a transition removes a row above it': [
    { op: 'remove', section: 0, id: 'channel:f2' },
    { op: 'wait', ms: 30 },
    { op: 'status', section: 0, height: 34 },
  ],
  'a pending row is scrolled away': [
    { op: 'top', section: 1, id: 'channel:t9', transition: true },
    { op: 'scroll', top: 1489 },
  ],
  'a pending row is scrolled into view': [
    { op: 'top', section: 2, id: 'channel:c20', transition: true },
    { op: 'scroll', top: 300 },
  ],
  'a new row arrives while the list scrolls': [
    { op: 'top', section: 1, id: 'channel:new', transition: true },
    { op: 'wait', ms: 30 },
    { op: 'scroll', top: 40 },
  ],
  'a new row arrives while a status row grows': [
    { op: 'top', section: 1, id: 'channel:new', transition: true },
    { op: 'wait', ms: 30 },
    { op: 'status', section: 1, height: 34 },
  ],
  'a row moves live while another move is pending': [
    { op: 'top', section: 1, id: 'channel:t9', transition: true },
    { op: 'wait', ms: 30 },
    { op: 'top', section: 1, id: 'channel:t5', transition: false },
    { op: 'scroll', top: 20 },
  ],
  'rows change while the sidebar is suspended': [
    { op: 'suspend' },
    { op: 'top', section: 0, id: 'channel:f4', transition: false },
    { op: 'status', section: 0, height: 34 },
  ],
  'two pending moves in one section': [
    { op: 'top', section: 1, id: 'channel:t9', transition: true },
    { op: 'wait', ms: 30 },
    { op: 'top', section: 1, id: 'channel:t3', transition: true },
  ],
};

for (const [name, steps] of Object.entries(cases)) {
  test(name, async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await page.goto('/');
    await page.waitForFunction(() => window.sidebar !== undefined);
    await page.evaluate(() => window.sidebar.settle());

    for (const step of steps) {
      if (step.op === 'wait') {
        await page.waitForTimeout(step.ms);
        continue;
      }
      await page.evaluate((step) => {
        const { sidebar } = window;
        if (step.op === 'suspend') {
          sidebar.suspend();
        } else if (step.op === 'scroll') {
          document.getElementById('scroller')?.scrollTo({ top: step.top });
        } else if (step.op === 'status') {
          sidebar.setStatusHeight(step.section, step.height);
        } else if (step.op === 'remove') {
          const ids = sidebar.ids(step.section).filter((id) => id !== step.id);
          sidebar.setRows(step.section, ids, true);
        } else {
          const ids = sidebar.ids(step.section).filter((id) => id !== step.id);
          sidebar.setRows(step.section, [step.id, ...ids], step.transition);
        }
      }, step);
    }
    await page.evaluate(() => window.sidebar.settle());

    const problems = await page.evaluate(() => window.sidebar.layoutProblems());
    expect({ problems, errors }).toEqual({ problems: [], errors: [] });
  });
}
