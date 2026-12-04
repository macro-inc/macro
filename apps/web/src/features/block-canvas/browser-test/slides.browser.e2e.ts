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
async function clickOnSlide(page: Page, target: Locator, clickCount = 1) {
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
    frameBox.y + (box.y + box.height / 2) * scale,
    { clickCount }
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

  test('copies a slide of another size with the rules that name its id', async ({
    page,
  }) => {
    const { files } = syntheticDeck(1, 'Square deck');
    files['project/deck.json'] = JSON.stringify({
      ...JSON.parse(files['project/deck.json']!),
      size: '4:3',
    });
    files['project/slides/slide-1.html'] = `<section id="cover">
<style>#cover h1 { color: rgb(0, 160, 0); }</style>
<h1>Cover</h1>
</section>`;
    await importProject(page, 'square', files);
    await expect(page.locator('[data-slide-thumbnail]')).toHaveCount(
      SLIDE_COUNT + 1
    );
    await page
      .getByRole('option', { name: new RegExp(`^Slide ${SLIDE_COUNT + 1}\\b`) })
      .click();

    await page.getByRole('button', { name: 'Duplicate slide' }).click();
    await expect(page.getByTestId('slides-pager')).toHaveText(
      `${SLIDE_COUNT + 2} / ${SLIDE_COUNT + 2}`
    );
    const heading = stage(page).getByRole('heading', { name: 'Cover' });
    await expect(heading).toHaveCSS('color', 'rgb(0, 160, 0)');
    expect(
      await heading.evaluate(() => document.documentElement.clientWidth)
    ).toBe(1440);
    // Both the slide and its copy keep the 4:3 size, among 16:9 slides.
    expect(
      await page.evaluate(() =>
        Object.values(window.slidesFixture.editor!.document.items).flatMap(
          (item) =>
            item.type === 'artifact' && item.geometry.html.includes('Cover')
              ? [[item.geometry.designWidth, item.geometry.designHeight]]
              : []
        )
      )
    ).toEqual([
      [1440, 1080],
      [1440, 1080],
    ]);
  });

  test("resets opacity, radius and border that the deck's stylesheet sets", async ({
    page,
  }) => {
    const errors: string[] = [];
    page.on('pageerror', (error) => errors.push(error.message));
    await importProject(
      page,
      'framed',
      syntheticDeck(
        1,
        'Framed deck',
        'h1 { font-size: 112px; opacity: 0.5; border-radius: 12px; border: 4px solid rgb(255, 0, 0); }'
      ).files
    );
    await expect(page.locator('[data-slide-thumbnail]')).toHaveCount(
      SLIDE_COUNT + 1
    );
    const last = page.getByRole('option', {
      name: new RegExp(`^Slide ${SLIDE_COUNT + 1}\\b`),
    });
    await last.click();
    const heading = stage(page).getByRole('heading', {
      name: 'Planning together',
    });
    await expect(heading).toHaveCSS('opacity', '0.5');

    const field = (name: string) =>
      page.getByRole('textbox', { name, exact: true });
    await expect(async () => {
      await clickOnSlide(page, heading);
      await expect(field('Opacity')).toHaveValue('50', { timeout: 2_000 });
    }).toPass({ timeout: 30_000 });
    await expect(field('Corner radius')).toHaveValue('12');
    await expect(field('Border width')).toHaveValue('4');

    for (const [name, value] of [
      ['Opacity', '100'],
      ['Corner radius', '0'],
      ['Border width', '0'],
    ] as const) {
      await field(name).fill(value);
      await field(name).press('Enter');
      await expect(field(name)).toHaveValue(value);
    }
    await expect
      .poll(async () => (await artifactHtml(page)).join('\n'))
      .toContain('border-radius: 0px');

    // Turned away from with the heading still picked, then loaded again from
    // its source, the slide keeps them.
    await page.getByRole('button', { name: 'Previous slide' }).click();
    await expect(page.getByTestId('slides-pager')).toHaveText(
      `${SLIDE_COUNT} / ${SLIDE_COUNT + 1}`
    );
    await last.click();
    await expect(heading).toHaveCSS('opacity', '1');
    await expect(heading).toHaveCSS('border-top-left-radius', '0px');
    await expect(heading).toHaveCSS('border-top-style', 'none');
    // The panel of a picked element goes with its slide without an error.
    expect(errors).toEqual([]);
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

/** A picture of one colour, as a data URL an artifact's sandbox may load. */
const swatch = (fill: string) =>
  `data:image/svg+xml,${encodeURIComponent(
    `<svg xmlns="http://www.w3.org/2000/svg" width="4" height="3"><rect width="4" height="3" fill="${fill}"/></svg>`
  )}`;
const FIRST = swatch('#c03030');
const SECOND = swatch('#3050c0');
const DRAWN = swatch('#30a050');
const place = (left: number) =>
  `position: absolute; left: ${left}px; top: 240px; width: 480px; height: 360px`;

const line = (top: number, size: number) =>
  `position: absolute; left: 160px; top: ${top}px; margin: 0; font-size: ${size}px`;

/**
 * A slide with two pictures of its own, and a third its script draws in
 * front of them, so every picture in the frame sits one place later than in
 * the source. The script also adds to the caption's text, copies a note,
 * rewrites another's words, adds to a note once it takes the keyboard, and
 * puts a copy of the last note in its place.
 */
const PICTURE_SLIDE = `<section>
<img src="${FIRST}" alt="First picture" style="${place(160)}">
<img src="${SECOND}" alt="Second picture" style="${place(760)}">
<h2 style="${line(680, 72)}">Caption</h2>
<p style="${line(820, 64)}">Plain note</p>
<p style="${line(940, 40)}">Copied note</p>
<p style="${line(1000, 40)}">Counted note</p>
<p style="position: absolute; left: 1000px; top: 1000px; margin: 0; font-size: 40px">Watched note</p>
<p style="position: absolute; left: 1000px; top: 680px; margin: 0; font-size: 40px">Replaced note</p>
<script>
const slide = document.currentScript.parentElement;
const drawn = document.createElement('img');
drawn.src = ${JSON.stringify(DRAWN)};
drawn.alt = 'Drawn picture';
drawn.style.cssText = ${JSON.stringify(place(1360))};
slide.prepend(drawn);
const added = document.createElement('span');
added.textContent = ' (drawn)';
slide.querySelector('h2').append(added);
slide.querySelectorAll('p')[2].textContent = 'Counted 3';
const watched = slide.querySelectorAll('p')[3];
let seen = false;
watched.addEventListener('focusin', () => {
  if (seen) return;
  seen = true;
  setTimeout(() => watched.append(' (watched)'), 0);
});
const replaced = slide.querySelectorAll('p')[4];
replaced.replaceWith(replaced.cloneNode(true));
const copy = slide.querySelectorAll('p')[1].cloneNode(true);
copy.style.left = '1000px';
slide.append(copy);
</script>
</section>`;

const PICTURE_FILE = Buffer.from(
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=',
  'base64'
);

/**
 * Send the frame what the host sends once the frame has loaded, picking again
 * what it holds picked, and wait until the frame has heard it.
 */
async function pickAgain(page: Page, element: Locator) {
  const at = await element.getAttribute('data-macro-at');
  await element.evaluate(() => {
    const heard = new Promise<void>((resolve) =>
      addEventListener('message', () => resolve(), { once: true })
    );
    Object.assign(window, { heard });
  });
  await page
    .locator('[data-slides-stage] iframe')
    .evaluate((frame: HTMLIFrameElement, path) => {
      frame.contentWindow?.postMessage(
        { macroEditCommand: { select: { path, imported: false } } },
        '*'
      );
    }, at!.split('.').map(Number));
  await element.evaluate(
    () => (window as unknown as { heard: Promise<void> }).heard
  );
}

/** The slide's source, read from the fixture's editor. */
const pictureSlide = async (page: Page) =>
  (await artifactHtml(page)).find((html) => html.includes('Second picture'));

/** The held uploads, by name, in the order they were asked for. */
const heldUploads = (page: Page) =>
  page.evaluate(() => window.slidesFixture.held());

/** Release a held upload and wait for it to be stored, returning its id. */
async function finishUpload(page: Page, name: string) {
  await page.evaluate((file) => window.slidesFixture.release(file), name);
  await expect
    .poll(() => page.evaluate((file) => window.slidesFixture.ids[file], name))
    .toBeTruthy();
  return page.evaluate((file) => window.slidesFixture.ids[file]!, name);
}

/** Ask to replace the picked image with a picture that stays uploading. */
async function replaceWith(page: Page, name: string) {
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Replace image' }).click();
  await (await chooser).setFiles({
    name,
    mimeType: 'image/png',
    buffer: PICTURE_FILE,
  });
  await expect.poll(() => heldUploads(page)).toContain(name);
}

test.describe('Slide pictures', () => {
  test.beforeEach(async ({ page }) => {
    // Uploads wait until a test releases them, so it can act meanwhile.
    await open(page, '?hold');
    const { files } = syntheticDeck(1, 'Picture deck');
    files['project/slides/slide-1.html'] = PICTURE_SLIDE;
    await importProject(page, 'pictures', files);
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 1');
    await expect(
      stage(page).getByRole('img', { name: 'Drawn picture' })
    ).toBeVisible();
    // The slide's editing script may still be starting: pick until it answers.
    await expect(async () => {
      await clickOnSlide(
        page,
        stage(page).getByRole('img', { name: 'First picture' })
      );
      await expect(
        page.getByRole('textbox', { name: 'Image description' })
      ).toHaveValue('First picture', { timeout: 2_000 });
    }).toPass({ timeout: 30_000 });
  });

  test('picks the slide for a picture its script drew', async ({ page }) => {
    await clickOnSlide(
      page,
      stage(page).getByRole('img', { name: 'Drawn picture' })
    );
    await expect(page.getByTestId('element-properties-title')).toHaveText(
      'Slide'
    );
    await expect(
      page.getByRole('button', { name: 'Replace image' })
    ).toHaveCount(0);

    // The picture beside it is still the one picked, not the one before it.
    await clickOnSlide(
      page,
      stage(page).getByRole('img', { name: 'Second picture' })
    );
    await expect(
      page.getByRole('textbox', { name: 'Image description' })
    ).toHaveValue('Second picture');
  });

  test('retypes no text that holds what a script added', async ({ page }) => {
    const note = stage(page).getByText('Plain note');
    // A frame that loads again meanwhile forgets the text being typed.
    await expect(async () => {
      await clickOnSlide(page, note, 2);
      await expect(note).toHaveAttribute('contenteditable', 'true', {
        timeout: 2_000,
      });
    }).toPass({ timeout: 30_000 });
    await page.keyboard.press('Escape');
    await expect(note).not.toHaveAttribute('contenteditable');

    const caption = stage(page).getByRole('heading', {
      name: 'Caption (drawn)',
    });
    await clickOnSlide(page, caption, 2);
    // Picked, as its size in the panel shows, but its text stays as it is.
    await expect(
      page.getByRole('textbox', { name: 'Font size', exact: true })
    ).toHaveValue('72');
    await expect(caption).not.toHaveAttribute('contenteditable');
  });

  test('edits the note the source has, never a copy a script made of it', async ({
    page,
  }) => {
    const notes = stage(page).getByText('Copied note');
    await expect(notes).toHaveCount(2);
    // The copy stands for the slide around it.
    await expect(async () => {
      await clickOnSlide(page, notes.last(), 2);
      await expect(page.getByTestId('element-properties-title')).toHaveText(
        'Slide',
        { timeout: 2_000 }
      );
    }).toPass({ timeout: 30_000 });
    await expect(notes.last()).not.toHaveAttribute('contenteditable');

    await expect(async () => {
      await clickOnSlide(page, notes.first(), 2);
      await expect(notes.first()).toHaveAttribute('contenteditable', 'true', {
        timeout: 2_000,
      });
    }).toPass({ timeout: 30_000 });
    await expect(page.getByTestId('element-properties-title')).toHaveText(
      'Body'
    );
    // The page can finish loading after typing starts: the typing goes on.
    await pickAgain(page, notes.first());
    await expect(notes.first()).toHaveAttribute('contenteditable', 'true');
    await page.keyboard.press('End');
    await page.keyboard.type(' typed');
    await page.keyboard.press('Escape');
    await expect
      .poll(() => pictureSlide(page))
      .toContain('>Copied note typed</p>');
  });

  test('deletes nothing for a copy a script put in place of a note', async ({
    page,
  }) => {
    const copy = stage(page).getByText('Replaced note');
    // The copy alone shows the note's mark, yet stands for the slide.
    await clickOnSlide(page, copy, 2);
    await expect(page.getByTestId('element-properties-title')).toHaveText(
      'Slide'
    );
    await expect(copy).not.toHaveAttribute('contenteditable');
    // Nothing to delete or duplicate: the slide is not an element of itself.
    await expect(
      page.getByRole('button', { name: 'Delete element' })
    ).toHaveCount(0);
    await expect(
      page.getByRole('button', { name: 'Duplicate element' })
    ).toHaveCount(0);
    await page.keyboard.press('Delete');
    // Picking again goes after the key, so the key has had its effect.
    await clickOnSlide(
      page,
      stage(page).getByRole('img', { name: 'First picture' })
    );
    await expect(page.getByTestId('element-properties-title')).toHaveText(
      'Image'
    );
    await expect(copy).toBeVisible();
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 1');
    expect(await pictureSlide(page)).toContain('>Replaced note</p>');
  });

  test('writes none of the words a script put in a note', async ({ page }) => {
    const counter = stage(page).getByText('Counted 3', { exact: true });
    // The note is the source's, so its words can be typed into.
    await expect(async () => {
      await clickOnSlide(page, counter, 2);
      await expect(counter).toHaveAttribute('contenteditable', 'true', {
        timeout: 2_000,
      });
    }).toPass({ timeout: 30_000 });
    await page.keyboard.press('End');
    await page.keyboard.type(' more');
    await page.keyboard.press('Escape');

    // Refused: the frame loads again and shows what its script writes.
    await expect(stage(page).getByText('Counted 3 more')).toHaveCount(0);
    await expect(counter).toBeVisible();
    const html = await pictureSlide(page);
    expect(html).toContain('>Counted note</p>');
    expect(html).not.toContain('>Counted 3');
  });

  test('writes nothing typed into a note a script changed meanwhile', async ({
    page,
  }) => {
    const note = stage(page).getByText('Watched note');
    await expect(async () => {
      await clickOnSlide(page, note, 2);
      await expect(note).toHaveAttribute('contenteditable', 'true', {
        timeout: 2_000,
      });
    }).toPass({ timeout: 30_000 });
    // Its words are still the source's when typing starts; then they aren't.
    await expect(note).toHaveText('Watched note (watched)');
    await page.keyboard.press('End');
    await page.keyboard.type(' typed');
    await page.keyboard.press('Escape');

    await expect(stage(page).getByText('(watched) typed')).toHaveCount(0);
    const html = await pictureSlide(page);
    expect(html).toContain('>Watched note</p>');
    expect(html).not.toContain(' typed');
  });

  test('keeps the later of two replacements, whichever finishes first', async ({
    page,
  }) => {
    await replaceWith(page, 'early.png');
    await replaceWith(page, 'late.png');
    expect(await heldUploads(page)).toEqual(['early.png', 'late.png']);

    const late = await finishUpload(page, 'late.png');
    await expect
      .poll(() => pictureSlide(page))
      .toContain(`<img src="macro-static:${late}" alt="First picture"`);
    const early = await finishUpload(page, 'early.png');

    const html = await pictureSlide(page);
    expect(html).toContain(
      `<img src="macro-static:${late}" alt="First picture"`
    );
    expect(html).not.toContain(early);
    expect(html).toContain(`<img src="${SECOND}" alt="Second picture"`);
  });

  test('puts no replacement in the picture beside one deleted while it uploads', async ({
    page,
  }) => {
    await replaceWith(page, 'gone.png');
    await page.getByRole('button', { name: 'Delete element' }).click();
    await expect
      .poll(() => pictureSlide(page))
      .not.toContain('alt="First picture"');

    // The source now holds the second picture where the first was.
    await finishUpload(page, 'gone.png');
    await expect.poll(() => heldUploads(page)).toEqual([]);
    const html = await pictureSlide(page);
    expect(html).toContain(`<img src="${SECOND}" alt="Second picture"`);
    expect(html).not.toContain('macro-static:');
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

  test('brings titles and sticky notes as a design draws them, and runs every board of a few', async ({
    page,
  }) => {
    await open(page);
    const { files } = syntheticDesign(2);
    const index = JSON.parse(files['project/canvas.json']!);
    // A strip as narrow as a part drawn to be imported by the other boards.
    index.boards['Card.dc.html'] = {
      ...index.boards['Card.dc.html'],
      w: 377,
      h: 40,
    };
    index.notes.sticky = {
      text: 'A blue note\nOn two lines',
      x: 2600,
      y: 0,
      w: 400,
      fill: 'blue',
    };
    index.notes.colored = {
      kind: 'title1',
      text: 'A red title',
      x: 0,
      y: -700,
      color: 'red',
    };
    files['project/canvas.json'] = JSON.stringify(index);
    await importProject(page, 'design', files);
    await expect
      .poll(async () => (await artifactHtml(page)).length, { timeout: 60_000 })
      .toBe(3);

    const notes = await page.evaluate(() =>
      Object.values(window.slidesFixture.editor!.document.items).flatMap(
        (item) =>
          item.type === 'rectangle' || item.type === 'text'
            ? [{ type: item.type, appearance: item.appearance }]
            : []
      )
    );
    // The sticky note is its paper with the text inside; titles are text.
    expect(notes.filter((note) => note.type === 'rectangle')).toEqual([
      {
        type: 'rectangle',
        appearance: expect.objectContaining({
          fill: '#C8DAF4',
          stroke: '#4A4220',
          strokeWidth: 0,
        }),
      },
    ]);
    expect(notes.filter((note) => note.type === 'text')).toHaveLength(2);

    const canvas = page.getByLabel('Graphics canvas');
    const title = canvas.getByText('A red title', { exact: true });
    await expect(title).toHaveCSS('font-weight', '700');
    await expect(title).toHaveCSS('color', 'rgb(198, 40, 40)');
    await expect(canvas.getByText('On two lines', { exact: true })).toHaveCSS(
      'color',
      'rgb(74, 66, 32)'
    );

    // Zoomed out until the strip is narrower than a board runs at on a full
    // canvas, it still runs: the canvas holds few.
    await page.evaluate(() =>
      window.slidesFixture.editor!.zoomAt({ x: 720, y: 450 }, 0.1)
    );
    await expect(page.locator('[data-canvas-artifact] iframe')).toHaveCount(3);
    await expect(page.locator('[data-canvas-artifact-tile]')).toHaveCount(0);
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

// Decks are behind the `enable-slides` flag; off, a canvas is the board it
// was before them.
test.describe('Decks not offered', () => {
  test('a canvas of slides stays on its board, with no Slides tab', async ({
    page,
  }) => {
    await open(page, '?decks=off&deck&slides=3');
    await expect(page.getByLabel('Graphics canvas')).toBeVisible();
    await expect(page.locator('[data-canvas-slides-view]')).toHaveCount(0);
    await expect(page.getByRole('radiogroup', { name: 'View' })).toHaveCount(0);
    // A new deck gets no first slide: only the Slides view adds it.
    expect(await artifactHtml(page)).toHaveLength(3);
  });

  test('a viewer sees a canvas of slides as its board', async ({ page }) => {
    await open(page, '?decks=off&view&slides=3');
    await expect(page.getByLabel('Graphics canvas')).toBeVisible();
    await expect(page.locator('[data-canvas-slides-view]')).toHaveCount(0);
  });

  test('refuses a Claude deck before storing its pictures, and still imports a design', async ({
    page,
  }) => {
    await open(page, '?decks=off');
    await importProject(page, 'deck', syntheticDeck(3).files);
    await expect(
      page.getByText(
        'That project is a slide deck, which cannot be imported yet'
      )
    ).toBeVisible();
    expect(await artifactHtml(page)).toHaveLength(0);
    expect(await page.evaluate(() => window.slidesFixture.uploads)).toEqual([]);

    await importProject(page, 'design', syntheticDesign(2).files);
    await expect
      .poll(async () => (await artifactHtml(page)).length)
      .toBeGreaterThan(0);
    await expect(page.locator('[data-canvas-slides-view]')).toHaveCount(0);
  });

  test('a deck waits for the flag rather than opening on its board', async ({
    page,
  }) => {
    await open(page, '?decks=pending&deck');
    await expect(page.locator('[data-canvas-slides-view]')).toHaveCount(0);
    await expect(page.getByRole('radiogroup', { name: 'View' })).toHaveCount(0);
    await expect(page.getByLabel('Graphics canvas')).toHaveCount(0);

    await page.evaluate(() => window.slidesFixture.offerDecks(true));
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 1');
  });

  test('a deck picked before the flag answers waits for it', async ({
    page,
  }) => {
    await open(page, '?decks=pending');
    await importProject(page, 'deck', syntheticDeck(3).files);
    await expect(page.getByText('Importing…')).toBeVisible();
    // Long enough to read the project, so the answer comes while it waits; a
    // slower read still passes, it only checks less.
    await page.waitForTimeout(2_000);
    const refusal = page.getByText(
      'That project is a slide deck, which cannot be imported yet'
    );
    await expect(refusal).toHaveCount(0);
    await expect(page.getByText('Importing…')).toBeVisible();
    expect(await artifactHtml(page)).toHaveLength(0);

    await page.evaluate(() => window.slidesFixture.offerDecks(true));
    await expect(page.getByTestId('slides-pager')).toHaveText('1 / 3');
    await expect(refusal).toHaveCount(0);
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
