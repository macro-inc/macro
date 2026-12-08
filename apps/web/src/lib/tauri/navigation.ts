import { handleGithubLinkCallback } from '@core/auth/authorize-github';
import { isRepeatedInboxLinkCallback } from '@core/email-link/return-layout';
import { handlePipedreamCallback } from '@core/pipedream/connect-callback';
import { fireAndForget } from '@core/util/fireAndForget';
import { getNativeMobilePlatform } from '@core/util/platform';
import { setPostLoginRedirect } from '@core/util/postLoginRedirect';
import { Telemetry } from '@macro-inc/observability';
import { triggerNotificationNavigation } from '@notifications/notification-navigation-intent';
import { useNavigate } from '@solidjs/router';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { createEffect, onCleanup } from 'solid-js';
import { type NavigateEvent, releaseHeldNavigation } from './held-navigation';
import { registerMacroLinkInterceptor } from './macroLinkInterceptor';

/// this must be used as a child of router
export function useTauriNavigationEffect() {
  const navigate = useNavigate();

  createEffect(() => {
    // Send side of the same `navigate` bridge as the listener below: route
    // Macro `/app` links opened via `openExternalUrl` in-app instead of the
    // system browser.
    const unregisterInterceptor = registerMacroLinkInterceptor();

    const handleNavigate = (payload: NavigateEvent) => {
      if (handlePipedreamCallback(payload.path, payload.query)) return;
      if (handleGithubLinkCallback(payload.path)) return;
      // A second click on the browser page's Return to Macro only brings the
      // app forward; running the callback again would report a false failure.
      if (isRepeatedInboxLinkCallback(payload.path, payload.query)) return;
      if (payload.path === '/notification') {
        const notificationId = new URLSearchParams(payload.query).get(
          'notificationId'
        );
        if (notificationId) {
          const span = Telemetry.span('notification.activate');
          try {
            span.setAttr('notification.id', notificationId);
            span.run(() => triggerNotificationNavigation(notificationId));
          } finally {
            span.end();
          }
        }
        return;
      }
      const query = payload.query ? `?${payload.query}` : '';
      const fragment = payload.fragment ? `#${payload.fragment}` : '';
      const path = `${payload.path}${query}${fragment}`;
      if (
        getNativeMobilePlatform() === 'android' &&
        payload.path !== '/login'
      ) {
        // Route through the session gate. During cold start the login marker
        // can precede the user-info query and is not proof of authentication.
        if (payload.path === '/') {
          navigate(path);
        } else {
          setPostLoginRedirect(path);
          navigate('/');
        }
      } else {
        navigate(path);
      }
    };

    let receivedLive = false;
    let disposed = false;
    const unlisten = listen<NavigateEvent>('navigate', (ev) => {
      receivedLive = true;
      handleNavigate(ev.payload);
    });
    const deliverMissedLinks = async () => {
      // A page that held boot while hidden kept the links opened meanwhile;
      // native sent them straight away, before this listener existed. A link
      // this listener already received is newer, or the same one.
      const held = await releaseHeldNavigation();
      if (held && !receivedLive && !disposed) handleNavigate(held);
      // On a cold open, the deep-link handler emits `navigate` during
      // startup, before this listener exists, and the event is lost — pull
      // the launch deep link now that we can receive it.
      await invoke('flush_launch_deep_link').catch((e) => {
        console.error('failed to flush launch deep link', e);
      });
    };
    unlisten.then(
      () => fireAndForget(deliverMissedLinks(), 'tauri-navigation'),
      (error) => Telemetry.error(error, { surface: 'tauri-navigation' })
    );

    return onCleanup(() => {
      disposed = true;
      unregisterInterceptor();
      // A failed listen() was already reported above.
      fireAndForget(
        unlisten.then(
          (fn) => fn(),
          () => {}
        ),
        'tauri-navigation'
      );
    });
  });
}
