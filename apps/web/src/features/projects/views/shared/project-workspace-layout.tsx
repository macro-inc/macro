import { t } from '@app/lib/i18n';
import { SidePanel } from '@components/app/side-panel';
import { EntityMetadata } from '@components/app/side-panel/EntityMetadata';
import { buildStartDateDefaultProperty } from '@entity/extractors-property';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { EntityPropertiesSection } from '@property/side-panel/properties/EntityPropertiesSection';
import { type ParentProps, Show } from 'solid-js';
import { ProjectLocationSection } from '../../components/project-location-picker';
import type { ProjectWorkspaceProps } from '../../context/project-workspace';
import { useProjectsContext } from '../../context/projects-context';
import { canEditProject } from '../../core/project';
import { ProjectReferencedBy } from './project-referenced-by';

const PROJECT_PROPERTY_ORDER = [
  SYSTEM_PROPERTY_IDS.STATUS,
  SYSTEM_PROPERTY_IDS.PRIORITY,
  SYSTEM_PROPERTY_IDS.ASSIGNEES,
  SYSTEM_PROPERTY_IDS.DUE_DATE,
];

/** Details remain available from both platform headers and the summary. */
// With start dates, Start Date sits right above the Due Date it begins.
const PROJECT_PROPERTY_ORDER_WITH_DATES = [
  SYSTEM_PROPERTY_IDS.STATUS,
  SYSTEM_PROPERTY_IDS.PRIORITY,
  SYSTEM_PROPERTY_IDS.ASSIGNEES,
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
  return (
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
        title={t('tasksView.projectPropertiesSection')}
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
      <ProjectLocationSection
        project={props.project}
        commands={props.commands}
      />
      <Show when={references}>
        {(source) => <ProjectReferencedBy source={source()} />}
      </Show>
      {props.children}
    </SidePanel.Layout>
  );
}
