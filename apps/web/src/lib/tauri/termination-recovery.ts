import { t } from '@app/lib/i18n';
import { splitPanePaths } from '@app/lib/split-router';
import { LAYOUT_SEARCH_KEY } from '@app/lib/split-router/routes/layout-param';
import type { DesktopSnapshot } from '@app/observability/desktop';
import type { EventSnapshot } from '@app/observability/generated/native-diagnostics';
import { toast } from '@core/component/Toast/Toast';
import { Telemetry } from '@macro-inc/observability';
import { match } from 'ts-pattern';

/**
 * A WebContent kill this soon after a pane opened, with the app in front, is
 * taken to be that pane's doing: it is what had just started loading.
 */
export const KILLED_OPENING_WINDOW_MS = 60_000;

export type KilledOpening = {
  /** The route the document last navigated to, or null when it died loading the URL it started on. */
  route: string | null;
  msBeforeKill: number;
};

/**
 * Whether the document this one replaces was killed while the app was in
 * front, within a minute of opening what it last opened. iOS reloads the
 * WebView on the same URL after a kill, so without this a pane that runs
 * WebContent out of memory reopens and kills it again, over and over, and
 * nothing the person taps (Back included) lasts long enough to take effect.
 */
export function killedWhileOpening(
  recent: EventSnapshot
): KilledOpening | undefined {
  // Read before this document records its own start, so still the old one.
  const previous = recent.currentFrontendInstanceId;
  if (!previous) return;
  const events = recent.events
    .filter((entry) => entry.frontendInstanceId === previous)
    .sort((a, b) => a.sequence - b.sequence);
  let visible = true;
  let opened: { at: number; route: string | null } | undefined;
  for (const { event, timestampMs } of events) {
    const killed = match(event)
      .with({ kind: 'started' }, () => {
        opened = { at: timestampMs, route: null };
        visible = true;
        return false;
      })
      .with({ kind: 'navigated' }, ({ route }) => {
        opened = { at: timestampMs, route };
        return false;
      })
      .with({ kind: 'visibility' }, (change) => {
        visible = change.visible;
        return false;
      })
      .with({ kind: 'background' }, () => {
        visible = false;
        return false;
      })
      .with({ kind: 'foreground' }, () => {
        visible = true;
        return false;
      })
      .with({ kind: 'web_content_terminated' }, () => true)
      .otherwise(() => false);
    if (!killed) continue;
    if (!visible || !opened) return;
    const msBeforeKill = timestampMs - opened.at;
    if (msBeforeKill < 0 || msBeforeKill > KILLED_OPENING_WINDOW_MS) return;
    return { route: opened.route, msBeforeKill };
  }
  return undefined;
}

/**
 * The app URL (`/a/~/b?s1.x.y=1`, the hash router's path) without its front
 * pane, the one a phone's Back would close, or undefined when it shows only one.
 */
export function withoutFrontPane(appUrl: string): string | undefined {
  const queryAt = appUrl.indexOf('?');
  const path = queryAt === -1 ? appUrl : appUrl.slice(0, queryAt);
  const search = queryAt === -1 ? '' : appUrl.slice(queryAt + 1);
  const panes = splitPanePaths(path);
  if (panes.length < 2) return;
  const front = panes.length - 1;
  const kept = panes.slice(0, front).map((segments) => segments.join('/'));
  const query = new URLSearchParams();
  for (const [key, value] of new URLSearchParams(search)) {
    if (key === LAYOUT_SEARCH_KEY || key.startsWith(`s${front}.`)) continue;
    query.append(key, value);
  }
  const rest = query.toString();
  return `/${kept.join('/~/')}${rest ? `?${rest}` : ''}`;
}

/**
 * Before the router reads the URL: when the last document was killed opening
 * its front pane, start without that pane. Each kill closes one more pane, so
 * a WebView reloaded on a pane that keeps killing it always gets out. Returns
 * whether it closed one, for `announceClosedFrontPane` once the app renders.
 */
export function closeFrontPaneKilledWhileOpening(
  snapshot: DesktopSnapshot | undefined
): boolean {
  if (snapshot?.identity.os !== 'ios' || !snapshot.recentEvents) return false;
  const killed = killedWhileOpening(snapshot.recentEvents);
  if (!killed) return false;
  const current = window.location.hash.slice(1);
  const next = withoutFrontPane(current);
  if (!next) return false;
  // A fresh entry: the history state names the panes the URL had.
  window.history.replaceState(null, '', `#${next}`);
  const span = Telemetry.span('native.webview.front_pane_closed');
  if (killed.route) span.setAttr('navigation.route', killed.route);
  span.setAttr('native.termination.ms_after_open', killed.msBeforeKill);
  span.setAttr(
    'split.pane_count',
    splitPanePaths(current.split('?')[0] ?? '').length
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
