import { ssoFallbackNotice } from '../../../src/features/auth/core/sso-fallback';
import '@fontsource-variable/inter';
import '../../../src/index.css';
import { createSignal, For, Match, onMount, Show, Switch } from 'solid-js';
import { unwrap } from 'solid-js/store';
import { render } from 'solid-js/web';
import {
  AuthProvider,
  type AuthUser,
} from '../../../src/features/auth/context/auth-context';
import { sessionTokenParam } from '../../../src/features/auth/core/email-code';
import {
  createFakeAuth,
  defaultFakeAuthWorld,
  type FakeAuthWorld,
} from '../../../src/features/auth/tests/fake-auth-context';
import { AuthView } from '../../../src/features/auth/views/auth-view';
import { OnboardingProvider } from '../../../src/features/onboarding/context/onboarding-context';
import { createFakeOnboarding } from '../../../src/features/onboarding/tests/fake-onboarding-context';
import { renderInviteOfferStub } from '../../../src/features/onboarding/tests/invite-offer-stub';
import { OnboardingFlowView } from '../../../src/features/onboarding/views/onboarding-flow-view';
import { OnboardingPendingView } from '../../../src/features/onboarding/views/onboarding-pending-view';
import { SignupJourneyView } from '../../../src/features/onboarding/views/signup-journey-view';
import { FIXTURE_KEYS } from './fixture-keys';

/**
 * The real sign-in, sign-up, and onboarding views over fake backends persisted
 * in sessionStorage. SSO is a real round-trip: the page reloads with the
 * `?token=` the auth service would append, and the view redeems it.
 */
const params = Object.fromEntries(new URLSearchParams(location.search));
const page = params.page ?? 'login';
/** `?latency=ms`: both backends load like a cold page instead of instantly. */
const latencyMs = Number(params.latency ?? 0);
/** `?verifyLatency=ms`: code checks take a network round trip. */
const verifyLatencyMs = Number(params.verifyLatency ?? 0);
const read = <T,>(key: string): T | undefined => {
  const raw = sessionStorage.getItem(key);
  return raw ? (JSON.parse(raw) as T) : undefined;
};
const write = (key: string, value: unknown) =>
  sessionStorage.setItem(key, JSON.stringify(value));
const land = (target: string) => {
  write(FIXTURE_KEYS.landed, target);
  location.assign(`${location.pathname}?page=landed`);
};

const auth = createFakeAuth(
  read<FakeAuthWorld>(FIXTURE_KEYS.auth) ?? {
    ...defaultFakeAuthWorld(),
    ...read<Partial<FakeAuthWorld>>(FIXTURE_KEYS.seed),
  },
  {
    onChange: (world) => write(FIXTURE_KEYS.auth, world),
    ssoEmail: sessionStorage.getItem(FIXTURE_KEYS.ssoEmail) ?? undefined,
    // The identity provider returns to the same page with a session code;
    // `?sso=cookie` models hosted web instead, where cookies are already set.
    ssoRedirect: async (provider, _intent, email) => {
      if (params.sso === 'cookie') {
        auth.update((draft) => {
          draft.accounts[email] ??= { tutorialComplete: false };
          draft.user = {
            id: `macro|${email}`,
            email,
            tutorialComplete: draft.accounts[email].tutorialComplete,
            isAgent: false,
          };
        });
        location.assign(location.href);
      } else {
        const token = `${provider}-${Date.now()}`;
        auth.update((draft) => {
          draft.sessionTokens[token] = email;
        });
        location.assign(`${location.pathname}?page=${page}&token=${token}`);
      }
      await new Promise(() => {});
    },
    sessionLatencyMs: latencyMs,
    verifyLatencyMs,
  }
);
// A verified code can precede a failed local cache/session cleanup. Keep the
// mounted view signed out until completion succeeds, as the real identity gate does.
if (params.cleanupFailure === 'once') {
  const session = auth.context.session;
  const completeLogin = auth.context.completeLogin;
  const verifyEmailCode = auth.context.verifyEmailCode;
  const sendEmailCode = auth.context.sendEmailCode;
  const consumed = new Set<string>();
  auth.context.verifyEmailCode = async (input) => {
    if (consumed.has(input.email)) return { t: 'invalid-code' };
    const result = await verifyEmailCode(input);
    if (result.t === 'verified') consumed.add(input.email);
    return result;
  };
  auth.context.sendEmailCode = async (input) => {
    const result = await sendEmailCode(input);
    if (result.t === 'code-sent') consumed.delete(input.email);
    return result;
  };
  const [ready, setReady] = createSignal(false);
  let failed = false;
  auth.context.session = () => (ready() ? session() : { t: 'signed-out' });
  auth.context.completeLogin = async () => {
    if (!failed) {
      failed = true;
      auth.context.notifyFailure('Local cleanup failed. Try signing in again.');
      throw new Error('Injected login cleanup failure');
    }
    await completeLogin();
    setReady(true);
  };
}
write(FIXTURE_KEYS.auth, structuredClone(unwrap(auth.world)));

/** The onboarding backend, which sees the account auth just signed in. */
function createOnboardingFor(user: AuthUser) {
  const fake = createFakeOnboarding(
    read<Parameters<typeof createFakeOnboarding>[0]>(
      FIXTURE_KEYS.onboarding
    ) ?? {
      viewer: {
        id: user.id,
        email: user.email ?? '',
        tutorialComplete: user.tutorialComplete,
        licensed: false,
      },
      inboxesToConnect: user.email ? [user.email] : [],
    },
    {
      onChange: (world) => write(FIXTURE_KEYS.onboarding, world),
      roundTrip: async (apply) => {
        apply();
        location.reload();
        await new Promise(() => {});
      },
      latencyMs,
    }
  );
  write(FIXTURE_KEYS.onboarding, structuredClone(unwrap(fake.world)));
  return fake;
}

declare global {
  interface Window {
    authFixture: {
      auth: () => FakeAuthWorld;
      calls: () => string[];
    };
  }
}
window.authFixture = {
  auth: () => structuredClone(unwrap(auth.world)),
  calls: auth.calls,
};

/** Desktop first-run users continue into onboarding; everyone else enters the app. */
function SignedIn(props: { user: AuthUser }) {
  const onboarding = createOnboardingFor(props.user);
  return (
    <Show when={!props.user.tutorialComplete} fallback={<EnterApp />}>
      <OnboardingProvider value={onboarding.context}>
        <OnboardingFlowView
          next={undefined}
          checkoutReturn={undefined}
          onNavigate={land}
          onRedirect={(url) => {
            location.assign(url);
            return 'page-leaving';
          }}
          onSignedOut={() => land('/login')}
          renderInviteOffer={renderInviteOfferStub}
        />
      </OnboardingProvider>
    </Show>
  );
}

function EnterApp() {
  onMount(() => land('/'));
  return null;
}

/** The signed-out slides only read presentation state; nothing to persist. */
function SignupJourney(props: Parameters<typeof SignupJourneyView>[0]) {
  return (
    <OnboardingProvider value={createFakeOnboarding({ viewer: null }).context}>
      <SignupJourneyView {...props} />
    </OnboardingProvider>
  );
}

function Fixture() {
  return (
    <AuthProvider value={auth.context}>
      <Switch>
        <Match when={page === 'landed'}>
          <main data-testid="landed" class="p-8 text-ink">
            Entered Macro at {read<string>(FIXTURE_KEYS.landed)}
          </main>
        </Match>
        <Match when={true}>
          <AuthView
            intent={page === 'signup' ? 'signup' : 'login'}
            showApple={params.apple !== undefined}
            // On, as in dev builds; `?microsoft=off` is the production default.
            showMicrosoft={params.microsoft !== 'off'}
            compact={false}
            initialEmail={params.email}
            token={sessionTokenParam(params.token)}
            ssoFallbackNotice={ssoFallbackNotice(params.sso_error)}
            signupJourney={
              page === 'signup'
                ? (slots) => <SignupJourney {...slots} />
                : undefined
            }
            onSignIn={() => location.assign(`${location.pathname}?page=login`)}
            pending={
              page === 'signup' ? () => <OnboardingPendingView /> : undefined
            }
            signedIn={(user) => <SignedIn user={user()} />}
          />
        </Match>
      </Switch>
      <div
        role="status"
        aria-label="Notifications"
        class="fixed top-4 left-1/2 z-[2000] -translate-x-1/2 text-sm text-ink"
      >
        <For each={auth.notifications()}>
          {(message) => <p class="rounded bg-input px-3 py-2">{message}</p>}
        </For>
      </div>
    </AuthProvider>
  );
}

render(() => <Fixture />, document.getElementById('root')!);
