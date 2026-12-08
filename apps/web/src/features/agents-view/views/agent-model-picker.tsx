import {
  resolveSelection,
  selectionForModel,
} from '@core/component/AI/constant/model-channels';
import { modelLabel } from '@core/component/AI/constant/model-label';
import { createMemo } from 'solid-js';
import { MACRO_PERSONA_ID, type RosterAgent } from '../core/roster';
import { UnifiedModelSelector } from '../model-selector';
import { createComposerModels } from '../queries/composer-models';

/** Model-only hosts retain their draft/target ownership and omit effort and speed. */
export function AgentModelPicker(props: {
  agents: RosterAgent[];
  selected?: RosterAgent;
  /** The host's choice: a release channel (`channel:<id>`) or a model id. */
  modelOverride?: string;
  /**
   * Hand back the model a picked channel stands for now instead of the
   * channel, for choices saved where nothing resolves a channel later
   * (routine targets run on the server).
   */
  resolveChannels?: boolean;
  loading: boolean;
  /** Open straight on the model and agent list; see `openOnList`. */
  openOnList?: boolean;
  onSelect: (agent: RosterAgent, model?: string) => void;
  onConnect: (agent: RosterAgent) => void;
  onCreate: () => void;
}) {
  const selectedCatalog = createComposerModels(() => props.selected);
  const macro = () =>
    props.agents.find((agent) => agent.id === MACRO_PERSONA_ID);
  const macroCatalog = createComposerModels(macro);
  const models = createMemo(() =>
    selectedCatalog.models().map((option) => ({
      id: option.id,
      label: modelLabel(option.id, option.name, option.description),
      group: option.group ?? undefined,
    }))
  );
  const suggestedModels = createMemo(() =>
    (macro() ? macroCatalog.models() : selectedCatalog.models()).map(
      (option) => ({
        id: option.id,
        label: modelLabel(option.id, option.name, option.description),
        group: option.group ?? undefined,
      })
    )
  );

  /** The concrete model the choice runs on now, for the trigger's name and logo. */
  const model = () =>
    resolveSelection(props.modelOverride, selectedCatalog.models()) ??
    props.selected?.defaultModel ??
    selectedCatalog.currentModel();
  // A host that saves resolved ids never holds a channel, so its newest
  // release reads as the row of the channel it was picked from.
  const selection = () => {
    if (props.modelOverride && !props.resolveChannels)
      return props.modelOverride;
    const current = model();
    // Read against the selected agent's own list (Cursor's for Cursor).
    return current ? selectionForModel(current, models()) : undefined;
  };
  const picked = (choice: string, catalog: readonly { id: string }[]) =>
    props.resolveChannels ? resolveSelection(choice, catalog) : choice;

  return (
    <UnifiedModelSelector
      state={{
        agent: props.selected,
        showModelLabel: true,
        openOnList: props.openOnList,
        agents: props.agents.filter((agent) => agent.id !== MACRO_PERSONA_ID),
        model: model(),
        selection: selection(),
        models: models(),
        suggestedModels: suggestedModels(),
        suggestedSelected: props.selected?.id === MACRO_PERSONA_ID,
        suggestedDisabled: Boolean(
          (macro() ?? props.selected)?.unavailableReason
        ),
        loading: props.loading,
        onModel: (choice) => {
          const model = picked(choice, selectedCatalog.models());
          if (!props.selected || !model) return false;
          props.onSelect(props.selected, model);
          return true;
        },
        onSuggestedModel: (choice) => {
          const agent = macro() ?? props.selected;
          const model = picked(
            choice,
            macro() ? macroCatalog.models() : selectedCatalog.models()
          );
          if (!agent || agent.unavailableReason || !model) return false;
          props.onSelect(agent, model);
          return true;
        },
        onAgent: (agent) => props.onSelect(agent),
        onConnect: props.onConnect,
        onCreate: props.onCreate,
        onEffort: () => {},
        onSpeed: () => {},
      }}
    />
  );
}
