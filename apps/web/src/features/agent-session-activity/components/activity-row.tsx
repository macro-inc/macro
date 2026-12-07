import { t } from '@app/lib/i18n';
import { Skeleton } from '@ui/components/Skeleton';
import type { JSX } from 'solid-js';
import { Show } from 'solid-js';

export type ActivityRowProps = {
  name: string;
  /** The name is still resolving: a line stands in for it. */
  nameLoading?: boolean;
  icon: JSX.Element;
  /** The latest step, shown under the name. */
  latest: string;
  time: string;
  unseen: boolean;
  /** Absent when the item can't be opened (no access, unknown kind). */
  onOpen?: (event: MouseEvent) => void;
  ref?: (element: HTMLDivElement) => void;
};

/** One item the agent changed: its name, its latest step, and when. */
export function ActivityRow(props: ActivityRowProps) {
  return (
    <div
      ref={props.ref}
      data-agent-activity-item
      class="rounded-lg not-touch:hover:bg-hover not-touch:focus-within:bg-hover"
    >
      <button
        type="button"
        class="flex w-full min-w-0 items-start gap-2 rounded-lg px-2 py-1.5 text-left outline-none focus-visible:outline-2 focus-visible:outline-accent touch:min-h-11 disabled:cursor-default"
        disabled={!props.onOpen}
        onClick={(event) => props.onOpen?.(event)}
      >
        <span class="flex h-4.5 shrink-0 items-center">{props.icon}</span>
        <span class="flex min-w-0 flex-1 flex-col">
          <Show
            when={!props.nameLoading}
            fallback={
              <Skeleton.Root label={t('common.loading')}>
                <Skeleton.Line width={96} class="text-[13px] leading-[18px]" />
              </Skeleton.Root>
            }
          >
            <span class="truncate text-[13px] leading-[18px] font-medium text-ink">
              {props.name}
            </span>
          </Show>
          <span class="flex min-w-0 gap-1.5 text-[11.5px] leading-4 text-ink-subtle">
            <span class="min-w-0 truncate">{props.latest}</span>
            <span class="hidden shrink-0 tabular-nums touch:inline">
              {props.time}
            </span>
          </span>
        </span>
        <span class="flex h-4.5 shrink-0 items-center gap-1.5 text-[11.5px] tabular-nums text-ink-subtle">
          <Show when={props.unseen}>
            <span
              class="size-1.5 rounded-full bg-accent"
              role="img"
              aria-label={t('agentWork.unseenActivity')}
            />
          </Show>
          <span class="touch:hidden">{props.time}</span>
        </span>
      </button>
    </div>
  );
}
