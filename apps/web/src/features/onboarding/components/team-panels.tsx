import CheckIcon from '@icon/system/regular/check.svg';
import LinkIcon from '@icon/system/regular/link.svg';
import { Button } from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import { For, Show } from 'solid-js';
import type { TeamInvite } from '../context/onboarding-context';
import { ContinueButton, SecondaryButton, SkipButton } from './controls';

/** Already on a team — auto-joined by domain, or just created/joined here. */
export function OnTeamPanel(props: {
  name: string;
  /** Teammates just emailed from this step; asks for a heads-up when > 0. */
  invited?: number;
  finishing: boolean;
  copyingLink: boolean;
  /** The link was just copied: the copy button shows a check. */
  copiedLink?: boolean;
  onCopyLink: () => void;
  onContinue: () => void;
}) {
  return (
    <div class="flex flex-col gap-3">
      <div class="flex flex-col items-center gap-2 py-4 text-center">
        <span class="flex size-10 items-center justify-center rounded-full bg-success-bg text-success">
          <CheckIcon class="size-5" />
        </span>
        <p class="text-sm font-medium text-ink">You're on {props.name}</p>
        {/* Copy must stay true for auto-join, invite-accept, and the
            optimistic mid-create flash alike. */}
        <Show
          when={(props.invited ?? 0) > 0}
          fallback={
            <p class="max-w-xs text-xs text-ink-muted leading-snug">
              Your team is set up — everything your teammates bring into Macro
              is shared with you.
            </p>
          }
        >
          <p class="max-w-xs text-xs text-ink-muted leading-snug">
            {props.invited === 1
              ? 'Invite sent. Give your teammate a heads-up: send them the invite link in Slack or a text so they know to look for the email.'
              : `Invites sent to ${props.invited} teammates. Give them a heads-up: send the invite link in Slack or a text so they know to look for the email.`}
          </p>
        </Show>
      </div>
      <ContinueButton
        label={props.finishing ? 'Opening your workspace…' : 'Continue'}
        disabled={props.finishing}
        onClick={props.onContinue}
        secondary={
          <SecondaryButton
            label="Copy invite link"
            icon={<LinkIcon class="size-5 shrink-0" aria-hidden="true" />}
            copied={props.copiedLink ?? false}
            disabled={props.copyingLink || props.finishing}
            onClick={props.onCopyLink}
          />
        }
      />
    </div>
  );
}

/** Pending team invites — join one and move on. */
export function InvitesPanel(props: {
  invites: readonly TeamInvite[];
  joining: boolean;
  onJoin: (inviteId: string) => void;
  onSkip: () => void;
}) {
  return (
    <div class="flex flex-col gap-3">
      <For each={props.invites}>
        {(invite) => (
          <div class="flex items-center gap-2.5 rounded-lg border border-edge bg-surface px-4 py-3 text-sm">
            <span class="min-w-0 truncate text-ink">
              {invite.invitedBy} invited you to their team
            </span>
            <Button
              variant="primary"
              size="sm"
              class="ml-auto shrink-0"
              disabled={props.joining}
              onClick={() => props.onJoin(invite.id)}
            >
              Join
            </Button>
          </div>
        )}
      </For>
      <SkipButton disabled={props.joining} onClick={props.onSkip} />
    </div>
  );
}

/** The team panel while it loads; `message` names the wait for assistive tech. */
export function TeamStatus(props: { message: string }) {
  return (
    <Skeleton.Root
      label={props.message}
      class="flex flex-col items-center gap-3"
    >
      <Skeleton.Line size="lg" width={200} />
      <span class="flex w-full flex-col gap-2">
        <Skeleton.Box radius="full" class="h-10 w-full" />
        <Skeleton.Box radius="full" class="h-10 w-full" />
        <Skeleton.Box radius="full" class="h-10 w-full" />
      </span>
    </Skeleton.Root>
  );
}

export function TeamLoadError(props: { onRetry: () => void }) {
  return (
    <p role="alert" class="text-center text-sm text-ink-muted">
      Couldn't load your team.{' '}
      <button type="button" class="underline" onClick={props.onRetry}>
        Try again
      </button>
    </p>
  );
}
