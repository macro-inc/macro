/**
 * The agent's own browser, for real: the computer's Chromium on its display
 * (the one computer use sees), signed in to what the agent signs in to, run
 * by the image as a service. The agent's process keeps one session on it
 * (`session.ts`) and serves its steps to scripts over the relay
 * (`bridge.ts`); a script's process sends its steps there. Either way each
 * step is checked against who drives the screen and is a `browser.step`
 * span, in the agent's process.
 */

import { mkdir, readFile, rm, writeFile } from 'node:fs/promises';
import { dirname } from 'node:path';
import { behavior, type ContextOf } from '@macro-inc/muppet/core/behavior';
import { type Tab, withTab } from '@macro-inc/muppet/utilities/browser';
import { type Page, chromium as playwright } from 'playwright-core';
import { waitForBrowser } from '../../context/desktop-ready.ts';
import type { Base } from '../../context/index.ts';
import { keyHeader } from '../../context/relay.ts';
import { output } from '../../context/shell.ts';
import type { Side } from '../../context/side.ts';
import type {
  ReadSecret,
  SecretFieldName,
  SecretLookup,
  SecretTarget,
  StoredSecret,
  StoreSecret,
} from '../../contracts.ts';
import { useApproval } from '../approvals/context.ts';
import { screenPorts } from '../screen/context.ts';
import { checkoutBehaviorSettings } from '../settings/context.ts';
import {
  bridgeClient,
  bridgeHandler,
  fillSecretClient,
  routeName,
  saveClient,
} from './bridge.ts';
import {
  hostOf,
  maskedAttribute,
  maskSeen,
  type Step,
  type Stepped,
  step,
  type Target,
  wrapped,
} from './browse.ts';
import { type Busy, busyMarker, unmarked } from './busy.ts';
import { type BrowserConfig, browserConfig } from './config.ts';
import { type DriverPorts, driverPorts, refusal } from './driver.ts';
import { type BrowserExit, exitReader } from './exit.ts';
import { writeField } from './fast/platform.ts';
import { withMandate } from './mandate.ts';
import { browserSession } from './session.ts';
import { screenArgv } from './shot.ts';

/** The longest a screen capture may take: one frame of a local display is well under a second. */
const screenCaptureTimeoutMs = 10_000;

/** A connection of a script's own to the current tab, for `withPage`. */
export type Attached = {
  readonly page: Page;
  /** Disconnects; the browser keeps running. */
  readonly close: () => Promise<void>;
  /** Whether the page showed a dialog: the connection then closed, so the session answers it. */
  readonly dialogOpened: () => boolean;
};

/** A field on the page to store in the vault: by its snapshot ref, as `field` of `item`. */
export type SaveToVault = {
  readonly ref: string;
  readonly item: SecretTarget;
  readonly field: SecretFieldName;
};

/** What saving stored: the item, never the value. */
export type Saved = { readonly item: StoredSecret; readonly version: number };

/** A vault field or one-time code to inject directly into a browser field, without the value leaving the agent's process. */
export type FillSecret = { readonly target: Target } & SecretLookup;

export type BrowserPorts = {
  readonly config: BrowserConfig;
  /** One step on the current tab: refused while someone else drives, and a span, wherever it was asked from. */
  readonly step: (action: Step) => Promise<Stepped>;
  /** Connects to the tab a `page` step named. */
  readonly attach: (to: {
    readonly endpoint: string;
    readonly targetId: string;
  }) => Promise<Attached>;
  /** Runs `use` on the newest tab, connecting just for it: for a call's share, which runs outside the session. */
  readonly withTab: <Value>(
    use: (tab: Tab) => Promise<Value>
  ) => Promise<Value>;
  /** Who drives the screen, and the CAPTCHA solver's lease on it. */
  readonly driving: DriverPorts;
  /** Marks the browser busy while a use runs, so the image doesn't restart it under the agent. */
  readonly busy: Busy;
  /** Which network the browser runs on now (`exit.ts`); none when unknown. */
  readonly exit: () => Promise<BrowserExit | undefined>;
  /** Stores a field's value in the vault, read in the agent's process: the value never comes back. */
  readonly save: (input: SaveToVault) => Promise<Saved>;
  /** Injects a vault secret directly into a field in the agent's process: the value never reaches scripts or the model. */
  readonly fillSecret: (input: FillSecret) => Promise<Stepped>;
};

/** How the agent's process stores a value, given by the secrets area (`browserContext`). */
const stores = new WeakMap<Base, StoreSecret>();
/** How the agent's process reads a vault value, given by the secrets area (`browserContext`). */
const readSecrets = new WeakMap<Base, ReadSecret>();

/**
 * Connects to the tab with `targetId`. The connection answers no dialog
 * itself (a Playwright connection with no listener dismisses them): when one
 * opens it disconnects, so what the script was doing fails at once and the
 * dialog stays for the session to report and answer.
 */
export const connectTo = async ({
  endpoint,
  targetId,
}: {
  readonly endpoint: string;
  readonly targetId: string;
}): Promise<Attached> => {
  const browser = await playwright.connectOverCDP(endpoint);
  const close = () => browser.close();
  let dialog = false;
  const leave = () => {
    dialog = true;
    close().catch(() => undefined);
  };
  const dialogOpened = () => dialog;
  try {
    for (const context of browser.contexts()) {
      context.on('page', (page) => page.on('dialog', leave));
      for (const page of context.pages()) page.on('dialog', leave);
    }
    for (const page of browser.contexts().flatMap((each) => each.pages())) {
      const found = await page
        .context()
        .newCDPSession(page)
        .then(async (cdp) => {
          try {
            const { targetInfo } = await cdp.send('Target.getTargetInfo');
            return targetInfo.targetId === targetId;
          } finally {
            await cdp.detach().catch(() => undefined);
          }
        })
        // A tab that closed while we looked isn't the one.
        .catch(() => false);
      if (found) return { page, close, dialogOpened };
    }
  } catch (error) {
    await close();
    throw error;
  }
  await close();
  throw new Error('the tab closed before the script reached it');
};

/** The busy marker's real files and timers, in the image's directory. */
const busyOf = (base: Base, directory: string | undefined): Busy =>
  directory === undefined
    ? unmarked
    : busyMarker({
        directory,
        join: base.join,
        files: {
          mark: async (path) => {
            await mkdir(dirname(path), { recursive: true });
            await writeFile(path, '');
          },
          clear: (path) => rm(path, { force: true }),
        },
        timers: {
          every: (milliseconds, run) => {
            const timer = setInterval(run, milliseconds);
            return () => clearInterval(timer);
          },
          after: (milliseconds, run) => {
            // A linger never keeps the process alive.
            setTimeout(run, milliseconds).unref();
          },
        },
        name: () => crypto.randomUUID(),
        failed: (error) =>
          base.log.event('browser', {
            busyMarker: 'failed',
            error: error instanceof Error ? error.message : String(error),
          }),
      });

const makePorts = (base: Base): BrowserPorts => {
  const config = browserConfig(base);
  const busy = busyOf(base, config.busy);
  const exit = exitReader(config.network);
  const read = driverPorts({
    advisory: config.screenDriver,
    lease: config.solverLease,
    now: () => base.clock.now().epochMilliseconds,
  });
  // Every reader refuses its step when the owner drives (a step, attach,
  // withPage's watch, a call's show): each is recorded, so the hand-back
  // wakes the agent to carry on.
  const screen = screenPorts(base);
  const driving = {
    ...read,
    driver: async () => {
      const current = await read.driver();
      if (current.kind === 'owner' && current.driveId !== undefined)
        await screen.interrupt(current.driveId);
      return current;
    },
  };
  // The image may still be starting the browser (see desktop-ready.ts).
  const ready = () => waitForBrowser(config.endpoint);
  // Checked here too, so attaching is refused however a script reaches it.
  const attach: BrowserPorts['attach'] = async (to) => {
    const refused = refusal(await driving.driver());
    if (refused !== undefined) throw new Error(refused);
    await ready();
    return connectTo(to);
  };
  const shared = {
    config,
    attach,
    withTab: async <Value>(use: (tab: Tab) => Promise<Value>) => {
      await ready();
      return withTab(config.endpoint, use);
    },
    driving,
    busy,
    exit,
  };
  if (base.side.kind === 'script') {
    // A script's (or a call's) process: the session is the agent's.
    const send = bridgeClient({
      relay: base.relay,
      keyHeader,
      send: (request) => fetch(request),
    });
    const save = saveClient({
      relay: base.relay,
      keyHeader,
      send: (request) => fetch(request),
    });
    const fillSecret = fillSecretClient({
      relay: base.relay,
      keyHeader,
      send: (request) => fetch(request),
    });
    return {
      ...shared,
      step: (action) =>
        base.trace('browser.request', async (span) => {
          span.set('browser.step', action.kind);
          return send(withMandate(action), span.traceparent());
        }),
      save: (input) =>
        base.trace('browser.request', async (span) => {
          span.set('browser.step', 'saveToVault');
          return save(input, span.traceparent());
        }),
      fillSecret: (input) =>
        base.trace('browser.request', async (span) => {
          span.set('browser.step', 'fillSecret');
          return fillSecret(input, span.traceparent());
        }),
    };
  }
  // What a script may reach itself: checked on the path, then where it really is.
  const places = {
    writes: [config.screenshots, base.config.root],
    reads: [base.config.root, config.downloads, config.screenshots],
  };
  // A frame of the display, through a file of its own: the shell returns
  // output as text, which a PNG isn't.
  const captureScreen = async (): Promise<Uint8Array> => {
    const display = process.env.DISPLAY;
    if (display === undefined || display === '')
      throw new Error('there is no screen to capture: DISPLAY is not set');
    await mkdir(config.frames, { recursive: true });
    const file = base.join(config.frames, `${crypto.randomUUID()}.png`);
    try {
      await output(
        base.shell,
        screenArgv(config.screenGrabber, display, file),
        { timeoutMs: screenCaptureTimeoutMs }
      );
      return await readFile(file);
    } finally {
      await rm(file, { force: true });
    }
  };
  // Read at each typing, so a changed setting holds from the next field on.
  const behaviorSettings = checkoutBehaviorSettings(base);
  const session = browserSession({
    endpoint: config.endpoint,
    downloads: config.downloads,
    snapshots: config.snapshots,
    join: base.join,
    places,
    captureScreen,
    keyDelayMs: async () =>
      (await behaviorSettings.read()).settings.typingKeyDelayMs,
    useApproval: (approval, danger) =>
      useApproval(base.macro, approval, danger),
  });
  const ensureReady = async () => {
    if (!session.connected()) await ready();
  };
  const guarded = (action: Step, parent?: string) =>
    busy.hold(() =>
      step(
        {
          driver: driving.driver,
          session: async (...request: Parameters<typeof session.step>) => {
            await ensureReady();
            return session.step(...request);
          },
          trace: base.trace,
          places,
          exit,
        },
        action,
        parent
      )
    );
  // Read here and stored from here: the value never leaves this process. Its
  // span has the field and the item's id, never the value.
  const save = (input: SaveToVault, parent?: string): Promise<Saved> =>
    base.trace(
      'browser.save_to_vault',
      async (span) => {
        span.set('browser.save_field', input.field);
        const store = stores.get(base);
        if (store === undefined)
          throw new Error("this process can't store in the vault");
        const ready = async () => {
          const refused = refusal(await driving.driver());
          if (refused !== undefined) throw new Error(refused);
        };
        await ready();
        const value = await session.read({ ref: input.ref }, ready);
        const saved = await store({
          value,
          field: input.field,
          item: input.item,
        });
        span.set('browser.save_item_id', saved.item.itemId);
        return saved;
      },
      parent
    );
  // Disclosed here and injected directly into Chromium via CDP: the value
  // never leaves this process or touches the clipboard. Its span carries only
  // the field/item id and host, never the secret value.
  const fillSecret = (input: FillSecret, parent?: string): Promise<Stepped> =>
    busy.hold(() =>
      base.trace(
        'browser.fill_secret',
        async (span) => {
          span.set(
            'browser.fill_secret_field',
            'code' in input ? 'totp' : input.field
          );
          span.set('browser.fill_secret_item_id', input.item.itemId);
          const read = readSecrets.get(base);
          if (read === undefined)
            throw new Error("this process can't read from the vault");
          const checkDriver = async () => {
            const refused = refusal(await driving.driver());
            if (refused !== undefined) throw new Error(refused);
          };
          await checkDriver();
          await ensureReady();
          const value = await read(
            'code' in input
              ? { item: input.item, code: true }
              : { item: input.item, field: input.field }
          );
          const mask =
            value === ''
              ? undefined
              : {
                  known: [{ name: 'vault secret', value }],
                  shortestKnown: 1,
                };
          const { value: seen, count: masked } = maskSeen(
            await session.fillSecret(input.target, value, checkDriver),
            mask
          );
          span.set('browser.host', hostOf(seen.url));
          if (masked > 0) span.set(maskedAttribute, masked);
          return wrapped(seen);
        },
        parent
      )
    );
  base.side.serve(routeName, bridgeHandler(guarded, save, fillSecret));
  return {
    ...shared,
    step: (action) => guarded(withMandate(action)),
    save,
    fillSecret,
  };
};

/** One set of ports per context: the agent's process keeps one session, and serves only it. */
const made = new WeakMap<Base, BrowserPorts>();

export const browserPorts = (base: Base): BrowserPorts => {
  const known = made.get(base);
  if (known !== undefined) return known;
  const ports = makePorts(base);
  made.set(base, ports);
  return ports;
};

/**
 * What the browser adds to the agent's context; `store` is how the agent's
 * process stores a value it reads (saveToVault), and `readSecret` is how it
 * discloses a vault value for direct field injection (fillSecret).
 */
export const browserContext = (
  base: Base,
  side: Side,
  store: StoreSecret,
  readSecret: ReadSecret
) => {
  stores.set(base, store);
  readSecrets.set(base, readSecret);
  return behavior<Base>().decorate({
    browser: browserPorts(base),
    writeBrowserField: writeField(side),
  });
};

export type BrowserContext = ContextOf<ReturnType<typeof browserContext>>;
