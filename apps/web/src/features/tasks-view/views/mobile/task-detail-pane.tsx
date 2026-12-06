import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import { Property } from '@property';
import { PeopleAndAgentsEditorProvider } from '@property/agent-field/people-and-agents-editor';
import type { ParentProps } from 'solid-js';

/**
 * A task in touch Tasks opens its Assignees and Agent in the
 * People-and-Agents touch sheet, as on a standalone task.
 */
export function MobileTaskEditors(props: ParentProps) {
  return (
    <PeopleAndAgentsEditorProvider editor={Property.SheetEditor}>
      {props.children}
    </PeopleAndAgentsEditorProvider>
  );
}

/**
 * A task in touch Tasks: the task's own mobile header, as a standalone task
 * has, in the pane's top bar, with its touch editors (`MobileTaskEditors`).
 */
export function MobileTaskDetailPane(props: ParentProps) {
  return (
    <MobileTaskEditors>
      <SplitHeaderScope.Pane>{props.children}</SplitHeaderScope.Pane>
    </MobileTaskEditors>
  );
}
