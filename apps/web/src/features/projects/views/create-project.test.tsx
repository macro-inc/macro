import { Dialog } from '@app/components/ui/components/Dialog';
import { Layer } from '@app/components/ui/components/Layer';
import { focusPopoverInput } from '@components/app/split-layout/utils/focusPopoverInput';
import type { EditorControls } from '@core/component/LexicalMarkdown/builder/types';
import { fireAndForget } from '@core/util/fireAndForget';
import type { StartDueEditorProps } from '@property/editors/popover/StartDueEditor';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
import { type ComponentProps, createRoot, createSignal, Show } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import type { ProjectTemplates } from '../../project-templates/context/project-templates';
import type { SavedProjectTemplate } from '../../project-templates/core/template';
import {
  TemplateDropdown,
  TemplatePicker,
} from '../../templates/components/template-picker';
import { createTemplateDiscardGuard } from '../../templates/views/shared/template-discard';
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

const confirmation = vi.hoisted(() => vi.fn(async () => false));
vi.mock('@ui', async () => ({
  ...(await import('@app/components/ui/components/Button')),
  ...(await import('@app/components/ui/components/Checkbox')),
  ...(await import('@app/components/ui/components/EntityComposer')),
  ...(await import('@app/components/ui/components/ToggleSwitch')),
  ...(await import('@app/components/ui/components/Dialog')),
  ...(await import('@app/components/ui/components/Dropdown')),
  ...(await import('@app/components/ui/utils/classname')),
  confirmDialog: confirmation,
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
beforeEach(() => {
  vi.stubGlobal('scrollTo', vi.fn());
  // Menu searches focus through an IntersectionObserver, which jsdom lacks.
  vi.stubGlobal(
    'IntersectionObserver',
    class {
      observe() {}
      unobserve() {}
      disconnect() {}
    }
  );
  confirmation.mockReset().mockResolvedValue(false);
});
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
  dates: {
    properties?: Property[];
    startDatesEnabled?: boolean;
    templates?: ProjectTemplates;
    // The depth of the menu the dialog was opened from.
    openerDepth?: 2;
  } = {}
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
    templates: dates.templates,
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
  const host = () => (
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
  );
  const view = render(() => (
    <Show when={dates.openerDepth} fallback={host()}>
      {(depth) => <Layer depth={depth()}>{host()}</Layer>}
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
  });
  expect(service.saveProperty).not.toHaveBeenCalled();
  expect(onSubmit).toHaveBeenCalledOnce();
  const [submission] = onSubmit.mock.calls[0];
  expect(submission.draft).toEqual({
    name: '  Launch  ',
    description: 'Ship **it**',
    shareWithTeam: false,
    properties: [{ property: dueDate, value: dueValue }],
  });
  // The host closes the composer; the view never waits for the server.
  expect(onClose).not.toHaveBeenCalled();
  expect(await submission.result).toBe(project);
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

// Opened as a dialog from a pill menu (depth 2), the composer scopes its
// nested layers to a split panel's depth (LayerScope): its template menu is the
// standard depth 2, not 3, and nothing inside the composer gets a data-depth.
it('opens its menus at the standard depth in a dialog opened from a menu', async () => {
  const template: SavedProjectTemplate = {
    id: 'launch',
    name: 'Launch plan',
    revision: 1,
    teamId: null,
    canManage: false,
    contents: {
      propertyIds: [],
      propertyDefaults: {},
      descriptionMarkdown: '',
      starterTasks: [],
    },
  };
  const templates: ProjectTemplates = {
    enabled: () => true,
    userId: () => 'owner',
    team: () => undefined,
    source: () => ({
      templates: () => [template],
      loading: () => false,
      error: () => false,
      hasMore: () => false,
      loadingMore: () => false,
      loadMore: async () => {},
      findById: async () => template,
      refresh: async () => {},
    }),
    editorSources: () => {
      throw new Error('Unused editor');
    },
    save: async () => template,
    remove: async () => {},
    capture: async () => template.contents,
  };
  setup(
    commands(),
    {
      name: 'Launch',
      description: '',
      shareWithTeam: true,
      properties: [],
      templateApplication: { creationId: 'creation', template },
    },
    true,
    { templates, openerDepth: 2 }
  );
  const trigger = screen.getByText('Launch plan').closest('button');
  if (!trigger) throw new Error('Missing template picker trigger');
  fireEvent.keyDown(trigger, { key: 'ArrowDown' });
  const menu = await screen.findByRole('menu');
  expect(menu.closest('[data-layer]')?.getAttribute('data-depth')).toBe('2');
  expect(trigger.closest('[data-layer]')).toBeNull();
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

it('loads the next template page on scrolling without changing task picker defaults', () => {
  const select = vi.fn();
  const [loading, setLoading] = createSignal(false);
  const loadMore = vi.fn(() => setLoading(true));
  const [items, setItems] = createSignal([
    { key: 'first', label: 'First', shared: false, select: () => {} },
  ]);
  render(() => (
    <TemplatePicker
      open
      onOpenChange={() => {}}
      items={items()}
      selectedKey="none"
      selectedLabel="None"
      teamName="Team"
      dirty={false}
      pending={false}
      loading={false}
      error={false}
      hasMore
      loadingMore={loading()}
      loadMore={loadMore}
      onSelectNone={() => {}}
      onRetry={() => {}}
    />
  ));
  const dialog = screen.getByRole('dialog');
  const list = dialog.querySelector('.overflow-y-auto');
  if (!(list instanceof HTMLElement))
    throw new Error('Missing scroll container');
  Object.defineProperties(list, {
    scrollHeight: { value: 400, configurable: true },
    clientHeight: { value: 100, configurable: true },
    scrollTop: { value: 100, configurable: true, writable: true },
  });
  fireEvent.scroll(list);
  expect(loadMore).not.toHaveBeenCalled();
  list.scrollTop = 230;
  fireEvent.scroll(list);
  expect(loadMore).toHaveBeenCalledTimes(1);
  fireEvent.scroll(list);
  expect(loadMore).toHaveBeenCalledTimes(1);
  setItems([
    ...items(),
    { key: 'later', label: 'Later', shared: false, select },
  ]);
  setLoading(false);
  fireEvent.click(screen.getByRole('button', { name: 'Later' }));
  expect(select).toHaveBeenCalledTimes(1);
});

it('keeps pagination reachable when searching only the loaded templates', () => {
  const loadMore = vi.fn();
  render(() => (
    <TemplatePicker
      open
      onOpenChange={() => {}}
      items={[]}
      selectedKey="none"
      selectedLabel="None"
      teamName="Team"
      dirty={false}
      pending={false}
      loading={false}
      error={false}
      hasMore
      loadMore={loadMore}
      onSelectNone={() => {}}
      onRetry={() => {}}
    />
  ));
  const input = screen.getByRole('dialog').querySelector('input');
  if (!(input instanceof HTMLInputElement))
    throw new Error('Missing search input');
  fireEvent.input(input, { target: { value: 'later page' } });
  fireEvent.click(screen.getByRole('button', { name: 'Show more' }));
  expect(loadMore).toHaveBeenCalledOnce();
});

it('does not detach a selected template that is absent from the loaded pages', async () => {
  const later: SavedProjectTemplate = {
    id: 'later',
    name: 'Later',
    revision: 1,
    teamId: null,
    canManage: false,
    contents: {
      propertyIds: [],
      propertyDefaults: {},
      descriptionMarkdown: '',
      starterTasks: [],
    },
  };
  const findById = vi.fn(async () => later);
  const capabilities: ProjectTemplates = {
    enabled: () => true,
    userId: () => 'owner',
    team: () => undefined,
    source: () => ({
      templates: () => [{ ...later, id: 'first', name: 'First' }],
      loading: () => false,
      error: () => false,
      hasMore: () => true,
      loadingMore: () => false,
      loadMore: async () => {},
      findById,
      refresh: async () => {},
    }),
    editorSources: () => {
      throw new Error('Unused editor');
    },
    save: async () => later,
    remove: async () => {},
    capture: async () => later.contents,
  };
  const { onContinueInSplit } = setup(
    commands(),
    {
      name: 'Launch',
      description: '',
      shareWithTeam: true,
      properties: [],
      templateApplication: { creationId: 'creation', template: later },
    },
    false,
    { templates: capabilities }
  );
  const trigger = screen.getByText('Later').closest('button');
  if (!trigger) throw new Error('Missing template picker trigger');
  fireEvent.keyDown(trigger, { key: 'ArrowDown' });
  await vi.waitFor(() => expect(findById).toHaveBeenCalledWith('later'));
  fireEvent.keyDown(document.activeElement ?? trigger, { key: 'Escape' });
  fireEvent.click(
    screen.getByRole('button', { name: 'Continue editing in split' })
  );
  expect(onContinueInSplit).toHaveBeenCalledWith(
    expect.objectContaining({
      templateApplication: expect.objectContaining({
        template: expect.objectContaining({ id: 'later' }),
      }),
    })
  );
});

it('closes pristine editors directly and confirms changed editor dismissals', async () => {
  const discard = vi.fn();
  const [dirty, setDirty] = createSignal(false);
  const session = createRoot((dispose) => {
    const close = createTemplateDiscardGuard({
      dirty,
      pending: () => false,
      discard,
    });
    close();
    expect(discard).toHaveBeenCalledOnce();
    expect(confirmation).not.toHaveBeenCalled();
    return { dispose, close };
  });
  setDirty(true);
  session.close();
  await Promise.resolve();
  expect(confirmation).toHaveBeenCalledOnce();
  expect(discard).toHaveBeenCalledOnce();
  confirmation.mockResolvedValue(true);
  session.close();
  await Promise.resolve();
  expect(discard).toHaveBeenCalledTimes(2);
  session.dispose();
});

it('does not dismiss or open a discard prompt while an editor save is pending', () => {
  const discard = vi.fn();
  createRoot((dispose) => {
    createTemplateDiscardGuard({
      dirty: () => true,
      pending: () => true,
      discard,
    })();
    expect(discard).not.toHaveBeenCalled();
    expect(confirmation).not.toHaveBeenCalled();
    dispose();
  });
});

it('opens template editing after the picker has completed dismissal', async () => {
  const events: string[] = [];
  const [open, setOpen] = createSignal(true);
  const edit = vi.fn(() => events.push('edit'));
  render(() => (
    <Show when={open()}>
      <TemplatePicker
        open
        onOpenChange={(value) => {
          if (!value) {
            events.push('close');
            setOpen(false);
          }
        }}
        items={[
          {
            key: 'template',
            label: 'Template',
            shared: false,
            select: () => {},
            edit,
          },
        ]}
        selectedKey="none"
        selectedLabel="None"
        teamName="Team"
        dirty={false}
        pending={false}
        loading={false}
        error={false}
        onSelectNone={() => {}}
        onRetry={() => {}}
      />
    </Show>
  ));
  fireEvent.click(
    screen.getByRole('button', { name: 'Edit template Template' })
  );
  expect(events).toEqual(['close']);
  await Promise.resolve();
  expect(events).toEqual(['close', 'edit']);
  expect(edit).toHaveBeenCalledOnce();
});

it('does not offer an active Edit action while template fields are loading', () => {
  const edit = vi.fn();
  render(() => (
    <TemplatePicker
      open
      onOpenChange={() => {}}
      items={[
        {
          key: 'template',
          label: 'Template',
          shared: false,
          select: () => {},
          edit,
        },
      ]}
      selectedKey="none"
      selectedLabel="None"
      teamName="Team"
      dirty={false}
      pending={false}
      loading
      error={false}
      onSelectNone={() => {}}
      onRetry={() => {}}
    />
  ));
  fireEvent.click(
    screen.getByRole('button', { name: 'Edit template Template' })
  );
  expect(edit).not.toHaveBeenCalled();
});

it.each([TemplatePicker, TemplateDropdown])(
  'keeps loaded template selection open until property definitions are ready (%#)',
  (Picker) => {
    const [loading, setLoading] = createSignal(true);
    const [open, setOpen] = createSignal(true);
    const [selected, setSelected] = createSignal('none');
    render(() => (
      <Picker
        open={open()}
        onOpenChange={setOpen}
        disabled={false}
        items={[
          {
            key: 'template',
            label: 'Template',
            shared: false,
            select: () => setSelected('template'),
          },
        ]}
        selectedKey={selected()}
        selectedLabel="None"
        teamName="Team"
        dirty={false}
        pending={false}
        loading={loading()}
        error={false}
        onSelectNone={() => setSelected('none')}
        onRetry={() => {}}
      />
    ));

    const option = screen.getByRole(
      Picker === TemplatePicker ? 'button' : 'menuitemradio',
      { name: 'Template' }
    );
    fireEvent.click(option);
    fireEvent.keyDown(option, { key: 'Enter' });
    expect(selected()).toBe('none');
    expect(open()).toBe(true);
    setLoading(false);
    if (Picker === TemplateDropdown)
      fireEvent.keyDown(option, { key: 'Enter' });
    else fireEvent.click(option);
    expect(selected()).toBe('template');
    expect(open()).toBe(false);
  }
);
