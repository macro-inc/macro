import { CommandState } from '@app/features/command/state';
import { useAnalytics } from '@app/lib/analytics/analytics-context';
import type { JSX } from 'solid-js';
import { EntitySelectionToolbarModal } from './EntitySelectionToolbarModal';
import type { EntityData } from './types/entity';

export type EntitySelectionToolbarProps = {
  selected: EntityData[];
  onClear: VoidFunction;
  /** The list the selection is in, where focus goes when the toolbar leaves. */
  list: () => HTMLElement | undefined;
  analyticsSource?: string;
  children?: JSX.Element;
};

export function EntitySelectionToolbar(props: EntitySelectionToolbarProps) {
  const analytics = useAnalytics();

  return (
    <EntitySelectionToolbarModal
      multiSelectEntities={props.selected}
      onClose={props.onClear}
      list={props.list}
      onAction={() => {
        if (props.selected.length === 0) return;
        analytics.track('command_menu_open', {
          from: props.analyticsSource ?? 'entity_list_selection_toolbar',
        });
        CommandState.openForEntityAction(props.selected);
      }}
    >
      {props.children}
    </EntitySelectionToolbarModal>
  );
}
