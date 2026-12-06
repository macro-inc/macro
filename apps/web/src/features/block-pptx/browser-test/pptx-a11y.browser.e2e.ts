/**
 * axe-core over the editor in the states a keyboard or screen-reader user
 * meets: the ribbon's tabs, a selected shape, the task panes, a menu, a
 * dialog and the slide show, in the light and dark themes. Any violation
 * fails the test unless `KNOWN` lists it (see the MACRO-8095 audit).
 */

import { expect, type Page, test } from '@playwright/test';
import axe, {
  type AxeResults,
  type ElementContext,
  type RunOptions,
} from 'axe-core';

declare global {
  interface Window {
    axe: typeof axe;
  }
}

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
const TAGS = [
  'wcag2a',
  'wcag2aa',
  'wcag21a',
  'wcag21aa',
  'wcag22aa',
  'best-practice',
];

/** Findings owned elsewhere: a rule and the elements it may flag. */
const KNOWN: {
  rule: string;
  selector: string;
  why: string;
  /** Only in this theme; else in both. */
  theme?: string;
}[] = [
  {
    rule: 'color-contrast',
    selector: '.text-accent, .bg-accent-bg',
    why: "Macro Light's accent is 2.6:1 as text: a design-token item.",
    theme: 'Macro Light',
  },
  {
    rule: 'label-content-name-mismatch',
    selector:
      'button[aria-label="Increase font size"], button[aria-label="Decrease font size"], [data-testid="pptx-text-direction"], [data-testid="pptx-theme-fonts"], [data-testid^="pptx-animation-gallery"]',
    why: 'axe counts the aria-hidden glyph (A+, Aa); the names are right.',
  },
];

type Found = { state: string; rule: string; target: string; html: string };

async function audit(page: Page, theme: string, state: string, found: Found[]) {
  // The editor, and the dialogs and menus it portals out of itself.
  const include: string[] = [];
  for (const scope of [
    '[data-testid="pptx-editor"]',
    '[role="dialog"]',
    '[role="menu"]',
  ])
    if ((await page.locator(scope).count()) > 0) include.push(scope);
  const options: RunOptions = {
    runOnly: { type: 'tag', values: TAGS },
    // The editor sits inside the app's landmarks and heading; the fixture
    // page has neither.
    rules: {
      region: { enabled: false },
      'page-has-heading-one': { enabled: false },
      'landmark-one-main': { enabled: false },
    },
  };
  if (!(await page.evaluate(() => 'axe' in window)))
    await page.addScriptTag({ content: axe.source });
  const results: AxeResults = await page.evaluate(
    ({ include, options }) => {
      const context: ElementContext = { include };
      return window.axe.run(context, options);
    },
    { include, options }
  );
  for (const v of results.violations) {
    const known = KNOWN.filter(
      (k) => k.rule === v.id && (k.theme === undefined || k.theme === theme)
    );
    for (const node of v.nodes) {
      const target = node.target.join(' ');
      const allowed =
        known.length > 0 &&
        (await page.evaluate(
          ({ target, selectors }) => {
            const el = document.querySelector(target);
            return !!el && selectors.some((s) => el.matches(s));
          },
          { target, selectors: known.map((k) => k.selector) }
        ));
      if (!allowed)
        found.push({
          state,
          rule: v.id,
          target,
          html: node.html.slice(0, 160),
        });
    }
  }
}

for (const theme of ['Macro Light', 'Macro Dark']) {
  test(`the editor passes axe in ${theme}`, async ({ page }) => {
    test.setTimeout(240_000);
    const found: Found[] = [];
    await page.goto(
      `/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0&theme=${encodeURIComponent(theme)}`
    );
    await expect(page.getByTestId('pptx-editor')).toBeVisible();
    await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
    await audit(page, theme, 'editor', found);

    const tabs = await page
      .locator('[data-testid="pptx-toolbar"] [role="tab"]')
      .evaluateAll((els) =>
        els.map((e) => (e as HTMLElement).dataset.testid ?? '')
      );
    for (const tab of tabs) {
      await page.getByTestId(tab).click();
      await audit(page, theme, tab, found);
    }

    // A selected shape brings its contextual tab.
    await page.getByTestId('pptx-tab-home').click();
    await page.getByTestId('pptx-stage').focus();
    await page.keyboard.press('Tab');
    await expect(page.getByTestId('pptx-selection')).toBeVisible();
    await audit(page, theme, 'shape selected', found);
    await page.keyboard.press('Escape');

    await page.getByTestId('pptx-tab-animations').click();
    await page.getByTestId('pptx-animation-pane-toggle').click();
    await audit(page, theme, 'animation pane', found);
    await page.getByTestId('pptx-animation-pane-toggle').click();

    await page.getByTestId('pptx-tab-home').click();
    await page.getByTestId('pptx-arrange').click();
    await page.getByTestId('pptx-selection-pane-toggle').click();
    await audit(page, theme, 'selection pane', found);
    await page.keyboard.press('Escape');

    await page.getByTestId('pptx-tab-design').click();
    await page.getByTestId('pptx-slide-size').click();
    await audit(page, theme, 'slide size menu', found);
    await page.keyboard.press('Escape');

    await page.getByTestId('pptx-tab-insert').click();
    await page.getByTestId('pptx-insert-smartart').click();
    await expect(page.getByTestId('pptx-smartart-dialog')).toBeVisible();
    await audit(page, theme, 'SmartArt dialog', found);
    await page.keyboard.press('Escape');

    await page.getByTestId('pptx-present').click();
    await expect(page.getByTestId('pptx-slideshow')).toBeVisible();
    await audit(page, theme, 'slide show', found);
    await page.keyboard.press('Escape');

    expect(found, JSON.stringify(found, null, 2)).toEqual([]);
  });
}
