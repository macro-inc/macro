import { t } from '@app/lib/i18n';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import type { BadgeSize, BadgeVariant } from '@ui';
import { cn } from '@ui';
import { Show } from 'solid-js';
import { type PropertyEditorSection, useProperty } from '../core/context';
import { PropertyCaret } from '../extractors/PropertyCaret';
import { propertyPillClasses } from '../extractors/property-pill-classes';
import { usePropertyUserDisplay } from '../hooks/usePropertyUserDisplay';
import { AgentPortrait } from './AgentPortrait';
import type { AgentAssigneeHost } from './agent-assignee';

type AgentPillStyle = {
  variant?: BadgeVariant;
  size?: BadgeSize;
  class?: string;
};

/**
 * Opens the Assignees menu at its Agents section, from a pill inside the
 * property's `Property.Root`.
 */
function useOpenAtAgents(section: PropertyEditorSection) {
  const ctx = useProperty();
  const readOnly = () => !ctx.canEdit() || ctx.property().isMetadata;
  const open = (event: MouseEvent & { currentTarget: HTMLElement }) => {
    event.stopPropagation();
    if (readOnly()) return;
    if (ctx.onEdit) ctx.onEdit(ctx.property(), event.currentTarget);
    else ctx.openEditor(event.currentTarget, section);
  };
  return { readOnly, open };
}

/**
 * The agent assigned to a task or project, as its own pill after the people:
 * "<agent> works automatically" (a project's: "project agent"), the second
 * part muted. It opens the Assignees menu at Agents.
 */
export function AgentPill(
  props: AgentPillStyle & {
    agentId: string;
    host: AgentAssigneeHost;
    /**
     * Shows the agent's whole name and leaves the role to screen readers,
     * for a row too narrow for both (the Properties panel).
     */
    nameOnly?: boolean;
  }
) {
  const display = usePropertyUserDisplay(() => props.agentId);
  // Changing the agent opens the whole menu at Agents, where the people are
  // too and the current agent can be unchecked.
  const { readOnly, open } = useOpenAtAgents('agents');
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
      {/* The same avatar the people pill gives a person beside it. */}
      <AgentPortrait
        id={props.agentId}
        name={display.knownName()}
        photoUrl={display.photoUrl()}
      />
      <Show
        when={!props.nameOnly}
        fallback={
          <span class="min-w-0 truncate text-ink">
            {display.name()}
            <span class="sr-only"> {role()}</span>
          </span>
        }
      >
        {/* In a narrow row the role gives way before the agent's name. */}
        <span class="inline-flex min-w-0 items-baseline gap-1.5">
          <span class="max-w-[min(10rem,70%)] shrink-0 truncate text-ink">
            {display.name()}
          </span>
          <span class="min-w-0 truncate text-ink-muted">{role()}</span>
        </span>
      </Show>
      <PropertyCaret />
    </button>
  );
}

/**
 * The empty agent slot for someone who can edit: a dashed "Assign to agent"
 * pill that opens the Assignees menu listing agents alone. Nothing for a
 * viewer.
 */
export function AssignToAgentPill(
  props: AgentPillStyle & {
    /** The sparkle's size, matching the row's other pill icons. */
    iconClass?: string;
  }
) {
  // Assigning one opens a menu of the agents alone.
  const { readOnly, open } = useOpenAtAgents('agents-only');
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
            class: cn('border-dashed', props.class),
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
