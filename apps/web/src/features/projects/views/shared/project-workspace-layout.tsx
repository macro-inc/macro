import { SidePanel } from '@components/app/side-panel';
import { EntityMetadata } from '@components/app/side-panel/EntityMetadata';
import {
  buildAgentDefaultProperty,
  buildStartDateDefaultProperty,
} from '@entity/extractors-property';
import {
  AgentFieldProvider,
  agentPropertyIn,
  assigneesPropertyIn,
} from '@property/agent-field/agent-field-context';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { EntityPropertiesSection } from '@property/side-panel/properties/EntityPropertiesSection';
import type { Property, PropertyApiValues } from '@property/types';
import { type ParentProps, Show } from 'solid-js';
import type { ProjectWorkspaceProps } from '../../context/project-workspace';
import { useProjectsContext } from '../../context/projects-context';
import { canEditProject } from '../../core/project';
import { countLiveProjectTasks } from '../../queries/project-live-task-count';
import { ProjectReferencedBy } from './project-referenced-by';

const PROJECT_PROPERTY_ORDER = [
  SYSTEM_PROPERTY_IDS.STATUS,
  SYSTEM_PROPERTY_IDS.PRIORITY,
  SYSTEM_PROPERTY_IDS.ASSIGNEES,
  SYSTEM_PROPERTY_IDS.AGENT,
  SYSTEM_PROPERTY_IDS.DUE_DATE,
];

/** Details remain available from both platform headers and the summary. */
// With start dates, Start Date sits right above the Due Date it begins.
const PROJECT_PROPERTY_ORDER_WITH_DATES = [
  SYSTEM_PROPERTY_IDS.STATUS,
  SYSTEM_PROPERTY_IDS.PRIORITY,
  SYSTEM_PROPERTY_IDS.ASSIGNEES,
  SYSTEM_PROPERTY_IDS.AGENT,
  SYSTEM_PROPERTY_IDS.START_DATE,
  SYSTEM_PROPERTY_IDS.DUE_DATE,
];

// Companies and Contacts lead the list rows, so setting one doesn't move its row.
const CRM_RECORD_ORDER = [
  SYSTEM_PROPERTY_IDS.COMPANIES,
  SYSTEM_PROPERTY_IDS.CONTACTS,
];

export function ProjectWorkspaceLayout(
  props: ParentProps<ProjectWorkspaceProps>
) {
  const projects = useProjectsContext();
  const definitions = projects.createPropertyDefinitionsSource();
  const startDateEnabled = () => projects.startDatesEnabled?.() ?? false;
  // Made once for the layout: a source read inside a JSX prop would be made
  // again, with its own query, on every read of that prop.
  const references = projects.createReferencesSource?.(() => props.project.id);
  const crmRecordProperties = () => projects.crmRecordRows?.defaults() ?? [];
  const hiddenCrmRecordIds = () =>
    projects.crmRecordRows?.hiddenDefinitionIds() ?? CRM_RECORD_ORDER;
  // The pills and the panel's rows give the project an agent through one
  // menu, which asks first while the project has tasks.
  const agentField = {
    entityType: 'INITIATIVE',
    assignees: () => assigneesPropertyIn(props.source.properties()),
    agent: () => agentPropertyIn(props.source.properties()),
    save: (property: Property, value: PropertyApiValues) =>
      props.commands.saveProperty(props.project.id, property, value),
    project: () => ({
      name: props.project.name,
      // The project's own count includes deleted tasks.
      taskCount: () => countLiveProjectTasks(props.project.id),
    }),
  };
  return (
    <AgentFieldProvider field={agentField}>
      <SidePanel.Layout headerToggle={false} floating defaultOpen={false}>
        <SidePanel.Footer>
          <EntityMetadata
            ownerId={props.project.ownerId}
            createdAt={props.project.createdAt}
            updatedAt={props.project.updatedAt}
          />
        </SidePanel.Footer>
        <SidePanel.Section
          id="properties"
          title="Properties"
          defaultOpen
          order={1}
          render={(renderSection) => (
            <Show when={props.project.id} keyed>
              {(projectId) => (
                <EntityPropertiesSection
                  entityId={projectId}
                  entityType="INITIATIVE"
                  canEdit={canEditProject(props.project)}
                  documentName={props.project.name}
                  showTags={false}
                  defaultProperties={() => [
                    ...definitions.properties(),
                    buildAgentDefaultProperty(),
                    ...(startDateEnabled()
                      ? [buildStartDateDefaultProperty()]
                      : []),
                    ...crmRecordProperties(),
                  ]}
                  hidePropertyDefinitionIds={hiddenCrmRecordIds()}
                  addPropertyHiddenDefinitionIds={() => [
                    ...crmRecordProperties().map(
                      (property) => property.propertyDefinitionId
                    ),
                    ...hiddenCrmRecordIds(),
                  ]}
                  requiredPropertyDefinitionIds={PROJECT_PROPERTY_ORDER}
                  pinnedPropertyDefinitionOrder={[
                    ...(startDateEnabled()
                      ? PROJECT_PROPERTY_ORDER_WITH_DATES
                      : PROJECT_PROPERTY_ORDER),
                    ...CRM_RECORD_ORDER,
                  ]}
                  pairStartAndDue={startDateEnabled}
                  onPropertiesChanged={props.source.refresh}
                  renderSection={renderSection}
                />
              )}
            </Show>
          )}
        />
        <Show when={references}>
          {(source) => <ProjectReferencedBy source={source()} />}
        </Show>
        {props.children}
      </SidePanel.Layout>
    </AgentFieldProvider>
  );
}
