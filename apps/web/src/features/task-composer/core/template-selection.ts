import {
  fillTemplate,
  type TemplateContents,
} from '@app/features/templates/core/contents';
import type { TemplateDateSnapshot } from '@app/features/templates/core/dates';
import type { PropertyApiValues } from '@property/types';

export type SavedTaskTemplate = {
  id: string;
  name: string;
  revision: number;
  teamId: string | null;
  contents: TemplateContents;
};

/** Composer-ready template data with current management and field availability. */
export type SelectableTaskTemplate = SavedTaskTemplate & {
  canManage: boolean;
  hasUnavailableProperties: boolean;
};

export type TemplateCreationRequest = {
  creationId: string;
  name: string;
  teamId: string | null;
  contents: TemplateContents;
};

export type TaskTemplateSelection =
  | { kind: 'none' }
  | { kind: 'new'; name: string; teamId: string | null; creationId: string }
  | { kind: 'editing'; template: SavedTaskTemplate; name: string }
  | { kind: 'saved'; template: SavedTaskTemplate };

/** A template editing session is persisted beside, never instead of, the task draft. */
export type TaskTemplateEditorDraft = {
  selection: Extract<TaskTemplateSelection, { kind: 'new' | 'editing' }>;
  contents: TemplateContents;
  templateDateState?: TemplateDateSnapshot;
  request?: TemplateCreationRequest;
  /** Entry state used to confirm discarding a resumed editor. */
  baseline?: string;
};

export function templateSubmitKind(
  selection: TaskTemplateSelection
): 'task' | 'template' {
  return selection.kind === 'new' || selection.kind === 'editing'
    ? 'template'
    : 'task';
}

/** Build from the original task defaults, preserving only current contextual values when supplied. */
export function freshTaskFromTemplate(
  initial: TemplateContents,
  template: TemplateContents,
  available: ReadonlySet<string>,
  contextualIds: ReadonlySet<string>,
  currentValues?: Record<string, PropertyApiValues>
): TemplateContents {
  const defaults = structuredClone(initial.propertyDefaults);
  if (currentValues) {
    for (const id of contextualIds) {
      if (id in currentValues)
        defaults[id] = structuredClone(currentValues[id]);
      else delete defaults[id];
    }
  }
  const templateDefaults = structuredClone(template.propertyDefaults);
  for (const id of template.propertyIds) {
    if (contextualIds.has(id)) delete templateDefaults[id];
    else delete defaults[id];
  }
  return fillTemplate(
    { ...initial, propertyDefaults: defaults },
    { ...template, propertyDefaults: templateDefaults },
    available
  );
}
