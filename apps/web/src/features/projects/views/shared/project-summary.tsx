import { t } from '@app/lib/i18n';
import { InlineTitleEditor } from '@core/component/InlineTitleEditor';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildStartDateDefaultProperty } from '@entity/extractors-property';
import { agentPropertyIn } from '@property/agent-field/agent-field-context';
import { PropertyValuePill } from '@property/component/PropertyValuePill';
import { startDueEditorFor } from '@property/editors/popover/start-due-editor-for';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { isDateProperty } from '@property/utils';
import { type DateField, dateFieldOf } from '@property/utils/start-due';
import { Key } from '@solid-primitives/keyed';
import { createSignal, type ParentProps, Show } from 'solid-js';
import type { ProjectWorkspaceProps } from '../../context/project-workspace';
import { useProjectsContext } from '../../context/projects-context';
import { canEditProject } from '../../core/project';

export function ProjectSummary(props: ParentProps<ProjectWorkspaceProps>) {
  const [error, setError] = createSignal<string>();
  // With start dates, a Start Date pill sits right before the Due Date pill,
  // and each opens its own date's picker.
  const projects = useProjectsContext();
  const startDateEnabled = () => projects.startDatesEnabled?.() ?? false;
  const pills = () => {
    const shown = props.source.properties().filter(
      (property) =>
        property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.START_DATE &&
        // The project's agent ends the row.
        property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.AGENT
    );
    const start = startDate();
    if (!startDateEnabled() || !start) return shown;
    const due = shown.findIndex(
      (property) =>
        property.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DUE_DATE
    );
    const at = due < 0 ? shown.length : due;
    return [...shown.slice(0, at), start, ...shown.slice(at)];
  };
  const pillsWithAgent = () => [
    ...pills(),
    agentPropertyIn(props.source.properties()),
  ];
  const startDate = () => {
    const property =
      props.source
        .properties()
        .find(
          (candidate) =>
            candidate.propertyDefinitionId === SYSTEM_PROPERTY_IDS.START_DATE
        ) ?? buildStartDateDefaultProperty();
    return isDateProperty(property) ? property : undefined;
  };
  const dueDate = () => {
    const property = props.source
      .properties()
      .find(
        (candidate) =>
          candidate.propertyDefinitionId === SYSTEM_PROPERTY_IDS.DUE_DATE
      );
    return property && isDateProperty(property) ? property : undefined;
  };
  const datesEditor = (field: DateField) =>
    startDueEditorFor({
      field,
      enabled: startDateEnabled,
      other: field === 'start' ? dueDate : startDate,
      saveOther: (property, value) =>
        props.commands.saveProperty(props.project.id, property, value),
    });
  const editors = { start: datesEditor('start'), due: datesEditor('due') };
  const editorFor = (property: Property) => {
    const field = dateFieldOf(property.propertyDefinitionId);
    return field ? editors[field] : undefined;
  };
  const datePrefix = (property: Property) => {
    if (!startDateEnabled()) return undefined;
    const field = dateFieldOf(property.propertyDefinitionId);
    if (!field) return undefined;
    return field === 'start' ? t('taskDates.start') : t('taskDates.due');
  };
  const rename = async (name: string) => {
    setError(undefined);
    try {
      await props.commands.rename(props.project.id, name);
    } catch (error) {
      setError(
        error instanceof Error ? error.message : 'Could not save project.'
      );
    }
  };
  return (
    <>
      <Show when={error()}>
        {(message) => (
          <p role="alert" class="text-sm text-failure">
            {message()}
          </p>
        )}
      </Show>
      <Show
        when={canEditProject(props.project)}
        fallback={<h1 class="text-2xl font-semibold">{props.project.name}</h1>}
      >
        <InlineTitleEditor
          value={props.project.name}
          placeholder="Project name"
          ariaLabel="Project name"
          class="w-full text-2xl"
          onRename={(name) => fireAndForget(rename(name), 'projects')}
        />
      </Show>
      <div
        class="mb-6 mt-3 flex flex-row flex-wrap items-center gap-2 text-sm empty:hidden"
        aria-label="Project properties"
      >
        <Key each={pillsWithAgent()} by="propertyDefinitionId">
          {(property) => (
            <PropertyValuePill
              variant="secondary"
              size="xs"
              property={property()}
              prefix={datePrefix(property())}
              editor={editorFor(property())}
              canEdit={canEditProject(props.project)}
              onSave={(property, value) =>
                props.commands.saveProperty(props.project.id, property, value)
              }
              entitySelfFilter={{
                blockId: props.project.id,
                entityType: 'INITIATIVE',
              }}
            />
          )}
        </Key>
      </div>
      {props.children}
    </>
  );
}
