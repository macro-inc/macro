import { t } from '@app/lib/i18n';
import { inboxIconProps } from '@core/component/inboxIcon';
import { UserIcon } from '@core/component/UserIcon';
import { useEmailLinksContext } from '@core/context/emailLinks';
import { cn } from '@ui';
import { type Accessor, createMemo, type JSX, Show } from 'solid-js';
import { DraftBadge } from '../../components/Badges';
import { Entity } from '../../entity';
import { HitSnippet } from '../../extractors-search/HitSnippet';
import { getSnippetHit } from '../../extractors-search/snippet-entity';
import {
  type EmailEntity,
  type EntityData,
  isEmailEntity,
} from '../../types/entity';

/**
 * Resolves the linked inbox a thread belongs to, but only when the user has
 * more than one accessible inbox (a single inbox needs no attribution) and the
 * thread's link is one the user can see. Returns undefined otherwise — e.g. a
 * thread shared with the user that isn't one of their own/delegated inboxes.
 */
export function useOwningInbox(entity: Accessor<EmailEntity | undefined>) {
  const { links } = useEmailLinksContext();
  return createMemo(() => {
    const linkId = entity()?.linkId;
    if (!linkId) return undefined;
    const availableLinks = links();
    if (availableLinks.length <= 1) return undefined;
    return availableLinks.find((link) => link.id === linkId);
  });
}

/** Keeps inbox attribution reactive when a recycled list row changes entity. */
export function useOwningInboxForEntity(entity: Accessor<EntityData>) {
  return useOwningInbox(() => {
    const current = entity();
    return isEmailEntity(current) ? current : undefined;
  });
}

/**
 * Shows which linked inbox a thread belongs to as the inbox's icon (full
 * address on hover), resolved by email so an own secondary inbox shows its own
 * identity rather than the parent account's.
 */
export function EmailInboxChip(props: { entity: EmailEntity; class?: string }) {
  const inbox = useOwningInbox(() => props.entity);
  return (
    <Show when={inbox()}>
      {(link) => (
        <span
          class={cn('flex shrink-0 items-center', props.class)}
          title={link().email_address}
        >
          <UserIcon
            {...inboxIconProps(link().email_address)}
            photoUrl={link().photo_url ?? undefined}
            size="sm"
            suppressClick
            class="shrink-0"
          />
        </span>
      )}
    </Show>
  );
}

export function EmailIdentity(props: { entity: EmailEntity }) {
  return (
    <>
      {/* A scheduled draft's badge is its send time, in the timestamp slot. */}
      <Show when={props.entity.isDraft && !props.entity.scheduledSendTime}>
        <DraftBadge />
      </Show>
      <span class="truncate min-w-0">
        <Entity.EmailParticipants entity={props.entity} />
      </span>
      <EmailMessageCount count={props.entity.messageCount} />
    </>
  );
}

/** How many messages a thread holds, shown beside its senders once there is
 * more than the one the row previews. */
export function EmailMessageCount(props: { count: number | undefined }) {
  return (
    <Show when={props.count !== undefined && props.count > 1 && props.count}>
      {(count) => (
        <span
          class="shrink-0 font-normal tabular-nums text-ink/50"
          title={t('emailThread.messageCount', { count: count() })}
          aria-label={t('emailThread.messageCount', { count: count() })}
        >
          {count()}
        </span>
      )}
    </Show>
  );
}

function EmailSnippet(props: {
  entity: EmailEntity;
  showHitSnippet: boolean;
  chars: number;
}) {
  return (
    <Show
      when={props.showHitSnippet && getSnippetHit(props.entity)}
      fallback={props.entity.snippet}
    >
      {(hit) => <HitSnippet content={hit().content} chars={props.chars} />}
    </Show>
  );
}

export function EmailNarrowBody(props: {
  entity: EmailEntity;
  chars: number;
  showHitSnippet: boolean;
  setContainerRef: (el: HTMLElement) => void;
  previewLeading?: JSX.Element;
  /** The subject's weight, when the row style sets one; the preview keeps its own. */
  subjectClass?: string;
}) {
  return (
    <Entity.Slot
      placement="body"
      class={cn('flex flex-col pb-2 min-h-[2lh] pr-4', props.subjectClass)}
    >
      <Entity.Title entity={props.entity} />
      <span class="flex min-w-0 items-center gap-1.5">
        {props.previewLeading}
        <span
          ref={props.setContainerRef}
          class="min-w-0 flex-1 truncate font-medium text-ink/50"
        >
          <EmailSnippet
            entity={props.entity}
            showHitSnippet={props.showHitSnippet}
            chars={props.chars}
          />
        </span>
      </span>
    </Entity.Slot>
  );
}

/** The narrow email row's one-line preview. */
export function EmailNarrowSnippet(props: {
  entity: EmailEntity;
  chars: number;
  showHitSnippet: boolean;
  setContainerRef: (el: HTMLElement) => void;
  previewLeading?: JSX.Element;
}) {
  return (
    <Entity.Slot
      placement="body"
      class="ph-no-capture flex min-w-0 items-center gap-1.5 pr-3 pb-2.5"
    >
      {props.previewLeading}
      <span
        ref={props.setContainerRef}
        class="min-w-0 flex-1 truncate text-ink/50"
      >
        <EmailSnippet
          entity={props.entity}
          showHitSnippet={props.showHitSnippet}
          chars={props.chars}
        />
      </span>
    </Entity.Slot>
  );
}

export function EmailWideContent(props: {
  entity: EmailEntity;
  chars: number;
  showHitSnippet: boolean;
  setContainerRef: (el: HTMLElement) => void;
  /** The sender's and subject's weight, when the row style sets one. */
  textClass?: string;
}) {
  return (
    <>
      <span class="w-(--title-width) shrink-0 flex items-center gap-2">
        <span
          class={cn(
            'truncate max-w-32 flex gap-2 items-center',
            props.textClass
          )}
        >
          <EmailIdentity entity={props.entity} />
        </span>
        <EmailInboxChip entity={props.entity} class="ml-auto" />
      </span>
      <span class={cn('truncate', props.textClass)}>
        <Entity.Title entity={props.entity} />
      </span>
      <span
        ref={props.setContainerRef}
        class="text-ink/50 font-medium truncate flex-1"
      >
        <EmailSnippet
          entity={props.entity}
          showHitSnippet={props.showHitSnippet}
          chars={props.chars}
        />
      </span>
    </>
  );
}
