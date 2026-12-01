import {
  defaultTaskPropertyValues,
  taskComposerProjectValue,
} from '@block-md/util/taskComposerProperties';
import {
  loadTaskComposerDraft,
  type TaskComposerDraft,
  type TaskComposerDraftStorage,
} from '@block-md/util/taskComposerStorage';
import { SYSTEM_PROPERTY_IDS } from '@property/constants';
import type { PropertyApiValues } from '@property/types';
import type { ComposeTaskProps } from '../core/types';

/** Recover one isolated draft while retaining explicit launch-context defaults. */
export function initialTaskDraft(
  props: ComposeTaskProps,
  userId: () => string | undefined,
  storage: TaskComposerDraftStorage | undefined,
  recovered?: Omit<TaskComposerDraft, 'timestamp'>
) {
  const getDefaultPropertyValues = (): Record<string, PropertyApiValues> => {
    let ids = props.initialAssigneeIds ?? [];
    if (!ids.length) {
      const id = userId();
      ids = id ? [id] : [];
    }
    return {
      ...defaultTaskPropertyValues(ids),
      ...props.composerContext?.initialPropertyValues,
    };
  };
  const withInitialProperties = (
    values: Record<string, PropertyApiValues>
  ): Record<string, PropertyApiValues> => {
    const next = { ...values };
    if (props.initialProjectId)
      next[SYSTEM_PROPERTY_IDS.PROJECT] = taskComposerProjectValue(
        props.initialProjectId
      );
    if (props.initialDueDate)
      next[SYSTEM_PROPERTY_IDS.DUE_DATE] = {
        valueType: 'DATE',
        value: props.initialDueDate,
      };
    return next;
  };
  const initialize = () => {
    if (recovered)
      return {
        ...(loadTaskComposerDraft(storage) ?? recovered),
        isDraftLoaded: true,
      };
    if (
      !props.initialTitle &&
      !props.initialContent &&
      !props.initialAssigneeIds?.length
    ) {
      const draft = loadTaskComposerDraft(storage);
      if (draft)
        return {
          ...draft,
          propertyValues: withInitialProperties(draft.propertyValues),
          visiblePropertyIds:
            draft.visiblePropertyIds ??
            props.composerContext?.visiblePropertyIds,
          isDraftLoaded: true,
        };
    }
    return {
      title: props.initialTitle ?? '',
      shareWithTeam: undefined,
      templateSelection: undefined,
      templateEditor: undefined,
      templateBaseline: undefined,
      templateDateState: undefined,
      content: props.initialContent ?? '',
      editorState: undefined,
      propertyValues: withInitialProperties(getDefaultPropertyValues()),
      visiblePropertyIds: props.composerContext?.visiblePropertyIds,
      isDraftLoaded: false,
    };
  };
  return {
    initialState: initialize(),
    getDefaultPropertyValues,
    withInitialProperties,
  };
}
