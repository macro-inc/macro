import assert from 'node:assert/strict';
import type { Browser } from 'webdriverio';
import { fixtureId, USER_ID } from './fixtures/mail';

/** Read-only native-cache diagnostics; never seed the cache or replace IPC. */
export async function invokeNative(
  browser: Browser,
  command: string,
  args: Record<string, unknown>
) {
  return browser.execute(
    async (command, args) => {
      const tauri = (
        window as unknown as {
          __TAURI_INTERNALS__?: {
            invoke: (
              command: string,
              args: Record<string, unknown>
            ) => Promise<unknown>;
          };
        }
      ).__TAURI_INTERNALS__;
      if (!tauri) throw new Error('Not a native Tauri webview');
      return await tauri.invoke(command, args);
    },
    command,
    args
  );
}

export async function checkpoints(browser: Browser) {
  return browser.execute(
    (userId) =>
      Object.keys(localStorage)
        .filter(
          (key) =>
            key.startsWith('graphql-soup-backfill:') &&
            key.includes(userId) &&
            // A lane's `:failed` marker holds a bare storage generation.
            !key.endsWith(':failed')
        )
        .map((key) => ({
          key,
          ...(JSON.parse(localStorage.getItem(key) ?? '{}') as {
            completed: boolean;
            pagesFetched: number;
          }),
        })),
    USER_ID
  );
}

const METADATA_LANES = [
  ':email-signal-filter-metadata',
  ':email-noise-filter-metadata',
];

export async function waitForBackfill(browser: Browser, pages: number) {
  await browser.waitUntil(
    async () => {
      const lanes = (await checkpoints(browser)).filter((checkpoint) =>
        METADATA_LANES.some((suffix) => checkpoint.key.endsWith(suffix))
      );
      return (
        lanes.length === METADATA_LANES.length &&
        lanes.every((lane) => lane.completed) &&
        lanes.reduce((total, lane) => total + lane.pagesFetched, 0) === pages
      );
    },
    {
      timeout: 120_000,
      timeoutMsg: `Real metadata backfill did not checkpoint all ${pages} pages`,
    }
  );
}

export async function assertNativeRecords(browser: Browser) {
  const result = (await invokeNative(
    browser,
    'graphql_cache_read_records_by_keys',
    {
      document:
        'fragment NativeE2ERecord on GraphqlSoupEmailThread { id name isRead inboxVisible }',
      fragmentName: 'NativeE2ERecord',
      keys: [4, 6, 8, 9, 10, 12].map(
        (n) => `GraphqlSoupEmailThread:${fixtureId(n)}`
      ),
    }
  )) as { records: { recordKey: string; record: { id: string } | null }[] };
  assert.equal(result.records.length, 6);
  assert.deepEqual(
    result.records.map((record) => record.record?.id).sort(),
    [4, 6, 8, 9, 10, 12].map(fixtureId).sort()
  );
}

/** Assert exact row identities rather than counts or cached labels alone. */
export async function expectRows(browser: Browser, numbers: number[]) {
  const expected = numbers.map(fixtureId).sort();
  await browser.waitUntil(
    async () => {
      const actual = await browser.execute(() =>
        [...document.querySelectorAll('[data-entity-id]')]
          .map((element) => element.getAttribute('data-entity-id'))
          .filter(
            (id): id is string =>
              id?.startsWith('00000000-0000-0000-0000-') ?? false
          )
      );
      return (
        JSON.stringify([...new Set(actual)].sort()) === JSON.stringify(expected)
      );
    },
    {
      timeout: 15_000,
      timeoutMsg: `Expected visible mail rows ${numbers.join(', ')} from the native cache.`,
    }
  );
}

/** Exercise the same native HTTP transport as the app, not the runner's fetch. */
export async function nativeHttpReachable(browser: Browser, origin: string) {
  return browser.execute(async (origin) => {
    const modulePath = '/src/lib/core/util/platformFetch.ts';
    const { platformFetch }: { platformFetch: typeof fetch } = await import(
      modulePath
    );
    try {
      return (
        await platformFetch(`${origin}/health`, {
          signal: AbortSignal.timeout(2000),
        })
      ).ok;
    } catch {
      return false;
    }
  }, origin);
}

/** Noise is an Inbox view radio in the list header; All is the All mail sidebar row. */
export async function selectTab(browser: Browser, label: 'Noise' | 'All') {
  const tab =
    label === 'Noise'
      ? browser.$(
          '//*[@role="radiogroup"][@aria-label="Inbox view"]//label[normalize-space(.)="Noise"]'
        )
      : browser.$(
          '//nav[@aria-label="Email library"]//button[.//span[normalize-space(.)="All mail"]]'
        );
  const selected =
    label === 'Noise' ? browser.$('//input[@name and @value="noise"]') : tab;
  // WebKitWebDriver's pointer clicks can hit the adjacent row in this Tauri
  // window. Activate the labeled control's real UI handler, not query/cache state.
  await tab.waitForDisplayed({ timeout: 5000 });
  await tab.execute((element) => element.click());
  await browser.waitUntil(
    async () =>
      label === 'Noise'
        ? (await selected.getAttribute('data-checked')) !== null
        : (await selected.getAttribute('aria-current')) === 'page',
    {
      timeout: 5000,
      timeoutMsg: `${label} tab did not become selected`,
    }
  );
}

/** The account initials on the rail's Settings button, once they read `expected`. */
export async function expectAccountInitials(
  browser: Browser,
  expected: string
) {
  const avatar = browser.$('[data-sidebar-next-item="settings"]');
  await avatar.waitForExist({ timeout: 30_000 });
  let shown = '';
  try {
    await browser.waitUntil(
      async () => {
        shown = (await avatar.getText()).trim();
        return shown === expected;
      },
      { timeout: 30_000 }
    );
  } catch {
    throw new Error(
      `Account initials: expected ${JSON.stringify(expected)}, got ${JSON.stringify(shown)}`
    );
  }
}

/** Settings > Account's editable first and last name, once both are shown. */
export async function expectAccountName(
  browser: Browser,
  expected: { first: string; last: string }
) {
  const first = browser.$('input[placeholder="Enter First Name"]');
  const last = browser.$('input[placeholder="Enter Last Name"]');
  await first.waitForDisplayed({ timeout: 30_000 });
  let shown = { first: '', last: '' };
  try {
    await browser.waitUntil(
      async () => {
        shown = {
          first: await first.getValue(),
          last: await last.getValue(),
        };
        return shown.first === expected.first && shown.last === expected.last;
      },
      { timeout: 30_000 }
    );
  } catch {
    throw new Error(
      `Account name: expected ${JSON.stringify(expected)}, got ${JSON.stringify(shown)}`
    );
  }
}

/**
 * The controls that the pane cuts off in the header holding the `search`
 * button or field (its aria-label, placeholder or label), and the other
 * controls in its header: each must lie inside its
 * top bar and be the element at its own center, so a control laid out past
 * the bar's edge, clipped by the scrolling actions row, or covered by an open
 * search field, is listed. Controls kept mounted but hidden (a collapsed
 * search field, `aria-hidden` and `inert`) and visually hidden labels
 * (`sr-only`) are skipped.
 */
export async function clippedHeaderControls(browser: Browser, search: string) {
  return browser.execute((label) => {
    // A field named by a visually hidden label is checked as its input.
    const button =
      document.querySelector(
        `[aria-label="${label}"], [placeholder="${label}"]`
      ) ??
      [...document.querySelectorAll('label')].find(
        (element) => element.textContent?.trim() === label
      )?.control;
    const bar = button?.closest('[data-view-shell-top-bar]');
    if (!button || !bar) return [`no header with ${label}`];
    const bounds = bar.getBoundingClientRect();
    // The visible span: the bar, narrowed by any row inside it that clips
    // what overflows it (the scrolling actions row).
    const visibleSpan = (control: Element) => {
      let { left, right } = bounds;
      for (
        let parent = control.parentElement;
        parent && parent !== bar;
        parent = parent.parentElement
      ) {
        if (getComputedStyle(parent).overflowX === 'visible') continue;
        const clip = parent.getBoundingClientRect();
        left = Math.max(left, clip.left);
        right = Math.min(right, clip.right);
      }
      return { left, right };
    };
    return [...new Set([...bar.querySelectorAll('button, label'), button])]
      .map((control) => ({
        control,
        box: control.getBoundingClientRect(),
        edge: visibleSpan(control),
      }))
      .filter(
        ({ control, box }) =>
          box.width > 0 &&
          box.height > 0 &&
          !control.classList.contains('sr-only') &&
          !control.closest('[aria-hidden="true"], [inert]')
      )
      .filter(({ control, box, edge }) => {
        const hit = document.elementFromPoint(
          box.left + box.width / 2,
          box.top + box.height / 2
        );
        return (
          box.left < edge.left - 0.5 ||
          box.right > edge.right + 0.5 ||
          !hit ||
          !control.contains(hit)
        );
      })
      .map(
        ({ control, box, edge }) =>
          `${control.getAttribute('aria-label') ?? control.textContent?.trim()} at ${Math.round(box.left)}..${Math.round(box.right)} in a header ending at ${Math.round(edge.right)}`
      );
  }, search);
}

/**
 * Opens Home and checks it shows the fixture user's empty feed, with the
 * tutorial entry, and not the load error. Offline, it first waits for Home's
 * refresh to fail ("Home could not be refreshed"). The empty state says
 * "Welcome home" when the email links can't be read (after an offline
 * reload) and "No activity yet" otherwise; either is the empty feed.
 */
export async function expectHomeEmpty(
  browser: Browser,
  options: { offline: boolean }
) {
  const home = browser.$('[data-sidebar-next-item="home"]');
  await home.waitForExist({ timeout: 30_000 });
  await home.execute((element) => element.click());
  const homeText = () =>
    browser.execute(
      () =>
        document.querySelector('[role="grid"][aria-label="Home"]')
          ?.textContent ?? ''
    );
  const showsEmptyFeed = (text: string) =>
    text.includes('Watch tutorial') &&
    (text.includes('No activity yet') || text.includes('Welcome home'));
  const settled = (text: string) =>
    text.includes('couldn’t be loaded') ||
    (showsEmptyFeed(text) &&
      (!options.offline || text.includes('could not be refreshed')));
  let text = '';
  await browser.waitUntil(
    async () => {
      text = await homeText();
      return settled(text);
    },
    {
      timeout: 30_000,
      timeoutMsg: 'Home did not show its empty feed',
    }
  );
  assert(
    !text.includes('couldn’t be loaded'),
    `Home replaced its feed with the load error: ${JSON.stringify(text)}`
  );
}

/**
 * The Home composer's mode options (Auto, Chat, Code) whose name is cut off:
 * its text ellipsized, or the option outside the switch's track or the window.
 * An empty list means every option reads in full.
 */
export async function clippedModeOptions(browser: Browser) {
  return browser.execute(() => {
    const track = document.querySelector('[aria-label="Conversation mode"]');
    if (!track) return ['no Conversation mode switch'];
    const bounds = track.getBoundingClientRect();
    const options = [...track.querySelectorAll('label')].filter(
      (option) => option.getBoundingClientRect().width > 0
    );
    if (options.length === 0) return ['no visible mode options'];
    return options.flatMap((option) => {
      const name = option.textContent?.trim() ?? '';
      const text = [...option.querySelectorAll('span')].find(
        (span) =>
          span.children.length === 0 && span.textContent?.trim() === name
      );
      const box = option.getBoundingClientRect();
      // Layout widths are fractional and scrollWidth is rounded up.
      const shown = text ? Math.ceil(text.getBoundingClientRect().width) : 0;
      const needed = text?.scrollWidth ?? 0;
      const problems: string[] = [];
      if (!text) problems.push(`${name}: no visible name`);
      else if (needed > shown)
        problems.push(`${name}: text ${shown}px of ${needed}px`);
      if (
        box.left < bounds.left - 0.5 ||
        box.right > bounds.right + 0.5 ||
        box.right > window.innerWidth + 0.5
      )
        problems.push(
          `${name}: at ${Math.round(box.left)}..${Math.round(box.right)} outside the switch ${Math.round(bounds.left)}..${Math.round(bounds.right)} or the ${window.innerWidth}px window`
        );
      return problems;
    });
  });
}
