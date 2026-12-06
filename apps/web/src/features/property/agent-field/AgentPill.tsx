import { t } from '@app/lib/i18n';
import SparkleIcon from '@icon/system/regular/sparkle.svg';
import { type BadgeSize, type BadgeVariant, cn } from '@ui';
import { Show } from 'solid-js';
import { useProperty } from '../core/context';
import { Property } from '../property';
import { hasValue } from '../utils';

type AgentPillProps = {
  /** A project's agent says it is the project's, a task's that it works. */
  onProject: boolean;
  /** The row's pill look, as its other property pills have. */
  variant?: BadgeVariant;
  size?: BadgeSize;
  class?: string;
  iconClass?: string;
};

/**
 * An item's Agent as a property pill like the others in its row: the agent's
 * avatar and name, then muted "works automatically" ("project agent" on a
 * project). Empty, it is a dashed "Assign to agent" pill for someone who can
 * edit, and nothing for anyone else. Either opens the People-and-Agents menu
 * at its Agents section.
 */
export function AgentPill(props: AgentPillProps) {
  const ctx = useProperty();
  const assigned = () => hasValue(ctx.property());
  return (
    <Show when={assigned() || ctx.canEdit()}>
      <Show
        when={assigned()}
        fallback={
          <Property.Pill
            size={props.size}
            variant="ghost"
            aria-label={t('agentField.assignToAgent')}
            class={cn(
              'gap-1 border border-dashed border-edge text-ink-muted',
              props.class
            )}
          >
            <SparkleIcon class={cn('size-3 shrink-0', props.iconClass)} />
            <span class="truncate">{t('agentField.assignToAgent')}</span>
          </Property.Pill>
        }
      >
        <Property.Pill
          size={props.size}
          variant={props.variant ?? 'outline'}
          class={cn('gap-1', props.class)}
        >
          <Property.Icon property={ctx.property()} />
          <Property.Text
            property={ctx.property()}
            class="min-w-0 max-w-40 text-ink"
          />
          <span class="ml-0.5 shrink-0 text-ink-muted">
            {props.onProject
              ? t('agentField.projectAgent')
              : t('agentField.worksAutomatically')}
          </span>
          <Property.Caret />
        </Property.Pill>
      </Show>
    </Show>
  );
}
