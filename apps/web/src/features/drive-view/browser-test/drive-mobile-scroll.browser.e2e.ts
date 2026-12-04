import {
  type ElementHandle,
  expect,
  type Locator,
  type Page,
  test,
} from '@playwright/test';

// Every list is longer than the screen (`many`), on the touch workspace.
const FIXTURE_URL =
  '/src/features/drive-view/browser-test/drive-redesign.html?mobile=1&many';

// A phone: 390x844 CSS pixels, touch input. Playwright turns the wheel off in
// mobile WebKit, and the wheel is how the WebKit run scrolls, so WebKit gets
// the phone's screen and touch without the mobile flag.
const PHONE = { width: 390, height: 844 };
const SWIPE_DISTANCE = 400;
test.use({
  viewport: PHONE,
  hasTouch: true,
  isMobile: async ({ browserName }, use) => {
    await use(browserName !== 'webkit');
  },
});

/**
 * WebKit has no `Touch` constructor and its `TouchEvent` takes touch lists:
 * its legacy `createTouch` and `createTouchList` make them.
 */
type TouchDocument = Document & {
  createTouch(
    view: Window,
    target: EventTarget,
    identifier: number,
    pageX: number,
    pageY: number,
    screenX: number,
    screenY: number
  ): Touch;
  createTouchList(...touches: Touch[]): TouchList;
};

test.beforeEach(async ({ page }) => {
  page.on('pageerror', (error) => {
    throw error;
  });
  // The fixture has no backend: refuse what the app asks of one at once.
  await page.route(
    (url) => url.hostname !== '127.0.0.1',
    (route) => route.abort()
  );
  await page.addInitScript(() => {
    window.localStorage.clear();
  });
  await page.goto(FIXTURE_URL);
  // The dev server's first load of the fixture can be slow.
  await expect(page.getByRole('heading', { name: 'My Drive' })).toBeVisible({
    timeout: 30_000,
  });
  expect(await page.evaluate(() => window.innerWidth)).toBe(PHONE.width);
});

/** The nearest element around `item` that scrolls vertically. */
async function scrollerOf(item: Locator): Promise<ElementHandle<Element>> {
  const handle = await item.evaluateHandle((element) => {
    let current = element.parentElement;
    while (current) {
      const { overflowY } = getComputedStyle(current);
      if (overflowY === 'auto' || overflowY === 'scroll') return current;
      current = current.parentElement;
    }
    throw new Error('No scroll container around the item');
  });
  return handle as ElementHandle<Element>;
}

/** The scroller's offset once it has stayed put for ten frames. */
function settledScrollTop(scroller: ElementHandle<Element>) {
  return scroller.evaluate(
    (element) =>
      new Promise<number>((resolve) => {
        let last = -1;
        let stillFrames = 0;
        const frame = () => {
          if (element.scrollTop === last) stillFrames += 1;
          else stillFrames = 0;
          last = element.scrollTop;
          if (stillFrames >= 10) resolve(last);
          else requestAnimationFrame(frame);
        };
        requestAnimationFrame(frame);
      })
  );
}

/**
 * Expects nothing under `point` to stop a finger dragging up: no
 * `touch-action` that rules out vertical panning, and no touch listener
 * that cancels the drag. For WebKit, where Playwright can't drag a real
 * touch. Run it while the list has room to move: a sheet cancels a drag
 * past the end of its list so the page behind stays put.
 */
async function expectTouchDragAllowed(
  page: Page,
  point: { x: number; y: number },
  distance: number
) {
  const blocked = await page.evaluate(
    ({ x, y, distance }) => {
      const target = document.elementFromPoint(x, y);
      if (!target) throw new Error('Nothing under the finger');
      const problems: string[] = [];
      for (
        let element: Element | null = target;
        element;
        element = element.parentElement
      ) {
        const { touchAction } = getComputedStyle(element);
        const pans =
          touchAction === 'auto' ||
          touchAction === 'manipulation' ||
          touchAction.includes('pan-y');
        if (!pans) problems.push(`touch-action: ${touchAction}`);
      }
      const touchDocument = document as TouchDocument;
      const send = (type: string, clientY: number) => {
        const touch = touchDocument.createTouch(
          window,
          target,
          1,
          x + window.scrollX,
          clientY + window.scrollY,
          x,
          clientY
        );
        const active =
          type === 'touchend'
            ? touchDocument.createTouchList()
            : touchDocument.createTouchList(touch);
        // The DOM types want arrays of touches where WebKit wants touch
        // lists, so the event is built untyped.
        const event: TouchEvent = Reflect.construct(TouchEvent, [
          type,
          {
            touches: active,
            targetTouches: active,
            changedTouches: touchDocument.createTouchList(touch),
            bubbles: true,
            cancelable: true,
            composed: true,
          },
        ]);
        target.dispatchEvent(event);
        if (event.defaultPrevented) problems.push(`${type} cancelled`);
      };
      send('touchstart', y);
      send('touchmove', y - distance / 2);
      send('touchmove', y - distance);
      send('touchend', y - distance);
      return problems;
    },
    { ...point, distance }
  );
  expect(blocked, 'what stops a touch drag').toEqual([]);
}

/**
 * Scrolls the list under `point` toward its end. Chromium takes a real touch
 * drag, one finger moving up the screen, as browser input
 * (`synthesizeScrollGesture` drags nothing in headless Chromium). WebKit
 * turns the wheel under it instead.
 */
async function swipeUp(
  page: Page,
  browserName: string,
  point: { x: number; y: number }
) {
  const distance = SWIPE_DISTANCE;
  if (browserName === 'chromium') {
    const cdp = await page.context().newCDPSession(page);
    const steps = 10;
    const at = (step: number) => [
      { x: point.x, y: point.y - (distance * step) / steps, id: 1 },
    ];
    await cdp.send('Input.dispatchTouchEvent', {
      type: 'touchStart',
      touchPoints: at(0),
    });
    for (let step = 1; step <= steps; step += 1) {
      await cdp.send('Input.dispatchTouchEvent', {
        type: 'touchMove',
        touchPoints: at(step),
      });
    }
    await cdp.send('Input.dispatchTouchEvent', {
      type: 'touchEnd',
      touchPoints: [],
    });
    await cdp.detach();
    return;
  }
  await page.mouse.move(point.x, point.y);
  await page.mouse.wheel(0, distance);
}

/**
 * Swipes up over `area` until its list stops moving, then expects the list to
 * have scrolled and `lastItem`, below the fold at first, to be on screen.
 */
async function expectScrollsToEnd(
  page: Page,
  browserName: string,
  area: Locator,
  lastItem: Locator
) {
  await expect(lastItem).toBeAttached();
  await expect(lastItem).not.toBeInViewport();
  // Wait for a sheet sliding in to come to rest before aiming at it.
  await expect(area).toBeInViewport({ ratio: 1 });
  const box = await area.boundingBox();
  if (!box) throw new Error('The list has no box');
  const point = {
    x: Math.round(box.x + box.width / 2),
    y: Math.round(box.y + box.height * 0.7),
  };
  const scroller = await scrollerOf(lastItem);
  let scrollTop = await settledScrollTop(scroller);
  if (browserName === 'webkit') {
    await expectTouchDragAllowed(page, point, SWIPE_DISTANCE);
  }
  // Stop once two swipes in a row leave the list where it was.
  let stalls = 0;
  for (let swipe = 0; swipe < 30 && stalls < 2; swipe += 1) {
    await swipeUp(page, browserName, point);
    const next = await settledScrollTop(scroller);
    stalls = next === scrollTop ? stalls + 1 : 0;
    scrollTop = next;
  }
  expect(scrollTop, 'how far the list scrolled').toBeGreaterThan(0);
  await expect(lastItem).toBeInViewport({ ratio: 1 });
  const itemBox = await lastItem.boundingBox();
  if (!itemBox) throw new Error('The last item has no box');
  expect(itemBox.y).toBeGreaterThanOrEqual(0);
  expect(itemBox.y + itemBox.height).toBeLessThanOrEqual(PHONE.height);
}

const content = (page: Page) => page.locator('[data-view-shell-content]');

const sidebarOf = (page: Page) =>
  page.getByRole('complementary', { name: 'Drive navigation' });

/** Opens a view from the sidebar; a row's name may end in its count. */
async function openView(page: Page, name: string) {
  await page.getByRole('button', { name: 'Show sidebar' }).click();
  await sidebarOf(page)
    .getByRole('button', { name: new RegExp(`^${name}`) })
    .click();
  await expect(page.getByRole('heading', { name })).toBeVisible();
}

test('My Drive List scrolls to its last row', async ({ page, browserName }) => {
  await expectScrollsToEnd(
    page,
    browserName,
    content(page),
    content(page).locator('[data-drive-mobile-row]').last()
  );
});

test('My Drive Grid scrolls to its last card', async ({
  page,
  browserName,
}) => {
  await page.getByRole('button', { name: 'Open file filters' }).click();
  const drawer = page.getByRole('dialog', { name: 'Sort & Filter' });
  await drawer.getByRole('radio', { name: 'Grid' }).click();
  await page.keyboard.press('Escape');
  await expect(drawer).toBeHidden();
  await expectScrollsToEnd(
    page,
    browserName,
    content(page),
    content(page).locator('[data-drive-mobile-card]').last()
  );
});

test('Recent scrolls to its last row', async ({ page, browserName }) => {
  await openView(page, 'Recent');
  await expectScrollsToEnd(
    page,
    browserName,
    content(page),
    content(page).locator('[data-drive-mobile-row]').last()
  );
});

test('Shared with me scrolls to the last row of its last section', async ({
  page,
  browserName,
}) => {
  await openView(page, 'Shared with me');
  await expectScrollsToEnd(
    page,
    browserName,
    content(page),
    page
      .locator(
        '[data-drive-mobile-shared-section="team_or_channel"] [data-drive-mobile-row]'
      )
      .last()
  );
});

test('Starred scrolls to its last row', async ({ page, browserName }) => {
  await openView(page, 'Starred');
  await expectScrollsToEnd(
    page,
    browserName,
    content(page),
    content(page).locator('[data-press-surface]').last()
  );
});

test('Trash scrolls to its last row', async ({ page, browserName }) => {
  await openView(page, 'Trash');
  await expectScrollsToEnd(
    page,
    browserName,
    content(page),
    content(page).getByRole('button', { name: 'Restore' }).last()
  );
});

test('a folder scrolls to its last row', async ({ page, browserName }) => {
  await page.locator('[data-drive-mobile-row="folder-archive"]').click();
  await expect(
    page.getByRole('heading', { name: 'Quarterly Archive' })
  ).toBeVisible();
  await expectScrollsToEnd(
    page,
    browserName,
    content(page),
    content(page).locator('[data-drive-mobile-row]').last()
  );
});

test('search results scroll to their last row', async ({
  page,
  browserName,
}) => {
  await page.getByRole('button', { name: 'Search Drive' }).click();
  await page.locator('[data-drive-mobile-search-input]').fill('Weekly');
  await expect(
    content(page).getByText('Weekly Metrics Report #40')
  ).toBeAttached();
  await expectScrollsToEnd(
    page,
    browserName,
    content(page),
    content(page).locator('[data-drive-mobile-row]').last()
  );
});

test('the sidebar scrolls to its last item', async ({ page, browserName }) => {
  await page.getByRole('button', { name: 'Show sidebar' }).click();
  const sidebar = sidebarOf(page);
  await expect(sidebar).toBeVisible();
  // Thirty folders, then thirty starred files: Favorites ends the sidebar.
  const favorites = sidebar.getByRole('region', { name: 'Favorites' });
  await expectScrollsToEnd(
    page,
    browserName,
    sidebar,
    favorites.locator('[data-view-sidebar-item]').last()
  );
});
