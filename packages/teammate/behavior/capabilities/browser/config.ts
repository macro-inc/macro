/**
 * The agent's browser's settings: where it answers (from startup), and where
 * screenshots, downloads and long snapshots go. Nothing else in the area
 * names a path.
 */
import type { Config } from '../../context/config.ts';
import type { State } from '../../context/state.ts';

/** The owner of the browser's state directories. */
export const owner = 'browser';

export type BrowserConfig = {
  /** Where its DevTools answer. */
  readonly endpoint: string;
  /** Where screenshots go unless a path is given. */
  readonly screenshots: string;
  /** Where the browser's downloads are saved: never committed. */
  readonly downloads: string;
  /** Where a snapshot too long to return whole is written: never committed. */
  readonly snapshots: string;
  /** Where a screen capture's frame is written before it becomes a screenshot: never committed. */
  readonly frames: string;
  /** The ffmpeg that reads the X display: `ffmpeg` and `ffmpeg-headless` are built without x11grab. */
  readonly screenGrabber: string;
  /** The harness's take-over file: present while the owner drives the screen. */
  readonly screenDriver: string;
  /** The CAPTCHA solver's lease on the browser. */
  readonly solverLease: string;
  /** Where a use of the browser marks it busy (`busy.ts`): the image's, from startup; none off a computer. */
  readonly busy: string | undefined;
  /** The image's snapshot of the browser's network (`exit.ts`), from startup; none off a computer. */
  readonly network: string | undefined;
};

const screenshotsDirectory = 'screenshots';
const downloadsDirectory = 'downloads';
const snapshotsDirectory = 'snapshots';
const framesDirectory = 'frames';
const screenGrabber = 'ffmpeg-x11grab';
/** Where the harness writes the owner's take-over, under the agent's home (agent-screen core). */
const screenDriverPath = ['state', 'screen-driver'] as const;
const solverLeaseFile = 'solver-lease.json';

export const browserConfig = ({
  browserEndpoint,
  browserBusy,
  browserNetwork,
  state,
  config,
  join,
}: {
  /** Its DevTools endpoint, from startup (`MUPPET_BROWSER_CDP_URL`). */
  readonly browserEndpoint: string;
  /** The image's busy directory, from startup (`MUPPET_BROWSER_BUSY_DIRECTORY`). */
  readonly browserBusy?: string;
  /** The image's snapshot of the browser's network, from startup (`MUPPET_BROWSER_NETWORK_FILE`). */
  readonly browserNetwork?: string;
  readonly state: Pick<State, 'private' | 'run'>;
  readonly config: Pick<Config, 'home'>;
  readonly join: (...parts: readonly string[]) => string;
}): BrowserConfig => ({
  endpoint: browserEndpoint,
  screenshots: join(state.private(owner), screenshotsDirectory),
  downloads: join(state.run(owner), downloadsDirectory),
  snapshots: join(state.run(owner), snapshotsDirectory),
  frames: join(state.run(owner), framesDirectory),
  screenGrabber,
  screenDriver: join(config.home, ...screenDriverPath),
  solverLease: join(state.run(owner), solverLeaseFile),
  busy: browserBusy,
  network: browserNetwork,
});
