import { buildCrmRecordDefaultProperties } from '@entity/extractors-property';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, For, type JSX, Show } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  type ProjectReferencesSource,
  ProjectsProvider,
} from '../../context/projects-context';
import type { ProjectDetail } from '../../core/project';
import type { ProjectReference } from '../../core/project-reference';
import { ProjectWorkspaceLayout } from './project-workspace-layout';

type SectionProps = {
  defaultProperties: () => Property[];
  addPropertyHiddenDefinitionIds?: () => string[];
  pinnedPropertyDefinitionOrder?: readonly string[];
};

vi.mock('@components/app/side-panel', () => ({
  SidePanel: {
    Layout: (props: { children: JSX.Element }) => props.children,
    Footer: () => null,
    Section: (props: { render: (layout: unknown) => JSX.Element }) =>
      props.render(() => null),
  },
}));
vi.mock('@components/app/side-panel/EntityMetadata', () => ({
  EntityMetadata: () => null,
}));
// The shared section is covered with its rows in the task panel's tests; here
// it lists the rows the project panel asks for and what Add property leaves out.
vi.mock('@property/side-panel/properties/EntityPropertiesSection', () => ({
  EntityPropertiesSection: (props: SectionProps) => (
    <>
      <ul aria-label="Rows">
        <For each={props.defaultProperties()}>
          {(property) => <li>{property.displayName}</li>}
        </For>
      </ul>
      <ul aria-label="Not in Add property">
        <For each={props.addPropertyHiddenDefinitionIds?.() ?? []}>
          {(id) => <li>{id}</li>}
        </For>
      </ul>
      <ul aria-label="Row order">
        <For each={props.pinnedPropertyDefinitionOrder ?? []}>
          {(id) => <li>{id}</li>}
        </For>
      </ul>
    </>
  ),
}));

// The section reads its source more than once, as the real one does.
vi.mock('./project-referenced-by', () => ({
  ProjectReferencedBy: (props: { source: ProjectReferencesSource }) => (
    <ul aria-label="Referenced by">
      <Show when={props.source.references().length > 0}>
        <For each={props.source.references()}>
          {(reference) => <li>{reference.rowId}</li>}
        </For>
      </Show>
    </ul>
  ),
}));

afterEach(cleanup);

const project = {
  id: 'launch',
  name: 'Launch',
  access: 'owner',
} as ProjectDetail;

function renderPanel(
  crmRecordProperties?: () => Property[],
  createReferencesSource?: (id: () => string) => ProjectReferencesSource
) {
  const context = {
    createReferencesSource,
    createPropertyDefinitionsSource: () => ({
      properties: () => [],
      loading: () => false,
      error: () => undefined,
    }),
    crmRecordProperties,
  } as unknown as Parameters<typeof ProjectsProvider>[0]['context'];
  render(() => (
    <ProjectsProvider context={context}>
      <ProjectWorkspaceLayout
        project={project}
        source={{
          project: () => project,
          properties: () => [],
          loading: () => false,
          error: () => undefined,
          refresh: async () => {},
        }}
        commands={
          {} as Parameters<typeof ProjectWorkspaceLayout>[0]['commands']
        }
        section="overview"
        onOpenTask={() => true}
        onCreateTask={() => {}}
        discussion={null}
        description={null}
      />
    </ProjectsProvider>
  ));
}

const listed = (list: string) =>
  Array.from(
    screen.getByRole('list', { name: list }).querySelectorAll('li'),
    (item) => item.textContent
  );

it('shows Companies and Contacts rows on a project for people who can use CRM, and keeps them out of Add property', () => {
  renderPanel(buildCrmRecordDefaultProperties);

  expect(listed('Rows')).toEqual(['Companies', 'Contacts']);
  expect(listed('Not in Add property')).toEqual([
    SYSTEM_PROPERTY_IDS.COMPANIES,
    SYSTEM_PROPERTY_IDS.CONTACTS,
  ]);
  expect(listed('Row order').slice(-2)).toEqual([
    SYSTEM_PROPERTY_IDS.COMPANIES,
    SYSTEM_PROPERTY_IDS.CONTACTS,
  ]);
});

it('shows neither row, and leaves Add property alone, for people who cannot use CRM', () => {
  const [canUseCrm, setCanUseCrm] = createSignal(false);
  renderPanel(() => (canUseCrm() ? buildCrmRecordDefaultProperties() : []));

  expect(listed('Rows')).toEqual([]);
  expect(listed('Not in Add property')).toEqual([]);

  setCanUseCrm(true);
  expect(listed('Rows')).toEqual(['Companies', 'Contacts']);
});

it('shows neither row in a host that supplies no CRM', () => {
  renderPanel();

  expect(listed('Rows')).toEqual([]);
});

it('reads what references a project through one source for the whole panel', () => {
  const reference: ProjectReference = {
    kind: 'database_row',
    rowId: 'row-1',
    databaseId: 'database-1',
    tableId: 'table-1',
    containerName: 'Launch plan',
  };
  const created: string[] = [];
  renderPanel(undefined, (id) => {
    created.push(id());
    return {
      references: () => [reference],
      failed: () => false,
      retry: () => {},
      open: () => {},
    };
  });

  expect(listed('Referenced by')).toEqual(['row-1']);
  expect(created).toEqual(['launch']);
});
