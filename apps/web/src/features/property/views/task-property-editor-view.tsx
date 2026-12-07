import { isMobile } from '@core/mobile/isMobile';
import { type Accessor, Match, Switch } from 'solid-js';
import { Property } from '../property';

/** Only the new dependency picker changes composition between desktop and phone. */
export function TaskDependencyEditorView(props: {
  taskId: string;
  excludedIds: Accessor<ReadonlySet<string>>;
}) {
  return (
    <Switch>
      <Match when={isMobile()}>
        <Property.SheetEditor
          entitySelfFilter={{ entityType: 'TASK', blockId: props.taskId }}
          entityExcludedIds={props.excludedIds}
        />
      </Match>
      <Match when={true}>
        <Property.PopoverEditor
          entitySelfFilter={{ entityType: 'TASK', blockId: props.taskId }}
          entityExcludedIds={props.excludedIds}
        />
      </Match>
    </Switch>
  );
}
