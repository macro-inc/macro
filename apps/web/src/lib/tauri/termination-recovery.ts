import { t } from '@app/lib/i18n';
import {
  type NavigationCause,
  type SplitRouterMiddlewareContext,
  splitPanePaths,
} from '@app/lib/split-router';
import { LAYOUT_SEARCH_KEY } from '@app/lib/split-router/routes/layout-param';
import type { DesktopSnapshot } from '@app/observability/desktop';
import { frontendInstanceId } from '@app/observability/frontend-instance';
import type { EventSnapshot } from '@app/observability/generated/native-diagnostics';
import { toast } from '@core/component/Toast/Toast';
import { isPlatform } from '@core/util/platform';
import { Telemetry } from '@macro-inc/observability';
import { match } from 'ts-pattern';
import { z } from 'zod';

/**
 * A WebContent kill this soon after a pane opened, with the app in front the
 * whole time, is taken to be that pane's doing: it is what had just started
 * loading. The reload that follows starts within the same bound, so an older
 * kill never closes anything.
 */
export const KILLED_OPENING_WINDOW_MS = 60_000;

const OPENED_PANES_KEY = 'macro-opened-panes';
const MAX_OPENED_PANES = 8;

/** The panes a document navigated to, kept where its replacement can read them. */
const OPENED_PANES_SCHEMA = z.object({
  frontend: z.string(),
  paths: z.array(z.string()),
});
export type OpenedPanes = z.infer<typeof OPENED_PANES_SCHEMA>;

export type KilledOpening = {
  /** The route the document last navigated to, or null when it died loading the URL it started on. */
  route: string | null;
  msBeforeKill: number;
};

/**
 * Whether the document this one replaces was killed within a minute of
 * opening what it last opened, without the app leaving the front in between,
 * and recently enough that this document is the reload that followed. iOS
 * reloads the WebView on the same URL after a kill, so without this a pane
 * that runs WebContent out of memory reopens and kills it again, over and
 * over, and nothing the person taps (Back included) lasts long enough to
 * take effect.
 */
export function killedWhileOpening(
  recent: EventSnapshot,
  now: number
): KilledOpening | undefined {
  // Read before this document records its own start, so still the old one.
  const previous = recent.currentFrontendInstanceId;
  if (!previous) return;
  const entries = [
    ...recent.events,
    ...(recent.heartbeat ? [recent.heartbeat] : []),
  ].sort((a, b) => a.sequence - b.sequence);
  // Foreground and background count whichever document they were recorded
  // under: a document can start while the app is in the background.
  let visible = true;
  let leftFront = false;
  let opened: { at: number; route: string | null } | undefined;
  for (const { event, timestampMs, frontendInstanceId: frontend } of entries) {
    const ours = frontend === previous;
    const killed = match(event)
      .with({ kind: 'background' }, () => {
        visible = false;
        leftFront = true;
        return false;
      })
      .with({ kind: 'foreground' }, () => {
        visible = true;
        return false;
      })
      .with({ kind: 'visibility' }, { kind: 'heartbeat' }, (change) => {
        visible = change.visible;
        if (!change.visible) leftFront = true;
        return false;
      })
      .with({ kind: 'started' }, () => {
        if (ours) opened = { at: timestampMs, route: null };
        leftFront = !visible;
        return false;
      })
      // A search write opens nothing.
      .with({ kind: 'navigated', cause: 'search' }, () => false)
      .with({ kind: 'navigated' }, ({ route }) => {
        if (ours) opened = { at: timestampMs, route };
        leftFront = !visible;
        return false;
      })
      .with({ kind: 'web_content_terminated' }, () => ours)
      .otherwise(() => false);
    if (!killed) continue;
    // A kill noticed only on return to the app happened while it was away.
    if (leftFront || !opened) return;
    const msBeforeKill = timestampMs - opened.at;
    const msSinceKill = now - timestampMs;
    if (msBeforeKill < 0 || msBeforeKill > KILLED_OPENING_WINDOW_MS) return;
    if (msSinceKill < 0 || msSinceKill > KILLED_OPENING_WINDOW_MS) return;
    return { route: opened.route, msBeforeKill };
  }
  return undefined;
}

/** The app URL's path and query, split as the hash router reads them. */
function splitAppUrl(appUrl: string) {
  const queryAt = appUrl.indexOf('?');
  if (queryAt === -1) return { path: appUrl, search: '' };
  return { path: appUrl.slice(0, queryAt), search: appUrl.slice(queryAt + 1) };
}

/** The canonical path of the URL's front pane, the one a phone's Back would close. */
export function frontPanePath(appUrl: string): string | undefined {
  const front = splitPanePaths(splitAppUrl(appUrl).path).at(-1);
  if (!front) return;
  return `/${front.join('/')}`;
}

/**
 * The app URL (`/a/~/b?s1.x.y=1`, the hash router's path) without its front
 * pane. A URL with one pane becomes `/`, the app's default view.
 */
export function withoutFrontPane(appUrl: string): string {
  const { path, search } = splitAppUrl(appUrl);
  const panes = splitPanePaths(path);
  const front = panes.length - 1;
  if (front < 1) return '/';
  const kept = panes.slice(0, front).map((segments) => segments.join('/'));
  const query = new URLSearchParams();
  for (const [key, value] of new URLSearchParams(search)) {
    if (key === LAYOUT_SEARCH_KEY || key.startsWith(`s${front}.`)) continue;
    query.append(key, value);
  }
  const rest = query.toString();
  return `/${kept.join('/~/')}${rest ? `?${rest}` : ''}`;
}

function readOpenedPanes(): OpenedPanes | undefined {
  try {
    const stored = sessionStorage.getItem(OPENED_PANES_KEY);
    if (!stored) return;
    const parsed = OPENED_PANES_SCHEMA.safeParse(JSON.parse(stored));
    return parsed.success ? parsed.data : undefined;
  } catch {
    return undefined;
  }
}

/**
 * The record after a pane navigates to `path`. Only an opening counts: the
 * panes a document restores at start (all of them), or a pane the app opens
 * (`navigate`), which replaces the rest. A search write changes nothing. A
 * step through history (`history`, or `external`, which browser Back also
 * is) clears it, so a pane the person went back to is never closed.
 */
export function nextOpenedPanes(
  stored: OpenedPanes | undefined,
  frontend: string,
  path: string,
  cause: NavigationCause
): OpenedPanes | undefined {
  const earlier = stored?.frontend === frontend ? stored.paths : [];
  return match(cause)
    .with('search', () => undefined)
    .with('history', 'external', () => ({ frontend, paths: [] }))
    .with('initial', () => ({
      frontend,
      paths: [...earlier, path].slice(-MAX_OPENED_PANES),
    }))
    .with('navigate', () => ({ frontend, paths: [path] }))
    .exhaustive();
}

/**
 * Router middleware: remembers the panes this document opened, so after a
 * kill the next one closes the front pane only if it is one of them (see
 * `nextOpenedPanes`). Session storage outlives the WebView's content process.
 * Never changes the navigation.
 */
export function rememberOpenedPane({
  path,
  cause,
}: Pick<SplitRouterMiddlewareContext, 'path' | 'cause'>): undefined {
  if (!isPlatform('ios')) return;
  const next = nextOpenedPanes(
    readOpenedPanes(),
    frontendInstanceId,
    path,
    cause
  );
  if (!next) return;
  try {
    sessionStorage.setItem(OPENED_PANES_KEY, JSON.stringify(next));
  } catch {
    // Without the record the next document leaves the URL alone.
  }
}

/**
 * Before the router reads the URL: when the last document was killed opening
 * its front pane, start without that pane. Each kill closes one more pane, so
 * a WebView reloaded on a pane that keeps killing it always gets out. Returns
 * whether it closed one, for `announceClosedFrontPane` once the app renders.
 */
export function closeFrontPaneKilledWhileOpening(
  snapshot: DesktopSnapshot | undefined,
  now = Date.now()
): boolean {
  const recent = snapshot?.recentEvents;
  if (snapshot?.identity.os !== 'ios' || !recent) return false;
  const killed = killedWhileOpening(recent, now);
  if (!killed) return false;
  const current = window.location.hash.slice(1);
  const front = frontPanePath(current);
  const opened = readOpenedPanes();
  const openedFront =
    front !== undefined &&
    opened?.frontend === recent.currentFrontendInstanceId &&
    opened.paths.includes(front);
  if (!openedFront) return false;
  // Keep the history state: its index orders this entry among the earlier
  // ones, and the router ignores its panes once their count differs.
  window.history.replaceState(
    window.history.state,
    '',
    `#${withoutFrontPane(current)}`
  );
  const span = Telemetry.span('native.webview.front_pane_closed');
  if (killed.route) span.setAttr('navigation.route', killed.route);
  span.setAttr('native.termination.ms_after_open', killed.msBeforeKill);
  span.setAttr(
    'split.pane_count',
    splitPanePaths(splitAppUrl(current).path).length
  );
  span.end();
  return true;
}

/** Tells the person why what they last opened is gone. */
export function announceClosedFrontPane(): void {
  toast.alert(t('mobile.closedAfterRestart'), {
    subtext: t('mobile.closedAfterRestartDetail'),
  });
}
