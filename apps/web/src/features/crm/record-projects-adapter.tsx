import { openProject } from '@app/features/projects/open-project';
import type { ProjectComposerDraft } from '@app/features/projects/primitives/create-project';
import { CrmRecordProjectsList } from '@app/features/projects/projects';
import { useSplitLayout } from '@components/app/split-layout/layout';
import EmptyStateTasksGraphic from '@design/empty-state-tasks.svg';
import { buildCrmRecordDefaultProperties } from '@entity/extractors-property';
import { createSignal, Show } from 'solid-js';
import {
  CrmListEmpty,
  CrmListError,
  CrmListSearchEmpty,
  CrmListSkeleton,
} from './components/list-state';
import { RecordSection } from './components/record-section';
import type { CrmRecordScope } from './core/record';
import { crmRecordPropertyValues } from './task-composer';

/** A project created from a record starts linked to it, as a task does. */
function crmProjectComposerDraft(scope: CrmRecordScope): ProjectComposerDraft {
  const values = crmRecordPropertyValues(scope);
  const properties = buildCrmRecordDefaultProperties().flatMap((property) => {
    const value = values[property.propertyDefinitionId];
    return value ? [{ property, value }] : [];
  });
  return {
    name: '',
    description: '',
    shareWithTeam: true,
    properties,
    preset: properties,
  };
}

/**
 * The record's Projects tab: the production Projects list, scoped to projects
 * whose Companies or Contacts property names the record or whose Discussion
 * mentions it (for a company, also any of its contacts). Projects open in
 * their own route, since Customers nests only documents, emails and calls.
 */
export function CrmRecordProjects(props: {
  scope: CrmRecordScope;
  onFailure?: () => void;
}) {
  return (
    <Show when={props.scope} keyed>
      {(scope) => (
        <RecordProjectsBody
          scope={scope}
          onFailure={() => props.onFailure?.()}
        />
      )}
    </Show>
  );
}

function RecordProjectsBody(props: {
  scope: CrmRecordScope;
  onFailure: () => void;
}) {
  const layout = useSplitLayout();
  const [search, setSearch] = createSignal('');
  let listElement: HTMLDivElement | undefined;

  const composeProject = () => {
    layout.popoverSplit({
      type: 'component',
      id: 'project-compose',
      params: { initialDraft: crmProjectComposerDraft(props.scope) },
    });
  };

  return (
    <RecordSection
      title="Projects"
      search={search()}
      onSearchChange={setSearch}
      onSearchEscape={() => listElement?.focus()}
      createAction={{ label: 'New project', onClick: composeProject }}
      toolbarCreate
    >
      <CrmRecordProjectsList
        crmRecord={{ type: props.scope.type, id: props.scope.id }}
        onFailure={props.onFailure}
        search={{ value: search, onChange: setSearch }}
        onOpen={(id, metadata) =>
          openProject(layout, id, { newSplit: metadata?.newSplit })
        }
        ref={(element) => {
          listElement = element;
        }}
        loadingContent={<CrmListSkeleton label="Loading projects" />}
        errorContent={(retry) => (
          <CrmListError
            title="Projects couldn’t be loaded."
            onRetry={() => {
              props.onFailure();
              return retry();
            }}
          />
        )}
        emptyContent={
          search().trim() ? (
            <CrmListSearchEmpty
              title="No projects match this search"
              onClearSearch={() => setSearch('')}
            />
          ) : (
            <CrmListEmpty
              title="No projects yet"
              graphic={EmptyStateTasksGraphic}
              description={
                props.scope.type === 'company'
                  ? 'Create a project, or link one to this company through its Companies property.'
                  : 'Create a project, or link one to this contact through its Contacts property.'
              }
              action={{ label: 'New project', onClick: composeProject }}
            />
          )
        }
      />
    </RecordSection>
  );
}
