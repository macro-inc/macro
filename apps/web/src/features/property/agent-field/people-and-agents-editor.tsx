import {
  type Accessor,
  createContext,
  type ParentProps,
  useContext,
} from 'solid-js';
import type { PopoverEditor } from '../editors/popover/PopoverEditor';
import { isPeopleOrAgentProperty } from './agent-field';

type PropertyEditorComponent = typeof PopoverEditor;

const PeopleAndAgentsEditorContext =
  createContext<Accessor<PropertyEditorComponent | undefined>>();

/**
 * The editor a view's Assignees and Agent pills and rows open: a view's phone
 * entry passes `Property.SheetEditor` so the People-and-Agents menu is the
 * touch sheet there. Only an entry decides by device (FE-70).
 */
export function PeopleAndAgentsEditorProvider(
  props: ParentProps<{ editor: PropertyEditorComponent | undefined }>
) {
  return (
    <PeopleAndAgentsEditorContext.Provider value={() => props.editor}>
      {props.children}
    </PeopleAndAgentsEditorContext.Provider>
  );
}

/**
 * The editor the enclosing view chose for a property, when it is Assignees
 * or Agent and the view chose one.
 */
export function usePeopleAndAgentsEditor(): (
  propertyDefinitionId: string
) => PropertyEditorComponent | undefined {
  const chosen = useContext(PeopleAndAgentsEditorContext);
  return (propertyDefinitionId) =>
    chosen && isPeopleOrAgentProperty(propertyDefinitionId)
      ? chosen()
      : undefined;
}
