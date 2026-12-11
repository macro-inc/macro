import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, on } from 'solid-js';
import { GoogleAccountsStep } from '../components/google-accounts-step';
import { useOnboardingContext } from '../context/onboarding-context';
import type { SignupProvider } from '../core/signup-draft';
import { createEmailAccounts } from '../primitives/email-accounts';

/** Connect Google, Outlook, or IMAP accounts. On web OAuth is a full-page
 * redirect; the flow's persisted step brings the user back here. */
export function EmailStep(props: {
  mode: 'work' | 'personal';
  /** The provider that just created the account, read once after sign-up. */
  signupProvider?: SignupProvider;
  /** Clears the one-shot signup provider once chaining or a manual pick runs. */
  onSignupChained?: () => void;
  onContinue: () => void;
  onSkip: () => void;
}) {
  const context = useOnboardingContext();
  const inboxes = createEmailAccounts(context, context.createEmailAccounts());
  const suggestedImapAddress = context.createImapSuggestion();
  const outlookAvailable = context.createOutlookAvailability();
  const offerOutlook = () => props.mode === 'work' && outlookAvailable();

  // A Microsoft sign-up continues straight into Outlook consent, as Google
  // sign-up already connects Gmail. An email-code sign-in whose verified
  // address can connect via IMAP similarly opens the prefilled IMAP setup
  // modal and pulls server metadata. Declining or cancelling lands back here,
  // where the account stays usable and Skip still works.
  let chained = false;
  const markChained = () => {
    chained = true;
    props.onSignupChained?.();
  };
  createEffect(
    on(
      () => {
        if (
          props.mode !== 'work' ||
          inboxes.accounts().t !== 'ready' ||
          inboxes.primary() !== undefined ||
          inboxes.connecting() !== undefined
        )
          return undefined;
        if (props.signupProvider === 'microsoft' && offerOutlook())
          return { provider: 'microsoft' as const };
        const imapAddress = suggestedImapAddress();
        if (props.signupProvider === 'email_code' && imapAddress)
          return { provider: 'imap' as const, emailAddress: imapAddress };
        return undefined;
      },
      (target) => {
        if (!target || chained) return;
        markChained();
        fireAndForget(
          inboxes.connect('work', target.provider, target.emailAddress),
          'onboarding'
        );
      }
    )
  );

  return (
    <GoogleAccountsStep
      mode={props.mode}
      accountEmail={inboxes.primary()?.address}
      workConnected={inboxes.primary() !== undefined}
      personalEmail={inboxes.secondary()?.address}
      connecting={inboxes.connecting()}
      googleConnecting={inboxes.connectingProvider() === 'google'}
      microsoftConnecting={inboxes.connectingProvider() === 'microsoft'}
      imapConnecting={inboxes.connectingProvider() === 'imap'}
      loading={inboxes.accounts().t === 'loading'}
      error={
        inboxes.accounts().t === 'error'
          ? "Couldn't load your connected accounts."
          : undefined
      }
      onRetry={inboxes.retry}
      onConnectWork={() => {
        markChained();
        fireAndForget(inboxes.connect('work', 'google'), 'onboarding');
      }}
      onConnectMicrosoft={
        offerOutlook()
          ? () => {
              markChained();
              fireAndForget(inboxes.connect('work', 'microsoft'), 'onboarding');
            }
          : undefined
      }
      imapAddress={props.mode === 'work' ? suggestedImapAddress() : undefined}
      onChooseAccount={() => {
        markChained();
        fireAndForget(inboxes.connect('work'), 'onboarding');
      }}
      onConnectImap={() => {
        markChained();
        fireAndForget(
          inboxes.connect('work', 'imap', suggestedImapAddress()),
          'onboarding'
        );
      }}
      onConnectPersonal={() =>
        fireAndForget(inboxes.connect('personal'), 'onboarding')
      }
      onContinue={props.onContinue}
      onSkip={() => {
        markChained();
        props.onSkip();
      }}
    />
  );
}
