import { ModelIcon } from '@core/component/AI/component/ProviderIcon';
import { catalogModelLabel } from '@core/component/AI/constant/model-label';
import Bolt from '@icon/system/fill/lightning-fill.svg';
import PinFill from '@icon/system/fill/push-pin-fill.svg';
import CaretDown from '@icon/system/regular/caret-down.svg';
import Rocket from '@icon/system/regular/rocket.svg';
import { Show } from 'solid-js';
import { AgentAvatar } from '../../components/AgentGlyph';
import { useUnifiedModelSelector } from '../../components/unified-model-selector/root';
import { speedChoices, speedTier } from '../../core/model-selection';
import { MACRO_PERSONA_ID } from '../../core/roster';

export function UnifiedModelTriggerContent(props: {
  /** Name a selected agent without its model (phones). */
  agentOnly?: boolean;
}) {
  const state = useUnifiedModelSelector();
  const custom = () => state.agent && state.agent.id !== MACRO_PERSONA_ID;
  const model = () =>
    state.models.find((option) => option.id === state.model)?.label ??
    catalogModelLabel(state.model, state.models);
  const label = () => (custom() ? state.agent?.name : model());
  // The agent leads; its model follows as secondary text wherever it fits.
  const showModel = () => custom() && state.model && !props.agentOnly;
  const thinking = () => {
    const effort = state.effort;
    if (!effort || effort.options.length < 2) return;
    const value = state.effortValue ?? effort.currentValue;
    if (
      state.defaultEffortValue !== undefined &&
      value === state.defaultEffortValue
    )
      return;
    return effort.options.find((choice) => choice.value === value)?.name;
  };
  return (
    <span class="flex min-w-0 items-center gap-2">
      <span class="flex min-w-0 items-center gap-1">
        <Show
          when={custom()}
          fallback={<ModelIcon model={state.model} class="size-4 shrink-0" />}
        >
          <AgentAvatar
            agent={state.agent!}
            coder={false}
            class="size-4"
            iconClass="size-3.5"
          />
        </Show>
        <span class="min-w-0 truncate text-ink-muted">{label()}</span>
      </span>
      <Show when={showModel()}>
        {/* Takes only the width the agent's name leaves (no basis of its
            own), so a long model never hides which agent runs the session.
            One line tall: with less room than the model's minimum, the model
            wraps below the zero-width first item and is clipped, leaving the
            agent alone. */}
        <span
          data-trigger-model
          class="flex h-lh min-w-0 flex-1 flex-wrap items-center overflow-hidden text-ink-extra-muted"
        >
          <span class="h-lh w-0" />
          <span class="flex min-w-8 flex-1 basis-0 items-center gap-1">
            <span class="min-w-0 truncate">{model()}</span>
            <Show when={state.modelKept}>
              <PinFill class="size-3.5 shrink-0" />
            </Show>
          </span>
        </span>
      </Show>
      <Show when={thinking()}>
        {/* Beside an agent it gives way first, so the agent stays named. */}
        <span
          class="text-ink-extra-muted"
          classList={{
            'shrink-0': !custom(),
            'min-w-0 shrink-[100] truncate': Boolean(custom()),
          }}
        >
          {thinking()}
        </span>
      </Show>
      <Show
        when={
          speedTier(state.speedValue) !== 'standard' &&
          speedChoices(state.speeds ?? []).some(
            (choice) =>
              choice.value === state.speedValue && choice.tier !== 'standard'
          )
        }
      >
        <span class="flex shrink-0 items-center text-accent">
          <Show
            when={speedTier(state.speedValue) === 'ultrafast'}
            fallback={<Bolt class="size-3.5" />}
          >
            <Rocket class="size-3.5" />
          </Show>
        </span>
      </Show>
      <CaretDown class="size-3.5 shrink-0 text-ink-extra-muted" />
    </span>
  );
}
