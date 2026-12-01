import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { createSignal, For, type JSX } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import {
  DocumentFilePropertiesSection,
  FilePropertiesSection,
} from './FileSidePanelSections';

type SectionProps = {
  entityType: string;
  hidePropertyDefinitionIds?: readonly string[];
  addPropertyHiddenDefinitionIds?: () => string[];
};

const mocks = vi.hoisted(() => ({
  canUseCrm: (() => false) as () => boolean,
}));

vi.mock('@app/features/crm/can-use-crm', () => ({
  useCanUseCrm: () => () => mocks.canUseCrm(),
}));
vi.mock('./SidePanel', () => ({
  SidePanel: {
    Section: (props: {
      render: (
        layout: (content: () => JSX.Element) => JSX.Element
      ) => JSX.Element;
    }) => props.render((content) => content()),
    Footer: (props: { children: JSX.Element }) => props.children,
  },
}));
vi.mock('@core/block', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@core/block')>()),
  useBlockId: () => 'file-1',
}));
vi.mock('@core/signal/permissions', () => ({ useCanEdit: () => () => true }));
vi.mock('@core/util/currentBlockDocumentName', () => ({
  useBlockDocumentName: () => () => 'Quarterly plan.pdf',
}));
// The shared section is covered with its rows in the markdown panel's tests;
// here it lists what the file panel asks it to leave out.
vi.mock('@app/features/property/side-panel/properties', () => ({
  EntityTagsSection: () => null,
  EntityPropertiesSection: (props: SectionProps) => (
    <>
      <ul aria-label="Left out, set or not">
        <For each={props.hidePropertyDefinitionIds ?? []}>
          {(id) => <li>{id}</li>}
        </For>
      </ul>
      <ul aria-label="Not in Add property">
        <For each={props.addPropertyHiddenDefinitionIds?.() ?? []}>
          {(id) => <li>{id}</li>}
        </For>
      </ul>
    </>
  ),
}));

afterEach(cleanup);

const CRM_IDS = [SYSTEM_PROPERTY_IDS.COMPANIES, SYSTEM_PROPERTY_IDS.CONTACTS];

const listed = (list: string) =>
  Array.from(
    screen.getByRole('list', { name: list }).querySelectorAll('li'),
    (item) => item.textContent
  );

it.each([
  [
    'Drive file details',
    () => (
      <DocumentFilePropertiesSection
        documentId="file-1"
        documentName="Quarterly plan.pdf"
        canEdit
      />
    ),
  ],
  ['an opened file', () => <FilePropertiesSection />],
])(
  "leaves a document file's Companies and Contacts out, set or not, in %s for people who can't use CRM, until access is proven",
  (_panel, panel) => {
    const [canUseCrm, setCanUseCrm] = createSignal(false);
    mocks.canUseCrm = canUseCrm;
    render(panel);

    expect(listed('Left out, set or not')).toEqual(CRM_IDS);
    expect(listed('Not in Add property')).toEqual(CRM_IDS);

    setCanUseCrm(true);
    expect(listed('Left out, set or not')).toEqual([]);
    expect(listed('Not in Add property')).toEqual([]);
  }
);
