import { openAddInboxFlow } from '@app/features/inbox/AddInboxFlow';
import { AdminConsentRequiredDialog } from '@app/features/inbox/AdminConsentRequiredDialog';
import { onboardingPathWithStep } from '@app/features/onboarding/core/next-target';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import type { AppEvents } from '@app/lib/analytics/app-events';
import { t } from '@app/lib/i18n';
import { beginInteraction, useFlow, usePending } from '@app/observability/flow';
import { defaultPage } from '@components/app/sidebar-next/default-page';
import { updateUserAuth } from '@core/auth';
import { redirectToEmailAuth } from '@core/auth/email';
import { publishLoginSuccess } from '@core/auth/login-events';
import { toast } from '@core/component/Toast/Toast';
import { settingsTabToSlug } from '@core/constant/settingsTabsConfig';
import { useEmailLinks } from '@core/email-link';
import {
  announceAlreadyConnected,
  announceConsentCancelled,
  announceLinkedInbox,
  INBOX_CHANGED_MESSAGE,
  INBOX_IDENTITY_CONFLICT_MESSAGE,
} from '@core/email-link/link-outcome';
import {
  consumeInboxLinkReturn,
  markInboxLinkHandled,
  readInboxLinkReturn,
} from '@core/email-link/return-layout';
import { requestShareInboxConfirmation } from '@core/email-link/share-conflict';
import { isMobile } from '@core/mobile/isMobile';
import { isNativeMobilePlatform } from '@core/mobile/isNativeMobilePlatform';
import { fireAndForget } from '@core/util/fireAndForget';
import { whenSettled } from '@core/util/whenSettled';
import ArrowCounterClockwise from '@icon/system/regular/arrow-counter-clockwise.svg?component-solid';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import { type Span, Telemetry } from '@macro-inc/observability';
import { useEmailConnectionProviders } from '@queries/auth/outlook-link';
import {
  invalidateAllAfterLogin,
  useUserInfoQuery,
} from '@queries/auth/user-info';
import type { ConsentScopes } from '@service-auth/client';
import {
  useMatch,
  useNavigate,
  useResolvedPath,
  useSearchParams,
} from '@solidjs/router';
import { Button } from '@ui';
import { Spinner } from '@ui/components/Spinner';
import {
  createMemo,
  createSignal,
  Match,
  onCleanup,
  onMount,
  Show,
  Suspense,
  Switch,
} from 'solid-js';

const FINISH_FAILED_MESSAGE =
  'Failed to finish connecting your account. Please try again from Settings.';

type EmailAuthParams = {
  callbackPath: string;
  successPath: string;
  linkCallbackPath: string;
};

export function makeEmailAuthComponents(params: EmailAuthParams) {
  return {
    EmailCallback: () => (
      <Suspense fallback={<AuthRedirecting />}>
        <EmailSignupCallback successPath={params.successPath} />
      </Suspense>
    ),
    EmailSignUp: () => (
      <Suspense fallback={<AuthRedirecting />}>
        <EmailSignUp
          callbackPath={params.callbackPath}
          successPath={params.successPath}
        />
      </Suspense>
    ),
    EmailLinkCallback: () => (
      <Suspense fallback={<AuthRedirecting />}>
        <EmailLinkCallback
          successPath={params.successPath}
          linkCallbackPath={params.linkCallbackPath}
        />
      </Suspense>
    ),
    CALLBACK_PATH: params.callbackPath,
    LINK_CALLBACK_PATH: params.linkCallbackPath,
  };
}

/**
 * Handles the OAuth callback after a user signs up.
 *
 * Always navigates to the success path,
 * showing a toast on failure to prevent users from getting stuck if email link init fails.
 */
function EmailSignupCallback(props: Pick<EmailAuthParams, 'successPath'>) {
  const navigate = useNavigate();
  const { query, initEmailLink } = useEmailLinks();

  const onSuccessfulAuth = async () => {
    await updateUserAuth();
    await invalidateAllAfterLogin();
    publishLoginSuccess();
  };

  const navigateToSuccess = () => {
    navigate(props.successPath, { replace: true });
  };

  whenSettled(
    query,
    async () => {
      const onSuccess = () => {
        onSuccessfulAuth().catch((error) =>
          Telemetry.error(error, { surface: 'email-auth' })
        );
        navigateToSuccess();
      };

      await initEmailLink().match(onSuccess, (err) => {
        if (err.tag === 'AlreadyInitialized') {
          onSuccess();
          return;
        }
        toast.alert('Failed to connect email', {
          subtext: 'Select email permissions on sign-in to enable',
        });
        navigateToSuccess();
      });
    },
    (error) => {
      toast.failure(error.message);
      navigateToSuccess();
    }
  );

  return <AuthRedirecting />;
}

/**
 * Where the callback lands when there is no layout to restore: the default
 * page with the Connections settings page docked beside it, so a user who just
 * granted access still sees the result. Only reachable when the stash is
 * missing — storage blocked, or a callback URL opened outside its own flow.
 */
const postLinkFallbackRoute = () =>
  `${defaultPage().href}/~/settings/${settingsTabToSlug('Connected')}`;

/**
 * The `email_link_notice` the auth service sends an administrator back with
 * after they approve Macro for their Microsoft 365 tenant.
 */
const ADMIN_CONSENT_GRANTED_NOTICE = 'admin_consent_granted';

/**
 * The `email_link_error` values the auth service redirects back with when a
 * consent screen ends without a usable grant, or the link fails after it.
 * Anything else is a generic failure.
 */
const ADMIN_CONSENT_REQUIRED_ERROR = 'admin_consent_required';
const CONSENT_CANCELLED_ERROR = 'cancelled';
/** Google's consent came back without the email permissions; nothing was connected. */
const GMAIL_NOT_GRANTED_ERROR = 'gmail_not_granted';
/**
 * The consent finished after its attempt was gone: it expired, or a newer
 * connect replaced it. Nothing was connected.
 */
const LINK_EXPIRED_ERROR = 'expired';
/**
 * The address is already connected to this account through a different
 * Microsoft account. Nothing was connected.
 */
const IDENTITY_CONFLICT_ERROR = 'identity_conflict';
/** Anything else that stopped the connect; the person can try again. */
const LINK_FAILED_ERROR = 'failed';

const KNOWN_LINK_ERRORS = [
  ADMIN_CONSENT_REQUIRED_ERROR,
  CONSENT_CANCELLED_ERROR,
  GMAIL_NOT_GRANTED_ERROR,
  LINK_EXPIRED_ERROR,
  IDENTITY_CONFLICT_ERROR,
  LINK_FAILED_ERROR,
];

const stringParam = (value: string | string[] | undefined) =>
  typeof value === 'string' ? value : null;

/** A query value as a telemetry code: a crafted link can put any text there. */
const telemetryCode = (value: string, known: readonly string[]) =>
  known.includes(value) ? value : 'other';

/** What the callback shows while it connects the account. */
function FinishingConnection(props: { onBack: () => void }) {
  return (
    <div class="flex size-full items-center justify-center p-6">
      <div
        role="status"
        class="flex max-w-sm flex-col items-center gap-3 text-center"
      >
        <Spinner decorative class="size-6 text-accent" />
        <h1 class="text-sm font-semibold text-ink">
          Finishing account connection…
        </h1>
        <p class="text-sm text-ink-muted">
          We’re applying your Google permissions. Calendar events may take a few
          minutes to sync after you return.
        </p>
        <Button variant="secondary" size="sm" onClick={props.onBack}>
          Back to app
        </Button>
      </div>
    </div>
  );
}

/**
 * Google's consent left the email permissions unchecked, so nothing was
 * connected and the partial grant was revoked. The prompt outlives the
 * callback page and stays until the person dismisses it or tries again with
 * the permissions the flow asked for.
 */
function promptForEmailAccess(scopes: ConsentScopes | undefined) {
  const toastId = toast.custom(
    {
      title: 'Email access required',
      icon: EnvelopeIcon,
      color: 'var(--color-failure)',
      titleColor: 'var(--color-failure)',
      dismissLabel: t('common.maybeLater'),
      content: () =>
        "Macro connects an account's email and calendar together, so keep the email permissions checked. The account was not connected.",
      actions: [
        {
          label: 'Try again',
          icon: ArrowCounterClockwise,
          onClick: () => {
            toast.dismiss(toastId);
            openAddInboxFlow({ scopes });
          },
        },
      ],
    },
    {
      persistent: true,
      region: isMobile() ? 'mobile-prompt-region' : 'prompt-region',
    }
  );
}

/**
 * A sign-in finished in a browser tab whose connect attempt had expired or
 * been replaced by a newer connect. The account was not connected; the
 * action starts a new connect with the permissions this one asked for.
 */
function announceLinkExpired(scopes: ConsentScopes | undefined) {
  const toastId = toast.custom(
    {
      title: 'Account not connected',
      icon: EnvelopeIcon,
      color: 'var(--color-failure)',
      titleColor: 'var(--color-failure)',
      dismissLabel: t('common.maybeLater'),
      content: () => 'That sign-in expired before it finished.',
      actions: [
        {
          label: 'Connect again',
          icon: ArrowCounterClockwise,
          onClick: () => {
            toast.dismiss(toastId);
            openAddInboxFlow({ scopes });
          },
        },
      ],
    },
    {
      persistent: true,
      region: isMobile() ? 'mobile-prompt-region' : 'prompt-region',
    }
  );
}

/**
 * The inbox consent return route. A desktop deep link reaches it through the
 * split router, which mounts the route before Solid Router's location catches
 * up (the URL is written a task later), so until the location shows this
 * route its query is still the previous route's. The callback reads its
 * parameters only once the location has landed here, and stays mounted from
 * then on; a web callback is a page load and lands at once.
 *
 * The route's view flow times the wait (`email.link.callback.location`) and
 * the handler records what arrived and the outcome on it.
 */
function EmailLinkCallback(
  props: Pick<EmailAuthParams, 'successPath' | 'linkCallbackPath'>
) {
  const navigate = useNavigate();
  const callbackPath = useResolvedPath(() => props.linkCallbackPath);
  const atCallback = useMatch(() => callbackPath() ?? props.linkCallbackPath);
  const landed = createMemo(
    (alreadyLanded: boolean) => alreadyLanded || atCallback() !== undefined,
    false
  );
  usePending('email.link.callback.location', () => !landed());

  return (
    <Show
      when={landed()}
      fallback={
        <FinishingConnection
          onBack={() => navigate(props.successPath, { replace: true })}
        />
      }
    >
      <EmailLinkCallbackHandler successPath={props.successPath} />
    </Show>
  );
}

/**
 * Handles the OAuth callback after an already-authenticated user adds another
 * inbox via /link/gmail or /link/outlook. Reads `link_id` from the query string
 * and invokes init to provision the second `email_links` row. Every outcome is
 * announced: init also succeeds when the account chooser returned an inbox the
 * user already had, which a plain add reports as already connected.
 *
 * A consent screen that ended without a usable grant, or a link that failed
 * after it, arrives with `email_link_error` instead: a cancel says nothing was
 * connected, a tenant that needs admin approval gets the dialog with the
 * approval link, a Google consent that left out the email permissions gets a
 * prompt that stays until dismissed and retries the same request, a consent
 * whose attempt expired or was replaced by a newer connect offers to connect
 * again, an address connected through a different Microsoft account says so,
 * and anything else gets a toast.
 * An administrator who approved the tenant arrives with `email_link_notice`.
 *
 * Web consent navigates the page; desktop returns from the system browser via
 * a deep link. Both replace the split layout URL. The add-inbox flow stashed it
 * against this `link_id`; restoring it is what keeps enabling calendar (or
 * adding an inbox) from clobbering whatever the user had open.
 */
function EmailLinkCallbackHandler(props: Pick<EmailAuthParams, 'successPath'>) {
  const navigate = useNavigate();
  const [searchParams] = useSearchParams();
  const { query, initEmailLink } = useEmailLinks();
  const analytics = useAnalytics();
  const flow = useFlow();
  const trackOutcome = (
    outcome: AppEvents['email_link_callback_result']['outcome'],
    span: Span = flow.span
  ) => {
    span.setAttr('email.link.callback.outcome', outcome);
    analytics.track('email_link_callback_result', { outcome });
  };
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const [adminConsent, setAdminConsent] = createSignal(false);
  // On returning from Microsoft, the signed-in identity may still be loading.
  const providers = useEmailConnectionProviders(adminConsent);

  const navigateToSuccess = () => {
    navigate(props.successPath, { replace: true });
  };

  const userInfoQuery = useUserInfoQuery();

  const linkId = stringParam(searchParams.link_id);
  // What the provider callback handed the browser that consented; init
  // refuses the link without it.
  const completionToken = stringParam(searchParams.token) ?? undefined;
  // What the flow stashed against this attempt, if it stashed anything: the
  // layout it left from (the callback replaced the layout URL) and, for a
  // plain add, the inboxes already connected when it started. It is cleared
  // only on leaving, so a reload while init runs can still use it.
  const stashed = linkId ? readInboxLinkReturn(linkId) : undefined;

  // Reports true when it navigated, so callers can fall through otherwise.
  const restoreLayoutBeforeConsent = () => {
    const stored = linkId ? consumeInboxLinkReturn(linkId) : undefined;
    if (!stored) return false;
    navigate(stored.url, { replace: true });
    return true;
  };

  // Where the callback hands the user off, in order of preference: back into
  // onboarding for a first-run user, then the layout they left, then a
  // form-factor default — the list view on mobile, where the desktop settings
  // split doesn't exist and the toast is the confirmation.
  const navigateAfterLink = () => {
    if (disposed) return;
    // A first-run user connected this inbox from the onboarding flow:
    // return straight to it. Landing in mail settings would mount the app
    // shell mid-onboarding just for NewOnboardingRedirect to bounce back.
    if (
      !isNativeMobilePlatform() &&
      userInfoQuery.data?.tutorialComplete === false &&
      !userInfoQuery.data.isAgent
    ) {
      navigate(onboardingPathWithStep(searchParams.step), { replace: true });
      return;
    }
    if (restoreLayoutBeforeConsent()) return;
    if (isMobile()) {
      navigateToSuccess();
      return;
    }
    navigate(postLinkFallbackRoute(), { replace: true });
  };

  // Provisions the link and hands off, with the outcome on `span`: the
  // callback's flow, or the Share answer's interaction.
  const completeLink = async (
    linkId: string,
    completionToken: string | undefined,
    forceShare: boolean,
    span: Span
  ) => {
    const track = (
      outcome: AppEvents['email_link_callback_result']['outcome']
    ) => trackOutcome(outcome, span);
    const initResult = await initEmailLink({
      linkId,
      completionToken,
      forceShare,
    });
    await initResult.match(
      async (connectedLinkId) => {
        // Pull the newly-provisioned link into the cache before leaving the
        // callback so the inbox panel shows it immediately on return rather
        // than flashing a stale list until its own refetch lands.
        await query.refetch();
        track(announceLinkedInbox(connectedLinkId, stashed?.addition));
        navigateAfterLink();
      },
      async (err) => {
        if (err.tag === 'AlreadyInitialized') {
          track('already_initialized');
          await query.refetch();
          announceAlreadyConnected(stashed?.addition?.provider);
          navigateAfterLink();
          return;
        }
        // The mailbox is already connected by someone else. Hand off like any
        // other outcome, then ask over the app whether to share it; Share
        // retries with forceShare.
        if (err.tag === 'SharedInboxConflict' && !forceShare) {
          track('shared_inbox_conflict');
          navigateAfterLink();
          requestShareInboxConfirmation({
            emailAddress: err.emailAddress,
            ownerEmail: err.ownerEmail,
            onShare: () =>
              fireAndForget(shareInbox(linkId, completionToken), 'email-auth'),
          });
          return;
        }
        if (err.tag === 'PaymentRequired') {
          track('payment_required');
          toast.failure(
            'A professional subscription is required to add another inbox.'
          );
          navigateAfterLink();
          return;
        }
        if (err.tag === 'InboxBeingRemoved') {
          track('inbox_being_removed');
          toast.failure(
            'This inbox is still being removed. Try again in a few minutes.'
          );
          navigateAfterLink();
          return;
        }
        if (err.tag === 'IdentityConflict') {
          track('identity_conflict');
          toast.failure(INBOX_IDENTITY_CONFLICT_MESSAGE);
          navigateAfterLink();
          return;
        }
        if (err.tag === 'Changed') {
          track('changed');
          toast.failure(INBOX_CHANGED_MESSAGE);
          navigateAfterLink();
          return;
        }
        if (err.tag === 'NoGmailGrant') {
          track('no_gmail_grant');
          toast.failure(
            'Gmail access was not granted. Please allow all requested permissions and try again.'
          );
          navigateAfterLink();
          return;
        }
        track('failed');
        toast.failure('Failed to add inbox');
        navigateAfterLink();
      }
    );
  };

  // A task of the view flow, so the flow stays open until the outcome is on it.
  const runInit = async (
    linkId: string,
    completionToken: string | undefined
  ) => {
    try {
      await flow.task('email.link.callback.init', () =>
        completeLink(linkId, completionToken, false, flow.span)
      );
    } catch {
      trackOutcome('exception');
      if (disposed) return;
      toast.failure(FINISH_FAILED_MESSAGE);
      navigateAfterLink();
    }
  };

  // Share is answered in the dialog over the app, after the callback has
  // handed off, so it traces as an interaction of its own.
  const shareInbox = async (
    linkId: string,
    completionToken: string | undefined
  ) => {
    const interaction = beginInteraction('email.link.share_inbox', {
      attributes: { 'email.link.id': linkId },
    });
    try {
      await interaction.span.run(() =>
        completeLink(linkId, completionToken, true, interaction.span)
      );
    } catch (error) {
      interaction.span.error(error);
      trackOutcome('exception', interaction.span);
      toast.failure(FINISH_FAILED_MESSAGE);
    } finally {
      interaction.end();
    }
  };

  // The consent screen ended without a grant, or the link failed after it.
  // The pending link is already released server-side; this only explains the
  // outcome and hands off.
  const handleConsentFailure = (error: string) => {
    if (error === CONSENT_CANCELLED_ERROR) {
      announceConsentCancelled();
      navigateAfterLink();
      return;
    }
    if (error === LINK_EXPIRED_ERROR) {
      trackOutcome('expired');
      announceLinkExpired(stashed?.scopes);
      navigateAfterLink();
      return;
    }
    if (error === GMAIL_NOT_GRANTED_ERROR) {
      trackOutcome('gmail_not_granted');
      // The retry asks for what this flow asked for: a calendar entry point
      // wants email and calendar together, not email alone.
      promptForEmailAccess(stashed?.scopes);
      navigateAfterLink();
      return;
    }
    if (error === IDENTITY_CONFLICT_ERROR) {
      trackOutcome('identity_conflict');
      toast.failure(INBOX_IDENTITY_CONFLICT_MESSAGE);
      navigateAfterLink();
      return;
    }
    if (error !== ADMIN_CONSENT_REQUIRED_ERROR) {
      trackOutcome('failed');
      toast.failure('Failed to connect your account. Please try again.');
      navigateAfterLink();
      return;
    }
    setAdminConsent(true);
  };

  // Completing consent does not depend on the old inbox list loading first.
  // A paused or slow query must not prevent the new grant from being applied.
  onMount(() => {
    const notice = stringParam(searchParams.email_link_notice);
    const linkError = stringParam(searchParams.email_link_error);
    const span = flow.span;
    span.setAttr('email.link.callback.has_link_id', linkId !== null);
    span.setAttr(
      'email.link.callback.has_token',
      completionToken !== undefined
    );
    if (linkId) {
      span.setAttr('email.link.id', linkId);
      markInboxLinkHandled(linkId);
    }
    if (linkError) {
      const code = telemetryCode(linkError, KNOWN_LINK_ERRORS);
      span.setAttr('email.link.callback.error', code);
    }
    if (notice) {
      const code = telemetryCode(notice, [ADMIN_CONSENT_GRANTED_NOTICE]);
      span.setAttr('email.link.callback.notice', code);
    }

    if (notice === ADMIN_CONSENT_GRANTED_NOTICE) {
      toast.success('Approved. Try connecting again.');
      openAddInboxFlow();
      navigateAfterLink();
      return;
    }
    if (linkError) {
      handleConsentFailure(linkError);
      return;
    }
    if (!linkId) {
      trackOutcome('missing_link_id');
      toast.failure('Missing link id in callback URL');
      navigateToSuccess();
      return;
    }

    fireAndForget(runInit(linkId, completionToken), 'email-auth');
  });

  return (
    <Switch fallback={<FinishingConnection onBack={navigateAfterLink} />}>
      <Match when={adminConsent()}>
        <AdminConsentRequiredDialog
          open
          adminConsentUrl={providers()?.outlook_admin_consent_url ?? undefined}
          onClose={() => {
            setAdminConsent(false);
            navigateAfterLink();
          }}
          onConnectDifferentAccount={() => {
            setAdminConsent(false);
            openAddInboxFlow();
            navigateAfterLink();
          }}
        />
      </Match>
    </Switch>
  );
}

function EmailSignUp(
  props: Pick<EmailAuthParams, 'callbackPath' | 'successPath'>
) {
  const navigate = useNavigate();
  const { query: emailLinks } = useEmailLinks();
  const analytics = useAnalytics();

  onMount(() => {
    analytics.pageView('signup');
  });

  const withAppPrefix = (path: string) => `/app${path}`;

  onMount(() => {
    if (emailLinks.data && emailLinks.data.links.length > 0) {
      navigate(props.successPath);
      return;
    }
    redirectToEmailAuth({
      returnPath: withAppPrefix(props.callbackPath),
    });
  });
  return <AuthRedirecting />;
}

/** A redirect in progress: the page is about to leave, so a spinner, not a skeleton. */
function AuthRedirecting() {
  return (
    <div class="flex size-full items-center justify-center">
      <Spinner size="lg" class="text-ink-muted" />
    </div>
  );
}
