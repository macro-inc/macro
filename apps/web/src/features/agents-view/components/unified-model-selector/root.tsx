import type { CatalogModelOption } from '@core/component/AI/component/input/modelCatalog';
import type { ModelSpeed } from '@core/component/AI/constant/speed';
import { createContext, type JSX, useContext } from 'solid-js';
import type {
  EffortChoice,
  SelectSessionConfigOption,
} from '../../../block-agent/state/session-config';
import type { AgentsMode } from '../../core/mode';
import type { RosterAgent } from '../../core/roster';

export type SelectorActionResult = void | boolean | Promise<void | boolean>;

/**
 * The saved default for the composer's mode, shown at the foot of the card in
 * new-conversation hosts only: `unset` invites saving one, `current` names it,
 * `swapped` offers to go back or save the new choice, and `unavailable` says
 * why the default isn't the one starting.
 */
export type SelectorDefaultsState = {
  mode: AgentsMode;
  status: 'unset' | 'current' | 'swapped' | 'unavailable';
  /** The default's name, as the trigger would show it. */
  label?: string;
  /** Why the default can't start as saved. */
  notice?: string;
  /** The default's model needs a paid plan. */
  needsPlan?: boolean;
  onSetDefault: () => SelectorActionResult;
  onUseDefault: () => void;
  onOpenSettings: () => void;
  onUpgrade: () => void;
};
export type UnifiedModelSelectorState = {
  /** The concrete model the choice runs on: the trigger's name, logo and capabilities. */
  model?: string;
  /**
   * The choice as the host keeps it, which the list checks: a release
   * channel (`channel:<id>`, its Suggested row) or a pinned model id (its All
   * models row). Defaults to {@link model}.
   */
  selection?: string;
  models: CatalogModelOption[];
  /** Macro's catalog remains available while a custom agent is selected. */
  suggestedModels: CatalogModelOption[];
  suggestedDisabled?: boolean;
  suggestedSelected?: boolean;
  agent?: RosterAgent;
  modelKept?: boolean;
  onKeepModel?: (keep: boolean) => void;
  agents?: RosterAgent[];
  /** Model-only target editors show the override alongside the selected agent. */
  showModelLabel?: boolean;
  /**
   * Open on the model and agent list instead of the card, for hosts that
   * only choose (a saved default), with no effort or speed to set. Such a
   * list shows no Recent models, so it leads with the release channels.
   */
  openOnList?: boolean;
  recentModelIds?: readonly string[];
  recentAgentIds?: readonly string[];
  loading?: boolean;
  disabled?: boolean;
  effort?: SelectSessionConfigOption;
  effortValue?: string;
  /** Advertised model default, separate from the running session's current value. */
  defaultEffortValue?: string;
  effortDisabled?: boolean;
  speeds?: readonly string[];
  /** Discovered speed tiers for each Suggested model; absent means unknown. */
  suggestedSpeeds?: Readonly<Record<string, readonly string[]>>;
  suggestedHarness?: string;
  speedValue?: string;
  onModel: (model: string) => SelectorActionResult;
  onSuggestedModel?: (model: string) => SelectorActionResult;
  onAgent?: (agent: RosterAgent) => SelectorActionResult;
  onConnect?: (agent: RosterAgent) => void;
  onCreate?: () => void;
  onEffort: (choice: EffortChoice) => void;
  onSpeed: (value: ModelSpeed) => void;
  /** New-conversation hosts show and change the saved default from the card. */
  defaults?: SelectorDefaultsState;
  onCloseAutoFocus?: (event: Event) => void;
  onOpenChange?: (open: boolean) => void;
  /** Includes the exit transition and final focus restoration. */
  onFocusScopeChange?: (active: boolean) => void;
};

const Context = createContext<UnifiedModelSelectorState>();
export function UnifiedModelSelectorRoot(props: {
  state: UnifiedModelSelectorState;
  children: JSX.Element;
}) {
  return (
    <Context.Provider value={props.state}>{props.children}</Context.Provider>
  );
}
export function useUnifiedModelSelector() {
  const state = useContext(Context);
  if (!state) throw new Error('UnifiedModelSelectorRoot is required');
  return state;
}
