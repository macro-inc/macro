import { ViewSwitcherContext } from '@app/components/view-shell';
import Banner from '@app/features/auth/banner/Banner';
import { CalendarPermissionPrompt } from '@app/features/auth/CalendarPermissionPrompt';
import { GithubReauthenticationPrompt } from '@app/features/auth/GithubReauthenticationPrompt';
import { GmailReauthenticationPrompt } from '@app/features/auth/GmailReauthenticationPrompt';
import { CalendarTimeZonePrompt } from '@app/features/calendar-time-zone/views/time-zone-prompt';
import { CommandMenu } from '@app/features/command';
import { FavoritesCommands } from '@app/features/command/FavoritesCommands';
import {
  createMenuOpen,
  Launcher,
  setCreateMenuOpen,
} from '@app/features/command/Launcher';
import { SearchState } from '@app/features/command/mobile/mobileSearchState';
import {
  companyCreation,
  contactCreation,
} from '@app/features/crm/creation-adapter';
import { recordMerge } from '@app/features/crm/crm-merge';
import { DevStatusBar } from '@app/features/devtools/DevStatusBar';
import { GlobalBulkEditEntityModal } from '@app/features/entity/bulk-edit/BulkEditEntityModal';
import {
  AddInboxFlow,
  isAddInboxFlowRunning,
} from '@app/features/inbox/AddInboxFlow';
import { MacroMcpSetupModal } from '@app/features/integrations/mcp-setup/MacroMcpSetupModal';
import { AiUsageLimitDialog } from '@app/features/paywall/AiUsageLimitDialog';
import { observeAiUsageLimitMutations } from '@app/features/paywall/ai-usage-limit-handling';
import { observeRoutineLimitMutations } from '@app/features/paywall/routine-limit-handling';
import { MobileSettingsProvider } from '@app/features/settings/context/mobile-settings';
import { NativeShareSheet } from '@app/features/sharing/native-share-sheet/NativeShareSheet';
import { StatusBanner } from '@app/features/system-status/components/StatusBanner';
import { useBannerStatus } from '@app/features/system-status/primitives/use-banner-status';
import { ShowFeatureFlag } from '@app/lib/analytics/posthog';
import { mountGlobalFocusListener } from '@app/signal/focus';
import { CreateChannelModal } from '@channel/CreateChannelModal';
import { GoToHotkeys } from '@components/app/app-sidebar/sidebar';
import { registerMailtoComposerHandler } from '@components/app/mailtoComposerHandler';
import { SidebarRail } from '@components/app/sidebar-next/sidebar-rail';
import { SidebarPrefsProvider } from '@components/app/sidebar-next/use-sidebar-prefs';
import { ViewSwitcher } from '@components/app/sidebar-next/view-switcher';
import {
  isSidebarVisible,
  SidebarVisibilityContext,
} from '@components/app/sidebarVisibility';
import { useIsAuthenticated } from '@core/auth';
import { UserCardDrawer } from '@core/component/UserCardDrawer';
import { useAiUsageLimitState } from '@core/constant/AiUsageLimitState';
import {
  enableCalendarTimeZoneSetting,
  enableTimeTracking,
  enableWhatsappLinked,
} from '@core/constant/featureFlags';
import { usePaywallState } from '@core/constant/PaywallState';
import { attachGlobalDOMScope } from '@core/hotkey/hotkeys';
import { isMobile } from '@core/mobile/isMobile';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { useNativeNavigationEdge } from '@core/mobile/nativeNavigationEdge';
import { virtualKeyboardVisible } from '@core/mobile/virtualKeyboard';
import { hasLoginCookie, updateCookie } from '@core/util/cookies';
import { lazy } from '@core/util/lazy';
import { lazyNamed } from '@core/util/lazyNamed';
import {
  hasOverlayTitleBar as detectOverlayTitleBar,
  isDesktopPlatform,
} from '@core/util/platform';
import { useDesktopZoom } from '@macro/tauri/zoom';
import { BrowserNotificationModal } from '@notifications';
import { queryClient } from '@queries/client';
import { useLocation } from '@solidjs/router';
import { cn } from '@ui';
import {
  createEffect,
  createMemo,
  onCleanup,
  onMount,
  type ParentProps,
  Show,
  Suspense,
} from 'solid-js';
import { BundleUpdateProgressBar } from './BundleUpdateProgressBar';
import { DesktopTitleBar } from './DesktopTitleBar';
import { useFirstRunSetup } from './FirstRunSetup';
import GlobalShortcuts from './GlobalHotkeys';
import { ItemDndProvider } from './ItemDragAndDrop';
import { FloatRegion } from './mobile/float-regions/FloatRegion';
import { FloatRegionHost } from './mobile/float-regions/FloatRegionHost';
import { MobileDockRow } from './mobile/MobileDockRow';
import { installRowPress } from './mobile/rowPress';
import { SwipeDownDismissKeyboard } from './mobile/SwipeDownDismissKeyboard';
import { SessionExpiredRedirect } from './SessionExpiredRedirect';
import { useCloseTabShortcut } from './tab-layout/close-tab-shortcut';
import { DesktopTabRow } from './tab-layout/DesktopTabStrip';
import { useAppSquishHandlers } from './useAppSquishHandlers';

const StarterDatabase = lazy(async () => {
  const module = await import(
    '../../features/block-database/views/starter-database'
  );
  return { default: module.StarterDatabase };
});

// Modals and mobile-only surfaces stay out of the entry chunk; each one
// renders inside a Suspense boundary and loads when it first mounts.
const Paywall = lazyNamed(
  () => import('@app/features/paywall/Paywall'),
  'Paywall'
);
const WhatsAppHistoryImportPrompt = lazyNamed(
  () =>
    import('@app/features/whatsapp-linked/components/history-import-prompt'),
  'WhatsAppHistoryImportPrompt'
);
const MacrodPairingApprover = lazyNamed(
  () => import('@macro/tauri/MacrodPairingApprover'),
  'MacrodPairingApprover'
);
const PropertyEditorModal = lazyNamed(
  () => import('@app/features/property/editor/PropertyEditorModal'),
  'PropertyEditorModal'
);
const MobileSettings = lazyNamed(
  () => import('@app/features/settings/MobileSettings'),
  'MobileSettings'
);
// The CRM create dialogs pull in the database views and table model.
const CreateCompanyModal = lazyNamed(
  () => import('@app/features/crm/crm-create'),
  'CreateCompanyModal'
);
const CreateContactModal = lazyNamed(
  () => import('@app/features/crm/crm-create'),
  'CreateContactModal'
);
const CrmMergeModal = lazyNamed(
  () => import('@app/features/crm/crm-merge-dialog'),
  'CrmMergeModal'
);
// Staff devtools: the gate, the window and its tabs load apart from the app.
const DevtoolsRoot = lazy(
  () => import('@app/features/devtools/components/DevtoolsRoot')
);

/** True from the first time `opened` is, so a dialog loads on first open and can animate closed. */
function hasOpened(opened: () => boolean) {
  return createMemo((seen: boolean) => seen || opened(), false);
}

/**
 * The frame every page renders in: the macOS title bar, dialogs that can open
 * anywhere (the paywall reads mobile settings), and the page itself. App chrome lives in `AppChrome`, inside the
 * routes that show it.
 */
export function RootFrame(props: ParentProps) {
  const hasOverlayTitleBar = detectOverlayTitleBar();
  const { paywallOpen, showPaywall } = usePaywallState();
  const { usageLimitOpen } = useAiUsageLimitState();
  const location = useLocation();

  onCleanup(observeAiUsageLimitMutations(queryClient));
  onCleanup(observeRoutineLimitMutations(queryClient));

  useAppSquishHandlers();
  // Here rather than in GlobalShortcuts so zoom also works on the pages that
  // render without app chrome (login, booking, meetings).
  useDesktopZoom();
  useCloseTabShortcut();

  // save last_path to cookie
  createEffect(() => {
    const path = location.pathname;
    const currentDate = new Date();
    const oneYearFromNow = new Date(
      currentDate.setFullYear(currentDate.getFullYear() + 1)
    );
    const ONE_YEAR_IN_SECONDS = 31536000;
    updateCookie('last_path', path, {
      maxAge: ONE_YEAR_IN_SECONDS,
      expires: oneYearFromNow,
      path: '/',
      sameSite: 'Lax',
    });
  });

  onMount(() => {
    onCleanup(installRowPress());
    if (sessionStorage.getItem('showUpgradeModal') === 'true') {
      showPaywall();
      sessionStorage.removeItem('showUpgradeModal');
    }
  });

  mountGlobalFocusListener();

  attachGlobalDOMScope(document.body);

  return (
    <MobileSettingsProvider>
      <div
        class={cn(
          'relative flex flex-col justify-between not-touch:bg-page touch:bg-panel w-dvw h-[calc(var(--dvh,1dvh)*100)] pl-(--safe-left) pr-(--safe-right)',
          hasOverlayTitleBar && 'pt-[40px]'
        )}
      >
        <Show when={hasOverlayTitleBar}>
          <DesktopTitleBar />
        </Show>
        <DesktopTabRow />
        <BundleUpdateProgressBar />
        <Show when={paywallOpen()}>
          <Suspense fallback={null}>
            <Paywall />
          </Suspense>
        </Show>
        <Show when={usageLimitOpen()}>
          <AiUsageLimitDialog />
        </Show>
        <div class="min-h-0 flex-1 flex flex-col">
          {/* Route loading must not detach the frame. Routes draw their own
                loading state, so the frame adds none. */}
          <Suspense fallback={null}>{props.children}</Suspense>
        </div>
        <SwipeDownDismissKeyboard />
        <DevStatusBar />
        <Suspense fallback={null}>
          <DevtoolsRoot />
        </Suspense>
      </div>
    </MobileSettingsProvider>
  );
}

/** A page's content area: the space the app chrome or a full-screen shell leaves. */
export function PageContent(props: ParentProps) {
  return (
    <div class="flex-1 w-full min-h-0 font-sans text-ink caret-current">
      {props.children}
    </div>
  );
}

/**
 * The app's chrome — rail, hotkeys, command menu, launcher, global modals,
 * and the mobile dock — around a page. Route shells supply the providers and
 * content; auth, booking, and meeting pages render without this chrome.
 */
const MobileCallIsland = lazyNamed(
  () => import('../../features/channel/Call/views/MobileCallIsland'),
  'MobileCallIsland'
);
const RunningTimerBanner = lazyNamed(
  () => import('../../features/time-tracking/running-timer-indicator'),
  'RunningTimerBanner'
);

export function AppChrome(props: ParentProps) {
  const isAuthenticated = useIsAuthenticated();
  const navigationEdge = useNativeNavigationEdge();
  const dockEdge = (): 'left' | 'right' | 'bottom' =>
    SearchState.isOpen() ? 'bottom' : navigationEdge();
  const navigationInset = (side: 'left' | 'right') =>
    isTouchDevice() && isAuthenticated() && dockEdge() === side
      ? 'var(--native-navigation-content-inset, calc(var(--mobile-chrome-button-size) + 2 * var(--mobile-chrome-gutter)))'
      : '0px';
  // A login cookie shows the rail while sign-in is confirmed; a stale one
  // goes through SessionExpiredRedirect instead of leaving the app blank.
  const sidebarVisible = () =>
    !isTouchDevice() &&
    (isAuthenticated() === true ||
      (isAuthenticated() === undefined && hasLoginCookie()));

  // Route mailto: links (via openExternalUrl) to the in-app email composer.
  registerMailtoComposerHandler();
  useFirstRunSetup();
  const { status: systemStatus, dismiss: dismissSystemStatus } =
    useBannerStatus();

  const companyDialogUsed = hasOpened(companyCreation.open);
  const contactDialogUsed = hasOpened(
    () => contactCreation.target() !== undefined
  );
  const mergeDialogUsed = hasOpened(recordMerge.open);

  return (
    <SidebarVisibilityContext.Provider value={sidebarVisible}>
      <Show when={isAuthenticated() === true}>
        <Suspense fallback={null}>
          <StarterDatabase />
        </Suspense>
      </Show>
      <Suspense fallback={null}>
        <Show when={isAuthenticated()}>
          <BrowserNotificationModal />
          <GithubReauthenticationPrompt />
          <GmailReauthenticationPrompt />
          <CalendarPermissionPrompt />
          <ShowFeatureFlag flag={enableCalendarTimeZoneSetting}>
            <CalendarTimeZonePrompt />
          </ShowFeatureFlag>
          <ShowFeatureFlag flag={enableWhatsappLinked}>
            <Suspense fallback={null}>
              <WhatsAppHistoryImportPrompt />
            </Suspense>
          </ShowFeatureFlag>
          <GlobalShortcuts />
          <Show when={!isTouchDevice()}>
            <GoToHotkeys />
            <Suspense fallback={null}>
              <FavoritesCommands />
              <CommandMenu />
            </Suspense>
          </Show>
          <Suspense fallback={null}>
            <PropertyEditorModal />
          </Suspense>
          <GlobalBulkEditEntityModal />
          <Show when={isDesktopPlatform()}>
            <MacrodPairingApprover />
          </Show>
          <NativeShareSheet />
          <MacroMcpSetupModal />
          <CreateChannelModal />
          <Show when={companyDialogUsed()}>
            <Suspense fallback={null}>
              <CreateCompanyModal />
            </Suspense>
          </Show>
          <Show when={contactDialogUsed()}>
            <Suspense fallback={null}>
              <CreateContactModal />
            </Suspense>
          </Show>
          <Show when={mergeDialogUsed()}>
            <Suspense fallback={null}>
              <CrmMergeModal />
            </Suspense>
          </Show>
          <Show when={isAddInboxFlowRunning()}>
            <AddInboxFlow />
          </Show>
        </Show>
        <Show when={isAuthenticated() === false}>
          <Show when={hasLoginCookie()} fallback={<Banner />}>
            <SessionExpiredRedirect />
          </Show>
        </Show>
      </Suspense>
      <Show when={systemStatus()}>
        {(status) => (
          <StatusBanner {...status()} onDismiss={dismissSystemStatus} />
        )}
      </Show>
      {/* The banner already sits below the status bar on touch devices. */}
      <div
        class="min-h-0 flex-1 flex"
        style={{
          'padding-left': navigationInset('left'),
          'padding-right': navigationInset('right'),
        }}
        classList={{ 'touch:[--safe-top:0px]': systemStatus() !== undefined }}
      >
        <ItemDndProvider>
          {/* The rail and each view's switcher share the rail preferences. */}
          <SidebarPrefsProvider>
            <ViewSwitcherContext.Provider value={ViewSwitcher}>
              <Show when={isSidebarVisible()}>
                <SidebarRail />
              </Show>
              <PageContent>
                {/* Route loading must not detach the chrome or mobile
                    navigation; the route draws its own loading state. */}
                <Suspense fallback={null}>{props.children}</Suspense>
              </PageContent>
            </ViewSwitcherContext.Provider>
          </SidebarPrefsProvider>
        </ItemDndProvider>
      </div>
      <Show when={isTouchDevice() && isAuthenticated()}>
        <FloatRegionHost navigationEdge={dockEdge()} />
        <Suspense fallback={null}>
          <MobileCallIsland />
        </Suspense>
        <ShowFeatureFlag flag={enableTimeTracking}>
          <Suspense fallback={null}>
            <RunningTimerBanner />
          </Suspense>
        </ShowFeatureFlag>
        <Suspense fallback={null}>
          <UserCardDrawer />
        </Suspense>
        <Show when={isMobile()}>
          <Suspense fallback={null}>
            <MobileSettings />
          </Suspense>
        </Show>
        {/* Search owns its filters at the top; suppress background composers. */}
        <FloatRegion
          region="accessory"
          priority={100}
          active={SearchState.isOpen}
        />
        <FloatRegion
          region="dock"
          active={() => !virtualKeyboardVisible() || SearchState.isOpen()}
        >
          <MobileDockRow vertical={dockEdge() !== 'bottom'} />
        </FloatRegion>
      </Show>
      <Suspense fallback={null}>
        <Show when={isAuthenticated()}>
          <Launcher open={createMenuOpen()} onOpenChange={setCreateMenuOpen} />
        </Show>
      </Suspense>
    </SidebarVisibilityContext.Provider>
  );
}
