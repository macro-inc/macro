import { t } from '@app/lib/i18n';
import type { JSX } from 'solid-js';
import { CreatorSteps } from '../components/creator-steps';
import { type AgentCreatorModel, CreatorForm } from './shared/creator-form';

/**
 * The creator as a DM with the agent being invited: the start of the
 * conversation (its face and name) where messages will be, and the current
 * step where the composer will be. Add turns it into the agent's DM.
 */
export function AgentCreatorConversation(props: {
  model: AgentCreatorModel;
  name: string;
  face: JSX.Element;
}) {
  return (
    <div
      data-agent-creator
      class="relative flex size-full min-h-0 flex-col panel"
    >
      <div class="flex min-h-0 grow flex-col overflow-y-auto touch:pt-(--mobile-content-inset-top)">
        <div class="grow" />
        <div class="mx-auto flex w-full max-w-xl flex-col items-center gap-2 px-6 py-6 text-center">
          <div class="size-16 shrink-0">{props.face}</div>
          <h2 class="max-w-full truncate text-lg font-semibold text-ink">
            {props.name}
          </h2>
          <p class="max-w-sm text-sm text-pretty text-ink-muted">
            {t('agentCreator.description')}
          </p>
        </div>
      </div>
      <div class="shrink-0 px-3 pb-3 touch:pb-[max(var(--safe-bottom,0px),0.75rem)]">
        <CreatorForm
          model={props.model}
          footerShowsStep
          layout={({ body, footer }) => (
            <div class="mx-auto flex w-full max-w-xl flex-col gap-4 rounded-2xl border border-edge-muted bg-panel p-4 shadow-sm">
              <CreatorSteps step={props.model.creator.state.step} />
              {body}
              {footer}
            </div>
          )}
        />
      </div>
    </div>
  );
}
