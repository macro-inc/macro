import { formatLocale, t } from '@app/lib/i18n';
import { UserIcon } from '@core/component/UserIcon';
import CaretRightIcon from '@icon/system/regular/caret-right.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import { Button, cn } from '@ui';
import { For, Show } from 'solid-js';

/** A Macro mate as the card shows it: face and name. */
export type MacroMatesCardMate = { userId: string; name: string };

/**
 * The card at the top of the Agents sidebar pointing to Chat's Macro mates,
 * built like the sidebar's routine suggestions card: the first few
 * teammates' faces in an overlapping stack, a title and their names. The
 * whole card opens Chat; for those who can invite, a `+` in the trailing
 * lane (in the caret's place on hover, always on touch) opens the agent
 * creator.
 */
export function MacroMatesCard(props: {
  /** The viewer's Macro mates; the first three show their faces. */
  mates: readonly MacroMatesCardMate[];
  onOpen(): void;
  /** Absent when the viewer can't invite an agent teammate. */
  onInvite?: () => void;
  class?: string;
}) {
  const faces = () => props.mates.slice(0, 3);
  const names = () =>
    props.mates.length > 0
      ? new Intl.ListFormat(formatLocale(), {
          style: 'short',
          type: 'unit',
        }).format(props.mates.map((mate) => mate.name))
      : t('teamAgents.macroMatesCardNone');
  return (
    <div
      class={cn(
        'group/macro-mates-card relative min-w-0 shrink-0',
        props.class
      )}
      data-macro-mates-hint=""
    >
      <button
        type="button"
        class="flex w-full min-w-0 items-center gap-2.5 rounded-xl border border-edge-button bg-control py-2.5 pr-2.5 pl-3 text-left outline-none not-touch:elevated not-touch:hover:overlay-hover focus-visible:ring-2 focus-visible:ring-edge-focus"
        aria-description={t('teamAgents.goToMacroMates')}
        onClick={() => props.onOpen()}
      >
        <Show when={faces().length > 0}>
          <span class="isolate flex shrink-0 items-center" aria-hidden="true">
            <For each={faces()}>
              {(mate, index) => (
                <span
                  class="block size-[18px] overflow-hidden rounded-full shadow-[0_0_0_1.5px_var(--color-control)] not-first:-ml-[5px]"
                  style={{ 'z-index': faces().length - index() }}
                >
                  <UserIcon
                    id={mate.userId}
                    name={mate.name}
                    size="fill"
                    suppressClick
                    showTooltip={false}
                  />
                </span>
              )}
            </For>
          </span>
        </Show>
        <span class="flex min-w-0 flex-1 flex-col gap-0.5">
          <span class="truncate text-sm font-medium text-ink">
            {t('teamAgents.macroMatesMoved')}
          </span>
          <span class="truncate text-xs text-ink-muted">{names()}</span>
        </span>
        <CaretRightIcon
          class={cn(
            'size-3.5 shrink-0 text-ink-extra-muted',
            props.onInvite &&
              'touch:opacity-0 not-touch:group-hover/macro-mates-card:opacity-0 not-touch:group-has-[[data-card-invite]:focus-visible]/macro-mates-card:opacity-0'
          )}
          aria-hidden="true"
        />
      </button>
      <Show when={props.onInvite}>
        {(invite) => (
          <Button
            variant="ghost"
            size="icon-sm"
            data-card-invite
            aria-label={t('teamAgents.railInviteAgent')}
            tooltip={t('teamAgents.railInviteAgent')}
            class="absolute top-1/2 right-1.5 -translate-y-1/2 not-touch:opacity-0 not-touch:group-hover/macro-mates-card:opacity-100 not-touch:focus-visible:opacity-100"
            onClick={() => invite()()}
          >
            <PlusIcon class="size-3.5" aria-hidden="true" />
          </Button>
        )}
      </Show>
    </div>
  );
}
