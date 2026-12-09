import { RouteDetailSkeleton } from '@app/components/view-shell/RouteSkeleton';
import { ROUTER_BASE } from '@app/constants/routerBase';
import { ActivityViewSkeleton } from '@app/features/activity/activity-view-skeleton';
import { AgentScreenSkeleton } from '@app/features/agent-screen/agent-screen-skeleton';
import { AgentsViewSkeleton } from '@app/features/agents-view/agents-view-skeleton';
import { AgentSignup } from '@app/features/auth/auth';
import { CallDetailBlockSkeleton } from '@app/features/block-call/component/call-detail-skeleton';
import { PrViewSkeleton } from '@app/features/block-pr/pr-view-skeleton';
import { CalendarViewSkeleton } from '@app/features/calendar-view/calendar-view-skeleton';
import { CallsViewSkeleton } from '@app/features/calls-view/calls-view-skeleton';
import { ChannelInviteAcceptance } from '@app/features/channel-invitations/ChannelInviteAcceptance';
import { ChannelsViewSkeleton } from '@app/features/channels-view/channels-view-skeleton';
import { CrmViewSkeleton } from '@app/features/crm/crm-view-skeleton';
import { findAddressedCrmRecord } from '@app/features/crm/record-adapter';
import { DriveViewSkeleton } from '@app/features/drive-view/drive-view-skeleton';
import { EmailViewSkeleton } from '@app/features/email-view/email-view-skeleton';
import { ExternalViewSkeleton } from '@app/features/external-view/external-view-skeleton';
import { InviteLinksPortal } from '@app/features/gtm-invite/InviteLinksPortal';
import { InviteWelcome } from '@app/features/gtm-invite/InviteWelcome';
import {
  HomeCalendarRouteView,
  HomeDetailRouteView,
  HomePendingView,
} from '@app/features/home/home-view';
import { HomeRouteView } from '@app/features/home/route-views';
import { FoldersViewSkeleton } from '@app/features/next-soup/folders-view-skeleton';
import {
  RecentViewSkeleton,
  SearchViewSkeleton,
} from '@app/features/next-soup/soup-view/soup-view-skeleton';
import { NotificationsViewSkeleton } from '@app/features/notifications-inbox/notifications-view-skeleton';
import { PasswordsViewSkeleton } from '@app/features/passwords/passwords-view-skeleton';
import { ReviewsViewSkeleton } from '@app/features/reviews-view/reviews-view-skeleton';
import { BookingLinksViewSkeleton } from '@app/features/scheduling/booking-links-view-skeleton';
import { SettingsViewSkeleton } from '@app/features/settings/settings-view-skeleton';
import { ForYouViewSkeleton } from '@app/features/suggestions/for-you-view-skeleton';
import { TasksViewSkeleton } from '@app/features/tasks-view/tasks-view-skeleton';
import { TeamInviteAcceptance } from '@app/features/team-invitations/TeamInviteAcceptance';
import {
  createMemoryPaneStore,
  SplitRouter,
  useSolidRouterHistory,
} from '@app/lib/split-router';
import { globalSplitManager } from '@app/signal/splitLayout';
import { ChannelDetailLoading } from '@channel/Channel/ChannelLoading';
import { createAppSplitRouterMiddleware } from '@components/app/split-layout/split-router/app-middleware';
import { createAppPanePolicy } from '@components/app/split-layout/split-router/app-pane-policy';
import {
  splitContentFromLocation,
  upgradeLegacyPath,
} from '@components/app/split-layout/split-router/legacy-route';
import { isMobile } from '@core/mobile/isMobile';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { lazy } from '@core/util/lazy';
import { lazyNamed } from '@core/util/lazyNamed';
import { isTauri } from '@core/util/platform';
import { transformShortIdInUrlPathname } from '@core/util/url';
import type { JSX } from 'solid-js';
import { paneRoute } from './app-route';
import { BasePathComponent } from './BasePath';
import {
  ActivityRouteView,
  AgentScreenRouteView,
  AgentsRouteView,
  BookingLinksRouteView,
  CalendarRouteView,
  CalendarSearchRouteView,
  CalendarSettingsRouteView,
  CallDetailRouteView,
  CallsCallDetail,
  CallsRouteView,
  ChannelDetailRouteView,
  ChannelsRouteView,
  CompaniesRouteView,
  DriveCallRouteView,
  DriveDetailView,
  DriveRouteView,
  EmailComposeRouteView,
  EmailDetailRouteView,
  ExternalChatRouteView,
  ExternalRouteView,
  FoldersRouteView,
  FormRespondRoutePage,
  ForYouRouteView,
  HomeEntityDetailRouteView,
  MailRouteView,
  MeetingRouter,
  NotFound,
  NotificationsCalendarRouteView,
  NotificationsRouteView,
  PasswordsRouteView,
  PrDetailRouteView,
  ProjectDetailRouteView,
  ProjectTaskRouteView,
  RecentRouteView,
  ReviewsPrDetailRouteView,
  ReviewsRouteView,
  SearchRouteView,
  SettingsRouteView,
  TasksDetailRouteView,
  TasksRouteView,
  TasksTimeTaskRouteView,
} from './lazy-route-views';
import {
  BookingReceiptRoutePage,
  ConnectorCallbackRoutePage,
  EmailCallback,
  EmailLinkCallback,
  GithubConnectRoutePage,
  LoginPage,
  LoginPopupSuccess,
  MobileEmailSignupRedirect,
  OnboardingPage,
  PublicBookingRoutePage,
  SignupPage,
  TaskSlugPage,
  WelcomePage,
} from './pages';
import {
  accountManagerRoute,
  activityRoute,
  agentChatsRoute,
  agentDmsRoute,
  agentScreenRoute,
  agentSetupDoneRoute,
  agentSetupRoute,
  agentSignupRoute,
  agentsArchiveRoute,
  agentsRoute,
  agentsViewRoute,
  appRoute,
  authRoute,
  baseRoute,
  bookingLinksRoute,
  bookingReceiptRoute,
  calendarSearchRoute,
  calendarSettingsRoute,
  calendarSplitRoute,
  callDetailRoute,
  callsCallRoute,
  callsRoute,
  channelDetailRoute,
  channelInviteRoute,
  channelsSplitRoute,
  codersRoute,
  companiesRoute,
  connectorCallbackRoute,
  crmItemRoute,
  crmPipelineItemRoute,
  crmPipelineRecordFileItemRoute,
  crmPipelineRecordItemRoute,
  crmPipelineRecordRoute,
  crmPipelineRetiredDatabaseRoute,
  crmPipelineRetiredRecordDatabasesRoute,
  crmPipelineRoute,
  crmRecordFileItemRoute,
  crmRecordItemRoute,
  crmRecordRoute,
  crmRetiredDatabaseRoute,
  crmRetiredRecordDatabasesRoute,
  debugRoutes,
  driveCallRoute,
  driveFolderDocumentRoute,
  driveFolderRoute,
  driveRootDocumentRoute,
  driveSplitRoute,
  driveTabDocumentRoute,
  driveTabRoute,
  emailComposeRoute,
  emailSignupCallbackRoute,
  emailSplitRoute,
  emailThreadRoute,
  externalChatRoute,
  externalRoute,
  foldersRoute,
  formRespondRoute,
  forYouRoute,
  githubConnectRoute,
  homeCalendarRoute,
  homeChannelRoute,
  homeDocumentRoute,
  homePreviewRoute,
  homeSplitRoute,
  inboxLinkCallbackRoute,
  internalInviteLinksRoute,
  internalSystemStatusRoute,
  inviteRoute,
  legacyContentRoute,
  loginPopupSuccessRoute,
  loginRoute,
  meetRoute,
  mobileEmailSignupRoute,
  notFoundRoute,
  notificationsCalendarRoute,
  notificationsRoute,
  onboardingRoute,
  passwordsRoute,
  prDetailRoute,
  projectDetailRoute,
  projectTaskRoute,
  publicBookingRoute,
  publicRoute,
  recentRoute,
  reviewsPrRoute,
  reviewsSplitRoute,
  routineCreateRoute,
  routineDetailRoute,
  routinesRoute,
  searchRoute,
  settingsRoute,
  signupRoute,
  taskDetailRoute,
  taskSlugRoute,
  tasksProjectsRoute,
  tasksSplitRoute,
  tasksTimeRoute,
  tasksTimeTaskRoute,
  teamInviteRoute,
  welcomeRoute,
} from './routes';
import {
  AppShell,
  AuthShell,
  FocusedShell,
  withFormRespondShell,
  withMeetingShell,
} from './shells';

const AccountManagerPage = lazyNamed(
  () => import('@app/features/account-manager/account-manager-page'),
  'AccountManagerPage'
);
const AgentSetupPage = lazyNamed(
  () => import('@app/features/agent-setup/agent-setup-page'),
  'AgentSetupPage'
);
const AgentSetupDonePage = lazyNamed(
  () => import('@app/features/agent-setup/agent-setup-page'),
  'AgentSetupDonePage'
);
const { Router, Route } = SplitRouter;

// Views under appRoute load lazily (lazy-route-views.ts); auth and booking
// pages render outside it and load with the app.
const SystemStatusDashboard = lazyNamed(
  () => import('@app/features/system-status/views/SystemStatusDashboard'),
  'SystemStatusDashboard'
);

/** Debug views stay behind the registry's lazy import. */
function debugView(componentId: string) {
  return lazy(async () => {
    const { resolveComponent } = await import(
      '@components/app/split-layout/componentRegistry'
    );
    return { default: () => resolveComponent(componentId).element() };
  });
}

/**
 * The app's routes, as `<SplitRouter.Route>` elements; read once by the
 * router, and by tests that need the real route table.
 */
export function appRouteElements(): JSX.Element {
  const debugRouteElements = debugRoutes.map(({ componentId, route }) => (
    <Route definition={route} component={debugView(componentId)} />
  ));

  return (
    <>
      <Route definition={baseRoute} component={BasePathComponent} />
      <Route definition={publicRoute} component={FocusedShell}>
        <Route
          definition={publicBookingRoute}
          component={PublicBookingRoutePage}
        />
        <Route
          definition={bookingReceiptRoute}
          component={BookingReceiptRoutePage}
        />
      </Route>
      <Route
        definition={formRespondRoute}
        component={withFormRespondShell(FormRespondRoutePage)}
      />
      <Route
        definition={meetRoute}
        component={withMeetingShell(MeetingRouter)}
      />
      <Route definition={authRoute} component={AuthShell}>
        <Route definition={taskSlugRoute} component={TaskSlugPage} />
        <Route definition={signupRoute} component={SignupPage} />
        <Route definition={agentSignupRoute} component={AgentSignup} />
        <Route
          definition={accountManagerRoute}
          component={AccountManagerPage}
        />
        <Route definition={agentSetupRoute} component={AgentSetupPage} />
        <Route
          definition={agentSetupDoneRoute}
          component={AgentSetupDonePage}
        />
        <Route
          definition={emailSignupCallbackRoute}
          component={EmailCallback}
        />
        <Route
          definition={inboxLinkCallbackRoute}
          component={EmailLinkCallback}
        />
        <Route
          definition={loginPopupSuccessRoute}
          component={LoginPopupSuccess}
        />
        <Route
          definition={githubConnectRoute}
          component={GithubConnectRoutePage}
        />
        <Route
          definition={connectorCallbackRoute}
          component={ConnectorCallbackRoutePage}
        />
        <Route definition={loginRoute} component={LoginPage} />
        <Route definition={welcomeRoute} component={WelcomePage} />
        <Route
          definition={mobileEmailSignupRoute}
          component={MobileEmailSignupRedirect}
        />
        <Route definition={onboardingRoute} component={OnboardingPage} />
        <Route definition={inviteRoute} component={InviteWelcome} />
        <Route
          definition={internalInviteLinksRoute}
          component={InviteLinksPortal}
        />
        <Route
          definition={internalSystemStatusRoute}
          component={SystemStatusDashboard}
        />
        <Route definition={teamInviteRoute} component={TeamInviteAcceptance} />
        <Route
          definition={channelInviteRoute}
          component={ChannelInviteAcceptance}
        />
      </Route>

      <Route definition={appRoute} component={AppShell}>
        <Route
          definition={driveSplitRoute}
          component={DriveRouteView}
          loading={DriveViewSkeleton}
        >
          <Route definition={driveFolderRoute}>
            <Route
              definition={driveFolderDocumentRoute}
              component={DriveDetailView}
              loading={RouteDetailSkeleton}
            />
          </Route>
          <Route definition={driveTabRoute}>
            <Route
              definition={driveTabDocumentRoute}
              component={DriveDetailView}
              loading={RouteDetailSkeleton}
            />
          </Route>
          <Route
            definition={driveCallRoute}
            component={DriveCallRouteView}
            loading={RouteDetailSkeleton}
          />
          <Route
            definition={driveRootDocumentRoute}
            component={DriveDetailView}
            loading={RouteDetailSkeleton}
          />
        </Route>
        <Route
          definition={settingsRoute}
          component={SettingsRouteView}
          loading={SettingsViewSkeleton}
        />
        <Route
          definition={routineCreateRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={routineDetailRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={routinesRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={agentsArchiveRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={agentsRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={codersRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={agentChatsRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={agentDmsRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={homeSplitRoute}
          component={HomeRouteView}
          loading={HomePendingView}
        >
          {/* The period path is matched before the block pattern can claim `calendar`. */}
          <Route
            definition={homeCalendarRoute}
            component={HomeCalendarRouteView}
            loading={RouteDetailSkeleton}
          />
          <Route
            definition={homeChannelRoute}
            component={HomeEntityDetailRouteView}
            loading={RouteDetailSkeleton}
          />
          <Route
            definition={homeDocumentRoute}
            component={HomeEntityDetailRouteView}
            loading={RouteDetailSkeleton}
          />
          <Route
            definition={homePreviewRoute}
            component={HomeDetailRouteView}
            loading={RouteDetailSkeleton}
          />
        </Route>
        <Route
          definition={recentRoute}
          component={RecentRouteView}
          loading={RecentViewSkeleton}
        />
        <Route
          definition={forYouRoute}
          component={ForYouRouteView}
          loading={ForYouViewSkeleton}
        />
        <Route
          definition={activityRoute}
          component={ActivityRouteView}
          loading={ActivityViewSkeleton}
        />
        <Route
          definition={passwordsRoute}
          component={PasswordsRouteView}
          loading={PasswordsViewSkeleton}
        />
        <Route
          definition={notificationsRoute}
          component={NotificationsRouteView}
          loading={NotificationsViewSkeleton}
        >
          <Route
            definition={notificationsCalendarRoute}
            component={NotificationsCalendarRouteView}
            loading={RouteDetailSkeleton}
          />
        </Route>
        <Route
          definition={agentsViewRoute}
          component={AgentsRouteView}
          loading={AgentsViewSkeleton}
        />
        <Route
          definition={emailSplitRoute}
          component={MailRouteView}
          loading={EmailViewSkeleton}
        >
          <Route
            definition={emailComposeRoute}
            component={EmailComposeRouteView}
            loading={RouteDetailSkeleton}
          />
          <Route
            definition={emailThreadRoute}
            component={EmailDetailRouteView}
            loading={RouteDetailSkeleton}
          />
        </Route>
        <Route
          definition={tasksSplitRoute}
          component={TasksRouteView}
          loading={TasksViewSkeleton}
        >
          <Route
            definition={projectDetailRoute}
            component={ProjectDetailRouteView}
            loading={RouteDetailSkeleton}
          >
            <Route
              definition={projectTaskRoute}
              component={ProjectTaskRouteView}
              loading={RouteDetailSkeleton}
            />
          </Route>
          <Route definition={tasksProjectsRoute} />
          <Route definition={tasksTimeRoute}>
            <Route
              definition={tasksTimeTaskRoute}
              component={TasksTimeTaskRouteView}
              loading={RouteDetailSkeleton}
            />
          </Route>
          <Route
            definition={taskDetailRoute}
            component={TasksDetailRouteView}
            loading={RouteDetailSkeleton}
          />
        </Route>
        <Route
          definition={reviewsSplitRoute}
          component={ReviewsRouteView}
          loading={ReviewsViewSkeleton}
        >
          <Route
            definition={reviewsPrRoute}
            component={ReviewsPrDetailRouteView}
            loading={RouteDetailSkeleton}
          />
        </Route>
        <Route
          definition={bookingLinksRoute}
          component={BookingLinksRouteView}
          loading={BookingLinksViewSkeleton}
        />
        <Route
          definition={externalRoute}
          component={ExternalRouteView}
          loading={ExternalViewSkeleton}
        >
          <Route
            definition={externalChatRoute}
            component={ExternalChatRouteView}
            loading={RouteDetailSkeleton}
          />
        </Route>
        <Route
          definition={calendarSearchRoute}
          component={CalendarSearchRouteView}
          loading={CalendarViewSkeleton}
        />
        <Route
          definition={calendarSettingsRoute}
          component={CalendarSettingsRouteView}
          loading={CalendarViewSkeleton}
        />
        <Route
          definition={calendarSplitRoute}
          component={CalendarRouteView}
          loading={CalendarViewSkeleton}
        />
        <Route
          definition={channelsSplitRoute}
          component={ChannelsRouteView}
          loading={ChannelsViewSkeleton}
        >
          <Route
            definition={channelDetailRoute}
            component={ChannelDetailRouteView}
            loading={ChannelDetailLoading}
          />
        </Route>
        <Route
          definition={callsRoute}
          component={CallsRouteView}
          loading={CallsViewSkeleton}
        >
          <Route
            definition={callsCallRoute}
            component={CallsCallDetail}
            loading={RouteDetailSkeleton}
          />
        </Route>
        <Route
          definition={callDetailRoute}
          component={CallDetailRouteView}
          loading={CallDetailBlockSkeleton}
        />
        <Route
          definition={agentScreenRoute}
          component={AgentScreenRouteView}
          loading={AgentScreenSkeleton}
        />
        <Route
          definition={companiesRoute}
          component={CompaniesRouteView}
          loading={CrmViewSkeleton}
        >
          <Route definition={crmPipelineRoute}>
            <Route definition={crmPipelineItemRoute} />
            <Route definition={crmPipelineRecordRoute} />
            <Route definition={crmPipelineRecordItemRoute} />
            <Route definition={crmPipelineRecordFileItemRoute} />
            <Route definition={crmPipelineRetiredDatabaseRoute} />
            <Route definition={crmPipelineRetiredRecordDatabasesRoute} />
          </Route>
          <Route definition={crmItemRoute} />
          <Route definition={crmRecordRoute} />
          <Route definition={crmRecordItemRoute} />
          <Route definition={crmRecordFileItemRoute} />
          <Route definition={crmRetiredDatabaseRoute} />
          <Route definition={crmRetiredRecordDatabasesRoute} />
        </Route>
        <Route
          definition={foldersRoute}
          component={FoldersRouteView}
          loading={FoldersViewSkeleton}
        />
        <Route
          definition={searchRoute}
          component={SearchRouteView}
          loading={SearchViewSkeleton}
        />
        <Route
          definition={prDetailRoute}
          component={PrDetailRouteView}
          loading={PrViewSkeleton}
        />
        {debugRouteElements}
        {/* Renders the split's legacy mount, so it has no component. */}
        <Route definition={legacyContentRoute} />
        <Route definition={notFoundRoute} component={NotFound} />
      </Route>
    </>
  );
}

export function AppRouterView() {
  return (
    <Router
      history={(routes) =>
        useSolidRouterHistory({
          base: ROUTER_BASE,
          mode: isTauri() ? 'hash' : 'path',
          transformPath: (path) =>
            upgradeLegacyPath(routes, transformShortIdInUrlPathname(path)),
        })
      }
      paneStore={createMemoryPaneStore()}
      policy={createAppPanePolicy({
        manager: globalSplitManager,
        toContent: splitContentFromLocation,
        defaultLocation: () => ({
          route: paneRoute({ id: 'view-home', params: {} }),
        }),
        stacked: isNativeMobilePlatform,
      })}
      middleware={createAppSplitRouterMiddleware({
        isTouchDevice,
        isMobile,
        findCrmRecordByAddress: findAddressedCrmRecord,
      })}
      globalSearch={['referral_code']}
      defaultRoute={() => ({ matches: [{ id: baseRoute.id, params: {} }] })}
    >
      {appRouteElements()}
    </Router>
  );
}
