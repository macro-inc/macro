import '@fontsource-variable/inter';
import GlobalHotkeys from '@app/components/app/GlobalHotkeys';
import { CreateContextProvider } from '@app/features/command/context/create-context';
import {
  createMenuOpen,
  Launcher,
  setCreateMenuOpen,
} from '@app/features/command/Launcher';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import {
  DEFAULT_DARK_THEME,
  DEFAULT_LIGHT_THEME,
} from '@app/features/theme/constants';
import { applyTheme } from '@app/features/theme/utils/themeUtils';
import { analytics } from '@app/lib/analytics/analytics';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider, useFeatureFlag } from '@app/lib/analytics/posthog';
import { setHotkeyRoot } from '@app/signal/hotkeyRoot';
import { enableCarouselCreateMenu } from '@core/constant/featureFlags';
import { UserContextProvider } from '@core/context/user';
import { attachGlobalDOMScope, useHotKeyRoot } from '@core/hotkey/hotkeys';
import { fireAndForget } from '@core/util/fireAndForget';
import { queryClient } from '@queries/client';
import { MutationUndoProvider } from '@queries/undo';
import { storageServiceClient } from '@service-storage/client';
import { Route, Router } from '@solidjs/router';
import { QueryClientProvider } from '@tanstack/solid-query';
import { err } from 'neverthrow';
import type { FeatureFlagsCallback } from 'posthog-js';
import { createSignal, onCleanup, onMount, Suspense } from 'solid-js';
import { render } from 'solid-js/web';

function LauncherFixture() {
  setHotkeyRoot(useHotKeyRoot());
  attachGlobalDOMScope(document.body);
  const carousel = useFeatureFlag(enableCarouselCreateMenu);
  const [markdownCreates, setMarkdownCreates] = createSignal(0);

  // Count attempts at the storage boundary, before auth or network can hide
  // an accidental Document shortcut in this synthetic workspace.
  const createMarkdownDocument = storageServiceClient.createMarkdownDocument;
  storageServiceClient.createMarkdownDocument = async () => {
    setMarkdownCreates((count) => count + 1);
    return err([
      {
        code: 'FORBIDDEN',
        message: 'Document creation disabled in launcher fixture',
      },
    ]);
  };
  onCleanup(() => {
    storageServiceClient.createMarkdownDocument = createMarkdownDocument;
  });

  return (
    <>
      <main
        class="h-screen bg-panel p-6 text-ink"
        data-launcher-fixture={
          carousel().loading ? 'pending' : String(carousel().enabled)
        }
        data-markdown-creates={markdownCreates()}
      >
        Launcher test workspace
      </main>
      <GlobalHotkeys />
      <Suspense fallback={<span data-launcher-fallback />}>
        <Launcher open={createMenuOpen()} onOpenChange={setCreateMenuOpen} />
      </Suspense>
    </>
  );
}

export function mountLauncherFixture(root: HTMLElement) {
  const theme = new URLSearchParams(location.search).get('theme');
  document.documentElement.dataset.touchDevice = 'false';
  applyTheme(theme === 'dark' ? DEFAULT_DARK_THEME : DEFAULT_LIGHT_THEME);

  // Only the SDK's flag delivery is synthetic. The app still owns the
  // PostHog transition, hotkey registration, dialog and layout.
  let enabled: boolean | undefined;
  Object.assign(analytics.posthog, {
    __loaded: true,
    onFeatureFlags(callback: FeatureFlagsCallback) {
      onMount(() => {
        const receiveFlags = async () => {
          const response = await fetch('./launcher-flags');
          enabled = (await response.text()) === 'on';
          const key = enableCarouselCreateMenu.key;
          callback(enabled ? [key] : [], { [key]: enabled });
        };
        fireAndForget(receiveFlags(), 'launcher-fixture-flags');
      });
      return () => {};
    },
    getFeatureFlagResult(key: string) {
      if (key !== enableCarouselCreateMenu.key || enabled === undefined) return;
      return { key, enabled, variant: undefined, payload: undefined };
    },
    isFeatureEnabled(key: string) {
      return key === enableCarouselCreateMenu.key ? enabled : undefined;
    },
  });

  render(
    () => (
      <Router>
        <Route
          path="*"
          component={() => (
            <QueryClientProvider client={queryClient}>
              <UserContextProvider>
                <AnalyticsContextProvider>
                  <PosthogProvider>
                    <MutationUndoProvider>
                      <MobileSettingsProvider>
                        <CreateContextProvider focusedPaneId={() => undefined}>
                          <LauncherFixture />
                        </CreateContextProvider>
                      </MobileSettingsProvider>
                    </MutationUndoProvider>
                  </PosthogProvider>
                </AnalyticsContextProvider>
              </UserContextProvider>
            </QueryClientProvider>
          )}
        />
      </Router>
    ),
    root
  );
}
