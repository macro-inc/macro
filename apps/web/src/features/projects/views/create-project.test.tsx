import { Dialog } from '@app/components/ui/components/Dialog';
import { focusPopoverInput } from '@components/app/split-layout/utils/focusPopoverInput';
import type { EditorControls } from '@core/component/LexicalMarkdown/builder/types';
import { fireAndForget } from '@core/util/fireAndForget';
import type { StartDueEditorProps } from '@property/editors/popover/StartDueEditor';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { type ComponentProps, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import {
  type ProjectsContext,
  ProjectsProvider,
} from '../context/projects-context';
import type { ProjectDetail } from '../core/project';
import type {
  ProjectComposerDraft,
  ProjectComposerSubmission,
} from '../primitives/create-project';
import { CreateProject } from './create-project';

vi.mock('@ui', async () => ({
  ...(await import('@app/components/ui/components/Button')),
  ...(await import('@app/components/ui/components/Checkbox')),
  ...(await import('@app/components/ui/components/EntityComposer')),
  ...(await import('@app/components/ui/components/ToggleSwitch')),
  ...(await import('@app/components/ui/utils/classname')),
}));
vi.mock('@core/mobile/isMobile', () => ({ isMobile: () => false }));
vi.mock('@core/mobile/isTouchDevice', () => ({ isTouchDevice: () => false }));
// The date picker is covered separately; exercise its real save contract here.
vi.mock('@property/component/PropertyValuePill', () => ({
  PropertyValuePill: (
    props: ComponentProps<
      typeof import('@property/component/PropertyValuePill').PropertyValuePill
    >
  ) => (
    <>
      <button
        type="button"
        disabled={!props.canEdit}
        onClick={() =>
          props.onSave?.(props.property, {
            valueType: 'DATE',
            value: new Date('2026-10-01T00:00:00Z'),
          })
        }
      >
        Set {props.property.displayName.toLowerCase()}
      </button>
      <output aria-label={`${props.property.displayName} word`}>
        {props.prefix}
      </output>
      <Show when={props.editor}>
        {(editor) => <Dynamic component={editor()} />}
      </Show>
    </>
  ),
}));
// The tag picker is covered by the tags feature; this applies one ENG tag,
// and ENG is the one tag that still exists.
vi.mock('@property/tags/tag-sets-context', () => ({
  useTagSetsReady: () => () => true,
}));
vi.mock('@property/tags/useDocTags', () => ({
  useLocalDocTags: (
    applied: (definitionId: string) => string[],
    set: (definition: { id: string }, optionIds: string[]) => void
  ) => ({
    applyTag: (_scope: string, optionId: string) =>
      set({ id: 'team-tags' }, [...applied('team-tags'), optionId]),
    appliedTags: () =>
      applied('team-tags')
        .filter((optionId) => optionId === 'eng')
        .map((optionId) => ({ optionId })),
  }),
}));
vi.mock('@property/tags/EntityRowTags', () => ({
  InlineTagsPill: (props: {
    docTags: { applyTag(scope: string, optionId: string): void };
  }) => (
    <button type="button" onClick={() => props.docTags.applyTag('team', 'eng')}>
      Tag ENG
    </button>
  ),
}));
vi.mock('@property/editors/popover/PopoverEditor', () => ({
  PopoverEditor: () => null,
}));
vi.mock('@property/editors/popover/StartDueEditor', () => ({
  StartDueDateEditor: (props: StartDueEditorProps) => (
    <button
      type="button"
      onClick={() => {
        const other = props.other();
        if (other) {
          fireAndForget(
            props.saveOther(other, {
              valueType: 'DATE',
              value: new Date('2026-09-21T00:00:00Z'),
            }),
            'test'
          );
        }
      }}
    >
      Move the other date from the {props.field} picker
    </button>
  ),
}));
// Lexical is exercised in the browser; this stands in for its editor contract.
vi.mock('../components/project-description-composer', () => ({
  ProjectDescriptionComposer: (
    props: ComponentProps<
      typeof import('../components/project-description-composer').ProjectDescriptionComposer
    >
  ) => {
    let element: HTMLTextAreaElement | undefined;
    props.ref({
      getLexical: () => ({ update: () => {}, focus: () => element?.focus() }),
      clear: () => {
        if (element) element.value = '';
        props.onChange('');
      },
    } as unknown as EditorControls);
    return (
      <textarea
        ref={element}
        aria-label="Project description"
        value={props.initialValue}
        disabled={props.disabled}
        onInput={(event) => props.onChange(event.currentTarget.value)}
        onKeyDown={(event) => {
          event.stopPropagation();
          if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
            props.onSubmit();
          }
          if (event.key === 'Escape') props.onLeaveStart();
        }}
      />
    );
  },
}));
beforeEach(() => vi.stubGlobal('scrollTo', vi.fn()));
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

const dueDate: Property = {
  propertyId: 'due',
  propertyDefinitionId: 'due',
  displayName: 'Due date',
  valueType: 'DATE',
  value: null,
  isMultiSelect: false,
  owner: { scope: 'system' },
  createdAt: '',
  updatedAt: '',
};
const project: ProjectDetail = {
  id: 'project',
  name: 'Launch',
  ownerId: 'owner',
  memberIds: [],
  taskIds: [],
  access: 'owner',
  createdAt: '',
  updatedAt: '',
};
function commands() {
  return {
    createTask: vi.fn(async () => null),
    pending: () => false,
    create: vi.fn(async () => project),
    saveProperty: vi.fn(async () => {}),
    rename: vi.fn(async () => {}),
    setMembers: vi.fn(async () => {}),
    assignTasks: vi.fn(async () => []),
    delete: vi.fn(async () => {}),
    deleteMany: vi.fn(async (): Promise<string[]> => []),
    saveProperties: vi.fn(async () => {}),
  } satisfies ReturnType<ProjectsContext['createCommands']>;
}
function setup(
  service = commands(),
  initialDraft?: ProjectComposerDraft,
  popover = false,
  dates: { properties?: Property[]; startDatesEnabled?: boolean } = {}
) {
  const unused = (): never => {
    throw new Error('Unused capability');
  };
  const context: ProjectsContext = {
    userId: () => 'owner',
    createCollectionSource: unused,
    createProjectSource: unused,
    createProjectIdentitySource: unused,
    createPropertyDefinitionsSource: () => ({
      properties: () => dates.properties ?? [dueDate],
      loading: () => false,
      error: () => undefined,
    }),
    createCommands: () => service,
    startDatesEnabled: () => dates.startDatesEnabled ?? false,
  };
  const onSubmit = vi.fn((_submission: ProjectComposerSubmission) => {});
  const onClose = vi.fn();
  const onContinueInSplit = vi.fn();
  const content = () => (
    <ProjectsProvider context={context}>
      <CreateProject
        initialDraft={initialDraft}
        onSubmit={onSubmit}
        onClose={onClose}
        onContinueInSplit={onContinueInSplit}
      />
    </ProjectsProvider>
  );
  let panel: HTMLDivElement | undefined;
  const view = render(() => (
    <Show when={popover} fallback={content()}>
      <Dialog
        open
        contentRef={(element) => {
          panel = element;
        }}
        onOpenAutoFocus={(event) => focusPopoverInput(event, panel ?? null)}
      >
        <Dialog.Title>New project</Dialog.Title>
        {content()}
      </Dialog>
    </Show>
  ));
  return { ...view, service, onSubmit, onClose, onContinueInSplit };
}

const dueValue = {
  valueType: 'DATE' as const,
  value: new Date('2026-10-01T00:00:00Z'),
};

it('hands its draft and one create with the drafted values to the host the moment it submits', async () => {
  const { service, onSubmit, onClose } = setup();
  expect(screen.queryByRole('dialog')).toBeNull();
  const title = screen.getByRole('textbox', { name: 'Project name' });
  expect(document.activeElement).toBe(title);
  expect(
    screen.getByRole('switch', { name: 'Share with my team' })
  ).toHaveProperty('checked', true);
  expect(screen.getByRole('button', { name: /Create Project/ })).toHaveProperty(
    'disabled',
    true
  );
  fireEvent.input(title, { target: { value: '  Launch  ' } });
  fireEvent.input(
    screen.getByRole('textbox', { name: 'Project description' }),
    {
      target: { value: 'Ship **it**' },
    }
  );
  fireEvent.click(screen.getByRole('button', { name: 'Set due date' }));
  fireEvent.click(screen.getByRole('switch', { name: 'Share with my team' }));
  fireEvent.click(screen.getByRole('button', { name: /Create Project/ }));
  expect(service.create).toHaveBeenCalledOnce();
  expect(service.create).toHaveBeenCalledWith({
    name: 'Launch',
    description: 'Ship **it**',
    shareWithTeam: false,
    properties: [{ property: dueDate, value: dueValue }],
    tags: [],
  });
  expect(service.saveProperty).not.toHaveBeenCalled();
  expect(onSubmit).toHaveBeenCalledOnce();
  const [submission] = onSubmit.mock.calls[0];
  expect(submission.draft).toEqual({
    name: '  Launch  ',
    description: 'Ship **it**',
    shareWithTeam: false,
    properties: [{ property: dueDate, value: dueValue }],
    tags: [],
  });
  // The host closes the composer; the view never waits for the server.
  expect(onClose).not.toHaveBeenCalled();
  expect(await submission.result).toBe(project);
});

it('creates the project with the tags drafted in the composer', () => {
  const { service, onSubmit } = setup();
  fireEvent.input(screen.getByRole('textbox', { name: 'Project name' }), {
    target: { value: 'Platform' },
  });
  fireEvent.click(screen.getByRole('button', { name: 'Tag ENG' }));
  expect(screen.getByRole('button', { name: 'Clear Draft' })).toBeTruthy();
  fireEvent.click(screen.getByRole('button', { name: /Create Project/ }));
  const tags = [{ propertyDefinitionId: 'team-tags', optionIds: ['eng'] }];
  expect(service.create).toHaveBeenCalledWith(
    expect.objectContaining({ name: 'Platform', tags })
  );
  expect(onSubmit.mock.calls[0][0].draft.tags).toEqual(tags);
});

it('drops a drafted tag deleted before the project is created', () => {
  const { service } = setup(commands(), {
    name: 'Platform',
    description: '',
    shareWithTeam: true,
    properties: [],
    tags: [{ propertyDefinitionId: 'team-tags', optionIds: ['eng', 'gone'] }],
  });
  fireEvent.click(screen.getByRole('button', { name: /Create Project/ }));
  expect(service.create).toHaveBeenCalledWith(
    expect.objectContaining({
      tags: [{ propertyDefinitionId: 'team-tags', optionIds: ['eng'] }],
    })
  );
});

const systemDueDate: Property = {
  ...dueDate,
  propertyId: SYSTEM_PROPERTY_IDS.DUE_DATE,
  propertyDefinitionId: SYSTEM_PROPERTY_IDS.DUE_DATE,
};

it("shows a Start pill before the Due pill, each opening its own date's picker", () => {
  const { service } = setup(commands(), undefined, false, {
    properties: [systemDueDate],
    startDatesEnabled: true,
  });
  fireEvent.input(screen.getByRole('textbox', { name: 'Project name' }), {
    target: { value: 'Launch' },
  });
  expect(
    screen
      .getAllByRole('button', { name: /^Set / })
      .map((button) => button.textContent)
  ).toEqual(['Set start date', 'Set due date']);
  expect(screen.getByLabelText('Start Date word').textContent).toBe('Start');
  expect(screen.getByLabelText('Due date word').textContent).toBe('Due');

  fireEvent.click(screen.getByRole('button', { name: 'Set due date' }));
  // A rule between the dates moves the start from the due date's picker.
  fireEvent.click(
    screen.getByRole('button', {
      name: 'Move the other date from the due picker',
    })
  );
  fireEvent.click(screen.getByRole('button', { name: /Create Project/ }));

  const start = new Date('2026-09-21T00:00:00Z');
  expect(service.create).toHaveBeenCalledWith(
    expect.objectContaining({
      properties: [
        { property: systemDueDate, value: dueValue },
        {
          property: expect.objectContaining({
            propertyDefinitionId: SYSTEM_PROPERTY_IDS.START_DATE,
          }),
          value: { valueType: 'DATE', value: start },
        },
      ],
    })
  );
  expect(
    screen.getByRole('button', {
      name: 'Move the other date from the start picker',
    })
  ).toBeTruthy();
});

it('keeps the one plain due date pill while start dates are off', () => {
  setup(commands(), undefined, false, { properties: [systemDueDate] });
  expect(
    screen
      .getAllByRole('button', { name: /^Set / })
      .map((button) => button.textContent)
  ).toEqual(['Set due date']);
  expect(screen.getByLabelText('Due date word').textContent).toBe('');
  expect(
    screen.queryByRole('button', { name: /^Move the other date/ })
  ).toBeNull();
});

it('shows a value the draft starts with that has no pill of its own, and creates with it', () => {
  const companies: Property = {
    propertyId: 'pending:companies',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.COMPANIES,
    displayName: 'Companies',
    valueType: 'ENTITY',
    specificEntityType: 'COMPANY',
    value: null,
    isMultiSelect: true,
    owner: { scope: 'system' },
    createdAt: '',
    updatedAt: '',
  };
  const acme = {
    valueType: 'ENTITY' as const,
    refs: [{ entity_id: 'acme', entity_type: 'COMPANY' as const }],
  };
  const { service } = setup(
    commands(),
    {
      name: '',
      description: '',
      shareWithTeam: true,
      properties: [{ property: companies, value: acme }],
    },
    false,
    { properties: [systemDueDate] }
  );
  expect(
    screen
      .getAllByRole('button', { name: /^Set / })
      .map((button) => button.textContent)
  ).toEqual(['Set due date', 'Set companies']);
  fireEvent.input(screen.getByRole('textbox', { name: 'Project name' }), {
    target: { value: 'Launch' },
  });
  fireEvent.click(screen.getByRole('button', { name: /Create Project/ }));
  expect(service.create).toHaveBeenCalledWith(
    expect.objectContaining({
      properties: [{ property: companies, value: acme }],
    })
  );
});

it('shows a reopened creation failure and resubmits the same draft', () => {
  const service = commands();
  const { onSubmit } = setup(service, {
    name: 'Launch',
    description: 'Goals',
    shareWithTeam: true,
    properties: [{ property: dueDate, value: dueValue }],
    error: 'offline',
  });
  expect(screen.getByRole('alert')).toHaveProperty('textContent', 'offline');
  const title = screen.getByRole('textbox', { name: 'Project name' });
  expect(title).toHaveProperty('value', 'Launch');
  expect(
    screen.getByRole('textbox', { name: 'Project description' })
  ).toHaveProperty('value', 'Goals');
  fireEvent.keyDown(title, { key: 'Enter', ctrlKey: true });
  expect(onSubmit).toHaveBeenCalledOnce();
  expect(service.create).toHaveBeenCalledWith({
    name: 'Launch',
    description: 'Goals',
    shareWithTeam: true,
    properties: [{ property: dueDate, value: dueValue }],
    tags: [],
  });
  expect(onSubmit.mock.calls[0][0].draft).not.toHaveProperty('error');
});

it('blocks empty and duplicate keyboard submits, and clears intentionally', () => {
  const service = commands();
  const { onSubmit } = setup(service);
  const title = screen.getByRole('textbox', { name: 'Project name' });
  fireEvent.keyDown(title, { key: 'Enter', metaKey: true });
  expect(service.create).not.toHaveBeenCalled();
  fireEvent.input(title, { target: { value: 'Launch' } });
  fireEvent.keyDown(title, { key: 'Enter', metaKey: true });
  fireEvent.keyDown(title, { key: 'Enter', metaKey: true });
  expect(service.create).toHaveBeenCalledOnce();
  expect(onSubmit).toHaveBeenCalledOnce();
  expect(screen.getByRole('button', { name: 'Close' })).toHaveProperty(
    'disabled',
    true
  );
  cleanup();
  const fresh = setup();
  fireEvent.input(screen.getByRole('textbox', { name: 'Project name' }), {
    target: { value: 'Discard' },
  });
  fireEvent.click(screen.getByRole('button', { name: 'Set due date' }));
  fireEvent.click(screen.getByRole('button', { name: 'Clear Draft' }));
  expect(screen.getByRole('textbox', { name: 'Project name' })).toHaveProperty(
    'value',
    ''
  );
  fireEvent.click(
    screen.getByRole('button', { name: 'Continue editing in split' })
  );
  expect(fresh.onContinueInSplit).toHaveBeenCalledWith({
    name: '',
    description: '',
    shareWithTeam: true,
    properties: [],
    tags: [],
    error: undefined,
  });
});

it('moves from the name to the description on Enter, and creates from the description', () => {
  const { service, onSubmit } = setup();
  const title = screen.getByRole('textbox', { name: 'Project name' });
  const description = screen.getByRole('textbox', {
    name: 'Project description',
  });
  fireEvent.input(title, { target: { value: 'Launch' } });
  const enter = new KeyboardEvent('keydown', {
    key: 'Enter',
    bubbles: true,
    cancelable: true,
  });
  title.dispatchEvent(enter);
  expect(enter.defaultPrevented).toBe(true);
  expect(document.activeElement).toBe(description);
  expect(service.create).not.toHaveBeenCalled();

  fireEvent.keyDown(description, { key: 'Escape' });
  expect(document.activeElement).toBe(title);
  fireEvent.keyDown(title, { key: 'ArrowDown' });
  expect(document.activeElement).toBe(description);

  fireEvent.input(description, { target: { value: 'Goals' } });
  fireEvent.click(screen.getByRole('button', { name: 'Clear Draft' }));
  expect(description).toHaveProperty('value', '');
  fireEvent.input(title, { target: { value: 'Launch' } });
  fireEvent.input(description, { target: { value: 'Goals' } });
  fireEvent.keyDown(description, { key: 'Enter', metaKey: true });
  expect(onSubmit).toHaveBeenCalledOnce();
  expect(service.create).toHaveBeenCalledWith({
    name: 'Launch',
    description: 'Goals',
    shareWithTeam: true,
    properties: [],
    tags: [],
  });
});

it('keeps the project name focused after the popover applies initial focus', async () => {
  setup(commands(), undefined, true);
  await screen.findByRole('dialog');
  // Kobalte applies its default initial focus on the next timer, after child onMount.
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(document.activeElement).toBe(
    screen.getByRole('textbox', { name: 'Project name' })
  );
});

it('keeps the record a project starts from through Clear Draft', () => {
  const companies: Property = {
    propertyId: 'pending:companies',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.COMPANIES,
    displayName: 'Companies',
    valueType: 'ENTITY',
    specificEntityType: 'COMPANY',
    value: null,
    isMultiSelect: true,
    owner: { scope: 'system' },
    createdAt: '',
    updatedAt: '',
  };
  const linked = [
    {
      property: companies,
      value: {
        valueType: 'ENTITY' as const,
        refs: [{ entity_id: 'acme', entity_type: 'COMPANY' as const }],
      },
    },
  ];
  setup(
    commands(),
    {
      name: '',
      description: '',
      shareWithTeam: true,
      properties: linked,
      preset: linked,
    },
    false,
    { properties: [systemDueDate] }
  );
  const clearDraft = () =>
    screen.queryByRole('button', { name: 'Clear Draft' });
  expect(clearDraft()).toBeNull();

  const name = screen.getByRole('textbox', {
    name: 'Project name',
  }) as HTMLInputElement;
  fireEvent.input(name, { target: { value: 'Launch' } });
  fireEvent.click(clearDraft() as HTMLElement);

  expect(name.value).toBe('');
  expect(screen.getByRole('button', { name: 'Set companies' })).toBeTruthy();
  expect(clearDraft()).toBeNull();
});
