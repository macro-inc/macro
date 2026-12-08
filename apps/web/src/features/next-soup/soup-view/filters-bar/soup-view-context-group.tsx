import type { ListView } from '@app/constants/list-views';
import { GroupDropdown } from '@app/features/next-soup/soup-view/filters-bar/group-dropdown';
import {
  type GroupOptionId,
  TAG_VIEW_GROUP_OPTIONS,
  TASK_GROUP_OPTIONS,
} from '@app/features/next-soup/soup-view/group-options';
import { useSoupView } from '@app/features/next-soup/soup-view/soup-view-context';
import { useSplitPanelOrThrow } from '@components/app/split-layout/layoutUtils';
import type { ButtonVariant } from '@ui';
import { createMemo, createSignal, Show } from 'solid-js';

export const SoupViewContextGroup = (props: {
  grouped?: boolean;
  hideLabel?: boolean;
  variant?: ButtonVariant;
}) => {
  const panel = useSplitPanelOrThrow();
  const { soup } = useSoupView();

  const [groupOpen, setGroupOpen] = createSignal(false);

  const component = createMemo(() => {
    const content = panel.handle.content();
    if (content.type !== 'component') return;
    return content.id;
  });

  const isComponentListView = (listView: ListView) => {
    return component() === listView;
  };

  const value = createMemo(
    (): GroupOptionId =>
      (soup.grouping.activeGroupId() as GroupOptionId) ?? 'none'
  );

  const onChange = (groupOption: GroupOptionId) => {
    if (groupOption === 'none') {
      soup.grouping.setActiveGroupId(undefined);
    } else {
      soup.grouping.setActiveGroupId(groupOption);
      soup.grouping.expandAll();
    }
  };

  return (
    <>
      <Show when={isComponentListView('tasks')}>
        <GroupDropdown
          grouped={props.grouped}
          value={value}
          onChange={onChange}
          options={TASK_GROUP_OPTIONS}
          open={groupOpen()}
          onOpenChange={setGroupOpen}
          hideLabel={props.hideLabel}
          variant={props.variant}
        />
      </Show>
      <Show when={component() === 'tag'}>
        <GroupDropdown
          grouped={props.grouped}
          value={value}
          onChange={onChange}
          options={TAG_VIEW_GROUP_OPTIONS}
          open={groupOpen()}
          onOpenChange={setGroupOpen}
          hideLabel={props.hideLabel}
          variant={props.variant}
        />
      </Show>
    </>
  );
};
