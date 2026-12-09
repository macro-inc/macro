import { getActiveMeetingPath, getMeetingPath } from '@channel/Call/call-link';
import { useLocation, useNavigate } from '@solidjs/router';
import { createMemo, Match, Show, Suspense, Switch } from 'solid-js';
import { MeetingSkeleton } from './components/meeting-skeleton';
import { parseMeetingRoute } from './core/meeting-navigation';
import { MeetingRouteContent } from './meeting-route';
import { NewMeetingRoute } from './new-meeting-route';
import { createMeetingNavigation } from './primitives/meeting-navigation';

/** One matched route keeps media/session ownership alive as its phase changes. */
export function MeetingRouter() {
  const location = useLocation();
  const navigate = useNavigate();
  const navigation = createMeetingNavigation({
    target: createMemo(() => parseMeetingRoute(location.pathname)),
    replace: (target) =>
      navigate(
        target.kind === 'active'
          ? getActiveMeetingPath(target.shareToken)
          : getMeetingPath(target.shareToken),
        { replace: true }
      ),
    returnToApp: (path) => navigate(path, { replace: true }),
  });
  return (
    <Suspense fallback={<MeetingSkeleton class="h-dvh bg-surface" />}>
      <Show when={navigation.entry()} keyed>
        {(entry) => (
          <Switch>
            <Match when={entry.kind === 'new'}>
              <NewMeetingRoute
                onLeave={(path) => navigation.leave(entry, path)}
                onCallStateChange={(connected, shareToken) =>
                  navigation.setCallState(entry, connected, shareToken)
                }
              />
            </Match>
            <Match when={entry.kind === 'existing' ? entry : undefined}>
              {(existing) => (
                <MeetingRouteContent
                  onLeave={(path) => navigation.leave(entry, path)}
                  shareToken={existing().shareToken}
                  onCallStateChange={(connected) =>
                    navigation.setCallState(
                      entry,
                      connected,
                      existing().shareToken
                    )
                  }
                />
              )}
            </Match>
            <Match when={entry.kind === 'unavailable'}>
              <div class="p-6 text-ink-muted">This call is unavailable</div>
            </Match>
          </Switch>
        )}
      </Show>
    </Suspense>
  );
}
