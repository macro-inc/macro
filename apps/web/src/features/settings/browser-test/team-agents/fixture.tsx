import '@fontsource-variable/inter';
import '../../../../index.css';
import { AgentCreatorView } from '@app/features/agent-creator/agent-creator-view';
import { isAgentDraftId } from '@app/features/agent-creator/primitives/agent-drafts';
import { parseAgentDmRoute } from '@app/features/agents-view/core/route';
import { TeammateSidebarFrame } from '@app/features/teammate-sidebar/views/teammate-sidebar';
import { analytics } from '@app/lib/analytics/analytics';
import { AnalyticsContextProvider } from '@app/lib/analytics/analytics-context';
import { PosthogProvider } from '@app/lib/analytics/posthog';
import { setGlobalSplitManager } from '@app/signal/splitLayout';
import { FloatRegion } from '@components/app/mobile/float-regions/FloatRegion';
import { FloatRegionHost } from '@components/app/mobile/float-regions/FloatRegionHost';
import { HeaderIsland } from '@components/app/split-layout/components/HeaderIsland';
import {
  SplitHeaderLeft,
  SplitHeaderRight,
} from '@components/app/split-layout/components/SplitHeader';
import type { SplitPanelContextType } from '@components/app/split-layout/context';
import { SplitPanelContext } from '@components/app/split-layout/context';
import type {
  SplitContent,
  SplitManager,
} from '@components/app/split-layout/layoutManager';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { EmailLinksContextProvider } from '@core/context/emailLinks';
import { UserContextProvider } from '@core/context/user';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { teamKeys } from '@queries/team/keys';
import type { Team } from '@service-auth/generated/schemas/team';
import type { ComputerSetupMetadata } from '@service-notification/generated/schemas';
import { QueryClientProvider } from '@tanstack/solid-query';
import { Dropdown, ImperativeDialogHost } from '@ui';
import { Layer } from '@ui/components/Layer';
import { createSignal, Match, Show, Switch } from 'solid-js';
import { render } from 'solid-js/web';
import { macroDarkTheme } from '../../../theme/themes/macro-dark';
import { macroLightTheme } from '../../../theme/themes/macro-light';
import { themeCssVars } from '../../../theme/utils/themeCssVars';
import { CloneBrainMenuItem } from '../../components/clone-brain-item';
import { SettingsPage, SettingsSheetContext } from '../../primitives';
import { TeamGeneral } from '../../TeamGeneral';
import { TeamMembers } from '../../TeamMembers';
import { CrmMemberAccessSection } from '../../views/crm-member-access';
import {
  RemovedTeamAgentGate,
  TeamAgentSetupPanel,
  TeamAgentStatusBanner,
  TeamAgentStatusChip,
  useCloneBrainAgent,
} from '../../views/team-agent-dm-status';

/**
 * The DM's ⋯ as the channel top bar's ChannelTitleMenu offers it to a team
 * admin: the same gate and item, without the channel's entity actions.
 */
function DmMenu(props: { userId: string }) {
  const agent = useCloneBrainAgent(() => props.userId);
  return (
    <Show when={agent()}>
      {(current) => (
        <Dropdown placement="bottom-end">
          <Dropdown.Trigger
            variant="ghost"
            size="icon-sm"
            aria-label="Channel actions"
          >
            <DotsThreeIcon class="size-4" />
          </Dropdown.Trigger>
          <Dropdown.Content class="min-w-56">
            <CloneBrainMenuItem agent={current()} />
          </Dropdown.Content>
        </Dropdown>
      )}
    </Show>
  );
}

// `?dark` renders the page in the dark theme.
const dark = new URLSearchParams(window.location.search).has('dark');
for (const [key, token] of Object.entries(
  themeCssVars(dark ? macroDarkTheme : macroLightTheme)
))
  document.documentElement.style.setProperty(key, token);
document.documentElement.style.colorScheme = dark ? 'dark' : 'light';
document.documentElement.dataset.themeLight = String(!dark);
// The fixture uses the same touch variant switch as the app entry point.
document.documentElement.dataset.touchDevice = String(isTouchDevice());

// Boot the SDK with a local-only flag answer; the production reader still decides visibility.
analytics.posthog.init('local-browser-fixture', {
  api_host: location.origin,
  persistence: 'memory',
  advanced_disable_flags: true,
  capture_pageview: false,
  autocapture: false,
  disable_session_recording: true,
  bootstrap: {
    featureFlags: {
      'enable-crm-member-access-changes':
        new URLSearchParams(location.search).get('crmAccessChanges') !== 'off',
      'fixture-flags-loaded': true,
    },
  },
});

const team: Team = {
  id: 'team-1',
  name: 'Northwind',
  slug: 'northwind',
  owner_id: 'macro|maya@example.com',
  allow_non_admin_invites: true,
  crm_enabled: false,
  enterprise: false,
};

// The viewer comes from the page's URL (`?viewer=macro|sam@example.com`), an
// owner by default. The roster, invites and agents come from the spec's
// scripted auth service, so a refetch after an invite reads its new state.
const viewer =
  new URLSearchParams(window.location.search).get('viewer') ?? team.owner_id;
queryClient.setQueryData(authKeys.userInfo.queryKey, {
  id: viewer,
  email: viewer.replace('macro|', ''),
  authenticated: true,
});
queryClient.setQueryData(teamKeys.invites(team.id).queryKey, { invites: [] });

declare global {
  interface Window {
    teamAgentsFixture: {
      /** Where the app navigated: a DM, or Settings → Members. */
      opened: SplitContent[];
      /** A computer setup notification arriving from the realtime feed. */
      notify: (content: ComputerSetupMetadata) => Promise<void>;
      /**
       * Shows the DM with `userId`: its header chip and composer banner, and
       * with `empty`, the setup panel an empty DM shows in their place.
       */
      openDm: (userId: string, empty?: boolean) => void;
      /** Back to Settings → Members, as after Billing. */
      showMembers: () => void;
      /**
       * Switches between Members, Team › General and CRM settings' Who can
       * use CRM, keeping the cache.
       */
      showPage: (page: Page) => void;
    };
  }
}

type Dm = { userId: string; empty: boolean };
type Page = 'members' | 'general' | 'crm';
const [dmWith, setDmWith] = createSignal<Dm>();
const [creatorOpen, setCreatorOpen] = createSignal<string>();
// `?crm` opens on CRM settings' Who can use CRM, which shares Members' team
// reads; `?general` on Team › General. `?width=<px>` sizes the page like a
// split pane, or a phone's Settings sheet on touch.
const search = new URLSearchParams(window.location.search);
const [shownPage, setShownPage] = createSignal<Page>(
  search.has('crm') ? 'crm' : search.has('general') ? 'general' : 'members'
);
const paneWidth = search.get('width');

// Navigation is recorded, not performed: this page is Members alone.
window.teamAgentsFixture = {
  opened: [],
  notify: async (content) => {
    const { handleNotificationUpdate } = await import(
      '../../../notifications/use-notification-updates'
    );
    handleNotificationUpdate({
      id: `setup-${content.computerId}-${content.outcome.kind}`,
      entity_id: 'team-1',
      entity_type: 'team',
      created_at: new Date().toISOString(),
      updated_at: new Date().toISOString(),
      state: 'unseen',
      sent: true,
      notification_event_type: 'computer_setup',
      notification_metadata: { tag: 'computer_setup', content },
    });
  },
  openDm: (userId, empty = false) => {
    setCreatorOpen(undefined);
    setDmWith({ userId, empty });
  },
  showMembers: () => {
    setCreatorOpen(undefined);
    setDmWith(undefined);
  },
  showPage: setShownPage,
};
// Navigation is recorded; the creator and a new agent's DM are shown, as the
// app shows them in the pane Invite Agent was pressed in.
setGlobalSplitManager({
  activeSplitId: () => undefined,
  openWithSplit(content: SplitContent) {
    window.teamAgentsFixture.opened.push(content);
    // Invite Agent opens the creator in the Agents view.
    const draftId =
      content.type === 'component'
        ? parseAgentDmRoute(content.id)?.channelId
        : undefined;
    if (draftId && isAgentDraftId(draftId)) {
      setDmWith(undefined);
      setCreatorOpen(draftId);
    }
    if (content.type === 'channel' && content.id.startsWith('dm-'))
      window.teamAgentsFixture.openDm(content.id.slice('dm-'.length), true);
    return { status: 'unavailable' };
  },
} as SplitManager);

// The one pane the creator and the DM render in, with a header bar for a
// mobile view's header.
const [headerLeft, setHeaderLeft] = createSignal<HTMLDivElement>();
const [headerRight, setHeaderRight] = createSignal<HTMLDivElement>();
const [displayName, setDisplayName] = createSignal('');
const panel = {
  handle: {
    id: 'fixture-split',
    content: () => ({ type: 'component', id: 'settings' }),
    displayName,
    setDisplayName,
    isFirst: () => true,
    isPopover: () => false,
  },
  isPanelActive: () => true,
  mobileHeaderOwner: createSignal<symbol>(),
  titleFileMenuTrigger: () => undefined,
  get layoutRefs() {
    return { headerLeft: headerLeft(), headerRight: headerRight() };
  },
} as unknown as SplitPanelContextType;

/** The parts of a DM that say whether its agent teammate is running. */
function DirectMessage(props: { userId: string; empty: boolean }) {
  return (
    <section
      aria-label="Direct message"
      class="mx-auto mt-6 flex max-w-3xl flex-col rounded-xl border border-edge-muted bg-page"
    >
      <header class="flex h-12 items-center gap-2 border-b border-edge-muted px-4">
        <span class="min-w-0 flex-1 truncate text-sm font-medium text-ink">
          Ada
        </span>
        <TeamAgentStatusChip userId={props.userId} />
        <DmMenu userId={props.userId} />
      </header>
      <Show when={props.empty} fallback={<div class="h-40" />}>
        <div class="flex min-h-96 flex-col">
          <TeamAgentSetupPanel userId={props.userId} />
        </div>
      </Show>
      <div class="px-4 pb-4">
        <TeamAgentStatusBanner userId={props.userId} setupShown={props.empty} />
        <div class="flex justify-center">
          <RemovedTeamAgentGate userId={props.userId}>
            <div
              data-dm-composer=""
              class="macro-message-width mx-auto rounded-2xl border border-edge-muted px-3 py-2.5 text-sm text-ink-muted"
            >
              Message Ada
            </div>
          </RemovedTeamAgentGate>
        </div>
      </div>
    </section>
  );
}

/** Members, or the DM an added agent opened into. */
function Members() {
  return (
    <Show
      when={dmWith()}
      fallback={
        <div
          class={paneWidth ? 'h-dvh' : 'mx-auto max-w-3xl'}
          style={paneWidth ? { width: `${paneWidth}px` } : undefined}
        >
          <Switch fallback={<TeamMembers team={team} />}>
            <Match when={shownPage() === 'crm'}>
              <SettingsPage title="CRM">
                <CrmMemberAccessSection />
              </SettingsPage>
            </Match>
            <Match when={shownPage() === 'general'}>
              {/* On a phone, Settings pages show in the Settings sheet. */}
              <SettingsSheetContext.Provider value={isTouchDevice()}>
                <TeamGeneral team={team} />
              </SettingsSheetContext.Provider>
            </Match>
          </Switch>
        </div>
      }
    >
      {(dm) => <DirectMessage userId={dm().userId} empty={dm().empty} />}
    </Show>
  );
}

const root = document.getElementById('root');
if (root)
  render(
    () => (
      <QueryClientProvider client={queryClient}>
        <AnalyticsContextProvider>
          <PosthogProvider>
            <UserContextProvider>
              <EmailLinksContextProvider>
                <Layer>
                  <SplitPanelContext.Provider value={panel}>
                    <div
                      class="flex h-12 items-center justify-between gap-2 px-2"
                      classList={{ 'not-touch:hidden': !creatorOpen() }}
                    >
                      <div
                        ref={setHeaderLeft}
                        class="flex min-w-0 items-center gap-2"
                      />
                      <div
                        ref={setHeaderRight}
                        class="flex items-center gap-2"
                      />
                    </div>
                    {/* The page's floating New button, as the split's
                        MobilePageActionRow contributes it on phones. */}
                    <FloatRegion region="accessory" priority={-1}>
                      <div class="flex justify-end px-(--mobile-chrome-gutter)">
                        <button
                          type="button"
                          data-page-new=""
                          class="pointer-events-auto rounded-full bg-accent px-4 py-2 text-sm text-accent-contrast"
                        >
                          New
                        </button>
                      </div>
                    </FloatRegion>
                    <Show when={creatorOpen()} keyed fallback={<Members />}>
                      {(draftId) => (
                        <div class="h-[calc(100dvh-3rem)]">
                          <AgentCreatorView
                            draftId={draftId}
                            // As the app's hosts do: the frame puts the
                            // teammate sidebar beside the conversation.
                            host={(parts) => (
                              <TeammateSidebarFrame>
                                <SplitHeaderLeft>
                                  <HeaderIsland class="shrink">
                                    {parts.title}
                                  </HeaderIsland>
                                </SplitHeaderLeft>
                                <SplitHeaderRight>
                                  <HeaderIsland class="px-1">
                                    {parts.actions}
                                  </HeaderIsland>
                                </SplitHeaderRight>
                                {parts.body}
                              </TeammateSidebarFrame>
                            )}
                          />
                        </div>
                      )}
                    </Show>
                  </SplitPanelContext.Provider>
                  <FloatRegionHost />
                  <ImperativeDialogHost />
                  <ToastRegion />
                </Layer>
              </EmailLinksContextProvider>
            </UserContextProvider>
          </PosthogProvider>
        </AnalyticsContextProvider>
      </QueryClientProvider>
    ),
    root
  );
