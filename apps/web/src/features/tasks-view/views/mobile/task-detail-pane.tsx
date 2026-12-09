import { SplitHeaderScope } from '@components/app/SplitHeaderScope';
import { Property } from '@property';
import { AssigneeEditorProvider } from '@property/agent-assignee/assignee-editor-context';
import type { ParentProps } from 'solid-js';

/**
 * A task in touch Tasks: the task's own mobile header, as a standalone task
 * has, in the pane's top bar. Its Assignees menu is the touch sheet, as on a
 * standalone task.
 */
export function MobileTaskDetailPane(props: ParentProps) {
  return (
    <AssigneeEditorProvider editor={Property.SheetEditor}>
      <SplitHeaderScope.Pane>{props.children}</SplitHeaderScope.Pane>
    </AssigneeEditorProvider>
  );
}
