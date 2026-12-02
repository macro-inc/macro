import { t } from '@app/lib/i18n';
import { getDisplayNameParts, tryMacroId } from '@core/user';
import { useAgentOwnerId } from '@queries/team-agents/agent-owner';
import { cn, Tooltip } from '@ui';
import { Show } from 'solid-js';

/**
 * Marks a name as an agent rather than a person. Given the account, an agent
 * teammate's tag names whose it is: "Wolf's Agent".
 */
export function AgentTag(props: { userId?: string; class?: string }) {
  const ownerId = useAgentOwnerId(() => props.userId);
  const ownerName = () => {
    const id = ownerId();
    if (!id) return '';
    const parts = getDisplayNameParts(tryMacroId(id));
    // Someone who never set a name shows as their address: use its name part.
    return parts.firstName || parts.fullName.split('@')[0] || '';
  };
  const label = () =>
    ownerName()
      ? t('agentSetup.ownedTag', { owner: ownerName() })
      : t('agentSetup.tag');

  return (
    <span
      data-agent-tag
      class={cn(
        'inline-flex min-w-0 shrink items-center rounded-full bg-hover px-1.5 py-0.5',
        'text-xs font-medium leading-none text-ink-muted',
        props.class
      )}
    >
      <Show when={ownerName()} fallback={label()}>
        {/* A long name is cut; the whole tag is on hover. */}
        <Tooltip label={label()} as="span" class="min-w-0">
          <span class="block max-w-48 truncate">{label()}</span>
        </Tooltip>
      </Show>
    </span>
  );
}
