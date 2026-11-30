import { AuthButton } from '@app/features/auth/components/form-fields';
import { MacroMarkTile } from '@app/features/onboarding/components/macro-mark-icon';
import { OnboardingShell } from '@app/features/onboarding/components/onboarding-shell';
import { StepFallback } from '@app/features/onboarding/components/step-fallback';
import SpinnerIcon from '@icon/system/regular/spinner.svg';
import { type JSX, type ParentProps, Show } from 'solid-js';

/**
 * The invite page's frame: the sign-in card's and onboarding's surface,
 * palette and type, so opening an invite, signing in and onboarding read as
 * one flow.
 */
export function InviteFrame(props: ParentProps) {
  return (
    <OnboardingShell>
      <div class="mx-auto flex w-full max-w-sm flex-col items-center text-center">
        {props.children}
      </div>
    </OnboardingShell>
  );
}

/** One answer on the invite page: a heading, what it means, and its actions. */
export function InviteMessage(props: {
  title: JSX.Element;
  body: JSX.Element;
  children?: JSX.Element;
}) {
  return (
    <>
      <MacroMarkTile />
      <h1 class="mt-8 w-full font-[Roboto_Slab_Variable] text-[30px] font-[315] leading-[1.2] tracking-[-.025em] wrap-anywhere [text-wrap:balance] sm:text-[36px]">
        {props.title}
      </h1>
      <p class="mt-4 w-full font-[Inter_Variable] text-sm leading-6 text-ink-muted wrap-anywhere [text-wrap:balance] sm:text-[15px]">
        {props.body}
      </p>
      <Show when={props.children}>
        <div class="mt-9 flex w-full flex-col gap-3">{props.children}</div>
      </Show>
    </>
  );
}

/** An invite action; the first on a card is primary, the rest secondary. */
export function InviteAction(props: {
  label: string;
  secondary?: boolean;
  pending?: boolean;
  disabled?: boolean;
  onClick: () => void;
}) {
  return (
    <AuthButton
      variant={props.secondary ? 'secondary' : 'primary'}
      aria-busy={props.pending || undefined}
      disabled={props.disabled}
      onClick={() => props.onClick()}
    >
      <Show when={props.pending}>
        <SpinnerIcon class="size-5 shrink-0 animate-spin" aria-hidden="true" />
      </Show>
      {props.label}
    </AuthButton>
  );
}

export function InviteLoading() {
  return <StepFallback label="Loading invite" />;
}
