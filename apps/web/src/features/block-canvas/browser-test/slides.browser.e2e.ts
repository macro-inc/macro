import { expect, type Locator, type Page, test } from '@playwright/test';
import {
  type ProjectFiles,
  syntheticDeck,
  syntheticDesign,
  zipProject,
} from './claude-projects';

// The Slides view is desktop only: touch devices keep the canvas.
test.skip(({ isMobile }) => isMobile, 'The Slides view is desktop only.');
// A fresh page loads the editor unbundled from the dev server.
test.setTimeout(180_000);

const SLIDE_COUNT = 24;
const BOARD_COUNT = 120;

async function open(page: Page, query = '') {
  await page.goto(`/slides.html${query}`);
  await page.waitForFunction(() => !!window.slidesFixture?.editor, null, {
    timeout: 150_000,
  });
}

async function importProject(page: Page, name: string, files: ProjectFiles) {
  await page
    .getByTestId('claude-import-files')
    .first()
    .setInputFiles({
      name: `${name}.zip`,
      mimeType: 'application/zip',
      buffer: zipProject(files),
    });
}

/** Every artifact's html, in presentation order, from the fixture's editor. */
const artifactHtml = (page: Page) =>
  page.evaluate(() =>
    Object.values(window.slidesFixture.editor!.document.items).flatMap(
      (item) => (item.type === 'artifact' ? [item.geometry.html] : [])
    )
  );

const stage = (page: Page) =>
  page.locator('[data-slides-stage] iframe').contentFrame();

/**
 * Click the middle of an element on the stage's slide. The frame is laid out
 * at the slide's size and scaled down, which Playwright's own click inside a
 * frame does not account for, so the point is mapped by hand.
 */
async function clickOnSlide(page: Page, target: Locator) {
  const frameBox = await page
    .locator('[data-slides-stage] iframe')
    .boundingBox();
  if (!frameBox) throw new Error('The stage has no frame.');
  const { box, width } = await target.evaluate((element) => {
    const rect = element.getBoundingClientRect();
    return {
      box: { x: rect.x, y: rect.y, width: rect.width, height: rect.height },
      width: document.documentElement.clientWidth,
    };
  });
  const scale = frameBox.width / width;
  await page.mouse.click(
    frameBox.x + (box.x + box.width / 2) * scale,
    frameBox.y + (box.y + box.height / 2) * scale
  );
}

test.describe('Slides', () => {
  test.beforeEach(async ({ page }) => {
    await open(page);
    await importProject(page, 'deck', syntheticDeck(SLIDE_COUNT).files);
    await expect(page.getByTestId('slides-pager')).toHaveText(
      `1 / ${SLIDE_COUNT}`
    );
  });

  test('imports a deck and renders its slides with the shared style', async ({
    page,
  }) => {
    await expect(page.locator('[data-slide-thumbnail]')).toHaveCount(
      SLIDE_COUNT
    );
    const heading = stage(page).getByRole('heading', {
      name: 'Planning together',
    });
    await expect(heading).toBeVisible();
    // deck.css reached the slide: its headings are white Roboto Slab.
    await expect(heading).toHaveCSS('color', 'rgb(255, 255, 255)');
    await expect(heading).toHaveCSS('font-family', /Roboto Slab/);
  });

  test('moves through the deck from the keyboard, the pager and the strip', async ({
    page,
  }) => {
    await page.keyboard.press('ArrowRight');
    await expect(page.getByTestId('slides-pager')).toHaveText(
      `2 / ${SLIDE_COUNT}`
    );
    await expect(
      stage(page).getByRole('heading', { name: 'Research: three things' })
    ).toBeVisible();

    await page.getByRole('button', { name: 'Next slide' }).click();
    await expect(page.getByTestId('slides-pager')).toHaveText(
      `3 / ${SLIDE_COUNT}`
    );

    await page.getByRole('option', { name: /^Slide 8\b/ }).click();
    await expect(page.getByTestId('slides-pager')).toHaveText(
      `8 / ${SLIDE_COUNT}`
    );
  });

  test('restyles a picked element and undoes it', async ({ page }) => {
    const size = page.getByRole('textbox', { name: 'Font size', exact: true });
    // The slide's editing script may still be starting: pick until it answers.
    await expect(async () => {
      await clickOnSlide(
        page,
        stage(page).getByRole('heading', { name: 'Planning together' })
      );
      await expect(size).toHaveValue('112', { timeout: 2_000 });
    }).toPass({ timeout: 30_000 });

    await size.fill('80');
    await size.press('Enter');
    await expect
      .poll(async () => (await artifactHtml(page))[0])
      .toContain('font-size: 80px');
    await expect(
      stage(page).getByRole('heading', { name: 'Planning together' })
    ).toHaveCSS('font-size', '80px');

    await page.getByRole('button', { name: 'Undo' }).click();
    await expect
      .poll(async () => (await artifactHtml(page))[0])
      .not.toContain('font-size: 80px');
    // The frame showed the change itself, so the undo has to load it again.
    await expect(
      stage(page).getByRole('heading', { name: 'Planning together' })
    ).toHaveCSS('font-size', '112px');
  });

  test("keeps the editing script's token from the slide's own scripts", async ({
    page,
  }) => {
    const heading = stage(page).getByRole('heading', {
      name: 'Planning together',
    });
    await expect(heading).toBeVisible();
    // Gone from the page before the slide's scripts run.
    expect(
      await heading.evaluate(() =>
        Array.from(document.scripts).some((script) =>
          script.text.includes('macroEdit')
        )
      )
    ).toBe(false);
  });

  test('keeps each deck in its own style, and undoes an import in one step', async ({
    page,
  }) => {
    await importProject(
      page,
      'second',
      syntheticDeck(
        2,
        'Second deck',
        'h1 { color: rgb(200, 0, 0); font-size: 112px; }'
      ).files
    );
    await expect(page.locator('[data-slide-thumbnail]')).toHaveCount(
      SLIDE_COUNT + 2
    );
    expect(
      Object.keys(
        await page.evaluate(() => window.slidesFixture.styles())
      ).sort()
    ).toEqual(['deck', 'deck-2']);

    await page.getByRole('option', { name: /^Slide 1\b/ }).click();
    const heading = stage(page).getByRole('heading', {
      name: 'Planning together',
    });
    await expect(heading).toHaveCSS('color', 'rgb(255, 255, 255)');
    await page
      .getByRole('option', { name: new RegExp(`^Slide ${SLIDE_COUNT + 1}\\b`) })
      .click();
    await expect(heading).toHaveCSS('color', 'rgb(200, 0, 0)');

    await page.getByRole('button', { name: 'Undo' }).click();
    await expect(page.locator('[data-slide-thumbnail]')).toHaveCount(
      SLIDE_COUNT
    );
    expect(
      Object.keys(await page.evaluate(() => window.slidesFixture.styles()))
    ).toEqual(['deck']);
  });

  test('keeps speaker notes with their slide', async ({ page }) => {
    await page.getByRole('button', { name: 'Speaker notes' }).click();
    const notes = page.getByRole('textbox', { name: 'Speaker notes' });
    await expect(notes).toHaveValue('Notes for slide 1.');

    await notes.fill('Open with the question.');
    await notes.blur();
    await expect
      .poll(async () => (await artifactHtml(page))[0])
      .toContain('<aside>Open with the question.</aside>');
  });

  test('adds, copies and removes slides', async ({ page }) => {
    await page.getByRole('button', { name: 'Add slide' }).first().click();
    await expect(page.getByTestId('slides-pager')).toHaveText(
      `2 / ${SLIDE_COUNT + 1}`
    );

    await page.getByRole('button', { name: 'Duplicate slide' }).click();
    await expect(page.locator('[data-slide-thumbnail]')).toHaveCount(
      SLIDE_COUNT + 2
    );

    await page.getByRole('button', { name: 'Delete slide' }).click();
    await page.getByRole('button', { name: 'Delete slide' }).click();
    await expect(page.locator('[data-slide-thumbnail]')).toHaveCount(
      SLIDE_COUNT
    );
  });

  test('presents from the current slide and steps through fragments', async ({
    page,
  }) => {
    await page.getByRole('option', { name: /^Slide 3\b/ }).click();
    await page.getByRole('button', { name: 'Present' }).click();
    const show = page.locator('[data-canvas-artifact-presentation]');
    await expect(show).toBeVisible();

    const fragments = show
      .locator('iframe')
      .contentFrame()
      .locator('.fragment');
    await expect(fragments).toHaveCount(3);
    await expect(fragments.first()).toHaveCSS('opacity', '0');
    await page.keyboard.press('ArrowRight');
    await expect(fragments.first()).toHaveCSS('opacity', '1');

    await page.getByRole('button', { name: 'Exit presentation' }).click();
    await expect(show).toBeHidden();
  });
});

test.describe('Design canvases', () => {
  test('imports artboards that run their component logic and imports', async ({
    page,
  }) => {
    await open(page);
    // An empty canvas opens on the canvas.
    await expect(page.getByRole('radio', { name: 'Canvas' })).toBeChecked();
    await importProject(page, 'design', syntheticDesign(BOARD_COUNT).files);

    await expect
      .poll(async () => (await artifactHtml(page)).length, { timeout: 60_000 })
      .toBe(BOARD_COUNT + 1);

    // Zoomed out over a hundred boards, they show as tiles, not frames.
    await expect(
      page.locator('[data-canvas-artifact-tile]').first()
    ).toBeVisible();

    const first = await page.evaluate(() => {
      const editor = window.slidesFixture.editor!;
      const board = Object.values(editor.document.items).find(
        (item) =>
          item.type === 'artifact' &&
          item.geometry.title === 'Board 1 · Planning'
      );
      if (!board) return undefined;
      editor.selectMany([board.id]);
      editor.fitSelection({ width: 1440, height: 900, padding: 80 });
      // Unselected, so the pointer reaches the board under the selection outline.
      editor.selectMany([]);
      return board.id;
    });
    expect(first).toBeDefined();

    const board = page.locator(`[data-canvas-artifact="${first}"]`);
    const frame = board.locator('iframe').contentFrame();
    // The board imports the card, whose logic writes these from its props.
    await expect(frame.getByRole('heading', { name: 'Board 1' })).toBeVisible();
    await expect(frame.getByText('PLANNING')).toBeVisible();

    await board.hover();
    await board.getByRole('button', { name: 'Edit' }).click();
    const editorDialog = page.getByRole('dialog', { name: /^Edit Board 1/ });
    await expect(editorDialog).toBeVisible();

    // Delete in the dialog belongs to it, not to the canvas behind it.
    await page.evaluate((id) => {
      window.slidesFixture.editor!.selectMany([id!]);
    }, first);
    await editorDialog.focus();
    await page.keyboard.press('Delete');
    expect(await artifactHtml(page)).toHaveLength(BOARD_COUNT + 1);
    await expect(
      editorDialog
        .locator('iframe')
        .contentFrame()
        .getByRole('heading', { name: 'Board 1' })
    ).toBeVisible();
    await editorDialog.getByRole('button', { name: 'Done' }).click();
    await expect(editorDialog).toBeHidden();
  });
});

/** Switch between the deck and the board. */
const chooseMode = (page: Page, mode: 'Slides' | 'Canvas') =>
  page.getByRole('radiogroup', { name: 'View' }).getByText(mode).click();

test.describe('Decks', () => {
  test('a new deck opens on its first slide, and only one', async ({
    page,
  }) => {
    await open(page, '?deck');
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 1');
    await expect(
      stage(page).getByRole('heading', { name: 'Title' })
    ).toBeVisible();

    // Coming back to the slides finds the deck as it was.
    await chooseMode(page, 'Canvas');
    await chooseMode(page, 'Slides');
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 1');
    expect(await artifactHtml(page)).toHaveLength(1);
  });

  test('adds slides in the layout chosen, and in the deck style', async ({
    page,
  }) => {
    await open(page, '?deck');
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 1');

    await page.getByRole('button', { name: 'Slide layouts' }).click();
    await page.getByRole('menuitem', { name: 'Two columns' }).click();
    await expect(page.getByTestId('slides-pager')).toHaveText('2 / 2');
    await expect(
      stage(page).getByRole('heading', { name: 'First' })
    ).toBeVisible();

    // The button itself goes on with a heading and points.
    await page
      .getByRole('banner')
      .getByRole('button', { name: 'Add slide', exact: true })
      .click();
    await expect(page.getByTestId('slides-pager')).toHaveText('3 / 3');
    await expect(stage(page).getByText('First point')).toBeVisible();
  });

  test('a viewer looks through and presents the deck, without editing it', async ({
    page,
  }) => {
    await open(page, '?view&slides=3');
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 3');
    await expect(
      stage(page).getByRole('heading', { name: 'Slide 1' })
    ).toBeVisible();
    await expect(page.getByRole('button', { name: 'Add slide' })).toHaveCount(
      0
    );

    await page.getByRole('button', { name: 'Next slide' }).click();
    await expect(page.getByTestId('slides-pager')).toHaveText('2 / 3');

    await page.getByRole('button', { name: 'Present' }).click();
    const show = page.locator('[data-canvas-artifact-presentation]');
    await expect(show).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(show).toBeHidden();

    // The board is a tab away, and the slides a tab back.
    await chooseMode(page, 'Canvas');
    await expect(page.locator('[data-canvas-slides-view]')).toHaveCount(0);
    await chooseMode(page, 'Slides');
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 3');
  });

  test('an empty deck a viewer opens stays empty', async ({ page }) => {
    await open(page, '?view&deck');
    await expect(
      page.getByText('This canvas has no slides to show.')
    ).toBeVisible();
    expect(await artifactHtml(page)).toHaveLength(0);
  });
});

test.describe('Canvas text', () => {
  test('aligns text from the panel, as one step', async ({ page }) => {
    await open(page);
    // A design's title comes in as text on the board.
    await importProject(page, 'design', syntheticDesign(1).files);
    await expect
      .poll(async () => (await artifactHtml(page)).length, { timeout: 60_000 })
      .toBe(2);

    const id = await page.evaluate(
      () =>
        Object.values(window.slidesFixture.editor!.document.items).find(
          (item) => item.type === 'text'
        )?.id
    );
    expect(id).toBeDefined();
    await page.evaluate((id) => window.slidesFixture.editor!.select(id!), id);

    const panel = page.getByRole('complementary', { name: 'Canvas inspector' });
    await expect(
      panel.getByRole('button', { name: 'Align text left' })
    ).toHaveAttribute('aria-pressed', 'true');
    await panel.getByRole('button', { name: 'Align text center' }).click();
    await expect(
      panel.getByRole('button', { name: 'Align text center' })
    ).toHaveAttribute('aria-pressed', 'true');
    // The text on the board lays out centered.
    const paragraph = page
      .locator(`[data-graphics-item="${id}"]`)
      .getByText('Row 1');
    await expect(paragraph).toHaveCSS('text-align', 'center');

    await page.evaluate(() => window.slidesFixture.editor!.undo());
    await expect(paragraph).not.toHaveCSS('text-align', 'center');
  });
});
