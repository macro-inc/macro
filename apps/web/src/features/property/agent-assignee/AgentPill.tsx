import { t } from '@app/lib/i18n';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import type { BadgeSize, BadgeVariant } from '@ui';
import { cn } from '@ui';
import { Show } from 'solid-js';
import { useProperty } from '../core/context';
import { PropertyCaret } from '../extractors/PropertyCaret';
import { propertyPillClasses } from '../extractors/property-pill-classes';
import { usePropertyUserDisplay } from '../hooks/usePropertyUserDisplay';
import { AgentGlyph } from './AgentGlyph';
import type { AgentAssigneeHost } from './agent-assignee';

type AgentPillStyle = {
  variant?: BadgeVariant;
  size?: BadgeSize;
  class?: string;
  /** The robot's size, matching the row's other pill icons. */
  iconClass?: string;
};

/**
 * Opens the Assignees menu at its Agents section, from a pill inside the
 * property's `Property.Root`.
 */
function useOpenAtAgents() {
  const ctx = useProperty();
  const readOnly = () => !ctx.canEdit() || ctx.property().isMetadata;
  const open = (event: MouseEvent & { currentTarget: HTMLElement }) => {
    event.stopPropagation();
    if (readOnly()) return;
    if (ctx.onEdit) ctx.onEdit(ctx.property(), event.currentTarget);
    else ctx.openEditor(event.currentTarget, 'agents');
  };
  return { readOnly, open };
}

/**
 * The agent assigned to a task or project, as its own pill after the people:
 * "<agent> works automatically" (a project's: "project agent"), the second
 * part muted. It opens the Assignees menu at Agents.
 */
export function AgentPill(
  props: AgentPillStyle & { agentId: string; host: AgentAssigneeHost }
) {
  const display = usePropertyUserDisplay(() => props.agentId);
  const { readOnly, open } = useOpenAtAgents();
  const role = () =>
    props.host === 'INITIATIVE'
      ? t('agentAssignee.projectAgent')
      : t('agentAssignee.worksAutomaticallyRole');
  return (
    <button
      type="button"
      data-slot="agent-pill"
      data-readonly={readOnly() ? '' : undefined}
      aria-disabled={readOnly()}
      class={cn(
        'cursor-default',
        propertyPillClasses({
          variant: props.variant,
          size: props.size,
          readOnly: readOnly(),
          class: props.class,
        })
      )}
      onClick={open}
    >
      <AgentGlyph
        id={props.agentId}
        photoUrl={display.photoUrl()}
        class={props.iconClass}
      />
      <span class="inline-flex min-w-0 items-baseline gap-1.5">
        <span class="min-w-0 max-w-40 truncate">{display.name()}</span>
        <span class="shrink-0 text-ink-muted">{role()}</span>
      </span>
      <PropertyCaret />
    </button>
  );
}

/**
 * The empty agent slot for someone who can edit: a dashed "Assign to agent"
 * pill that opens the Assignees menu at Agents. Nothing for a viewer.
 */
export function AssignToAgentPill(props: AgentPillStyle) {
  const { readOnly, open } = useOpenAtAgents();
  return (
    <Show when={!readOnly()}>
      <button
        type="button"
        data-slot="assign-to-agent"
        class={cn(
          'cursor-default',
          propertyPillClasses({
            variant: 'outline',
            size: props.size,
            class: cn(
              'border border-dashed border-edge-muted text-ink-muted',
              props.class
            ),
          })
        )}
        onClick={open}
      >
        <SparkleIcon
          aria-hidden="true"
          class={cn('size-3 shrink-0', props.iconClass)}
        />
        <span class="truncate">{t('agentAssignee.assignToAgent')}</span>
      </button>
    </Show>
  );
}
