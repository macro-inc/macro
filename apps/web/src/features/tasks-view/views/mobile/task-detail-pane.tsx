import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import { Property } from '@property';
import { PeopleAndAgentsEditorProvider } from '@property/agent-field/people-and-agents-editor';
import type { ParentProps } from 'solid-js';

/**
 * A task in touch Tasks: the task's own mobile header, as a standalone task
 * has, in the pane's top bar. Its Assignees and Agent open the
 * People-and-Agents touch sheet, as on a standalone task.
 */
export function MobileTaskDetailPane(props: ParentProps) {
  return (
    <PeopleAndAgentsEditorProvider editor={Property.SheetEditor}>
      <SplitHeaderScope.Pane>{props.children}</SplitHeaderScope.Pane>
    </PeopleAndAgentsEditorProvider>
  );
}
