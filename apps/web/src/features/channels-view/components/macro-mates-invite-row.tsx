import { ViewSidebar } from '@app/components/view-shell';
import { t } from '@app/lib/i18n';
import PlusIcon from '@icon/system/regular/plus.svg';
import { cn } from '@ui';

/**
 * What a viewer with no Macro mates sees in their place, in Chat and in the
 * Agents sidebar: one sidebar row, a dashed circle with + and "Invite your
 * first agent", that opens the agent creator.
 */
export function MacroMatesInviteRow(props: {
  onInvite: () => void;
  class?: string;
}) {
  return (
    <ViewSidebar.Item
      class={cn('shrink-0 gap-2.5', props.class)}
      onClick={() => props.onInvite()}
      data-teammate-agents-empty=""
    >
      <span
        aria-hidden="true"
        class="flex size-6 shrink-0 items-center justify-center rounded-full border border-dashed border-edge text-ink-extra-muted"
      >
        <PlusIcon class="size-3.5" />
      </span>
      <span class="min-w-0 truncate">
        {t('teamAgents.railInviteFirstAgent')}
      </span>
    </ViewSidebar.Item>
  );
}
