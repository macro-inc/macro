import { createContext, type ParentProps, useContext } from 'solid-js';
import type { PopoverEditor } from '../editors/popover/PopoverEditor';

/** An editor component a property pill or row can render. */
export type AssigneeEditorComponent = typeof PopoverEditor;

const AssigneeEditorContext =
  createContext<() => AssigneeEditorComponent | undefined>();

/**
 * The editor the Assignees pills and row open inside a view: a phone view's
 * entry passes `Property.SheetEditor`, so the People and Agents menu is a
 * touch sheet there. Only a view's entry decides by device (FE-70); shared
 * pills read the choice here.
 */
export function AssigneeEditorProvider(
  props: ParentProps<{ editor: AssigneeEditorComponent | undefined }>
) {
  const parent = useContext(AssigneeEditorContext);
  return (
    <AssigneeEditorContext.Provider value={() => props.editor ?? parent?.()}>
      {props.children}
    </AssigneeEditorContext.Provider>
  );
}

/** The editor the enclosing view chose for Assignees, if it chose one. */
export function useAssigneeEditor(): () => AssigneeEditorComponent | undefined {
  const chosen = useContext(AssigneeEditorContext);
  return () => chosen?.();
}
