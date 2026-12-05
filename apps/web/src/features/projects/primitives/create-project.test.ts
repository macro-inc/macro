import { resolveTemplateDates } from '@app/features/templates/core/dates';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { cleanup, render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { ok, type Result } from 'neverthrow';
import {
  createComponent,
  createMemo,
  createRoot,
  createSignal,
  Suspense,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { validStarterTasks } from '../../project-templates/core/template';
import { projectTemplateApplyInput } from '../../project-templates/queries/application';
import { useProjectTemplates } from '../../project-templates/queries/templates';
import type {
  ProjectCreationInput,
  ProjectsContext,
} from '../context/projects-context';
import type { ProjectDetail } from '../core/project';
import { createProjectComposer, failedProjectDraft } from './create-project';
import { withProjectPropertyValue } from './property-draft';

const templateApi = vi.hoisted(() => ({
  list: vi.fn(),
  get: vi.fn(),
  remove: vi.fn(),
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: () => () => ({ enabled: true }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'viewer' }));
vi.mock('@queries/team/teams', () => ({
  useUserTeamsQuery: () => ({
    isSuccess: true,
    isPending: false,
    data: [{ id: 'team', name: 'Team' }],
  }),
}));
vi.mock('@queries/properties/definitions', () => ({
  useListPropertiesQuery: () => ({
    data: [],
    isPending: false,
    isError: false,
  }),
}));
vi.mock('@service-storage/project-templates', () => ({
  listProjectTemplates: templateApi.list,
  getProjectTemplate: templateApi.get,
  deleteProjectTemplate: templateApi.remove,
}));

const project: ProjectDetail = {
  id: 'project-id',
  name: 'Release',
  updatedAt: '',
  createdAt: '',
  ownerId: 'owner',
  memberIds: [],
  taskIds: [],
  access: 'owner',
};
function commands() {
  return {
    createTask: vi.fn(async () => null),
    pending: () => false,
    create: vi.fn(async () => project),
    rename: vi.fn(async () => {}),
    setMembers: vi.fn(async () => {}),
    assignTasks: vi.fn(async () => []),
    delete: vi.fn(async () => {}),
    deleteMany: vi.fn(async (): Promise<string[]> => []),
    saveProperties: vi.fn(async () => {}),
    saveProperty: vi.fn(async () => {}),
  } satisfies ReturnType<ProjectsContext['createCommands']>;
}

const dueDate = {
  propertyId: 'due',
  propertyDefinitionId: 'due',
  displayName: 'Due date',
  valueType: 'DATE',
  value: null,
  isMultiSelect: false,
  isMetadata: false,
  isSystemProperty: true,
  owner: { scope: 'system' },
  createdAt: '',
  updatedAt: '',
} satisfies Property;
const dueValue = {
  valueType: 'DATE' as const,
  value: new Date('2026-10-01T00:00:00Z'),
};

describe('project creation', () => {
  it('submits once with its values, defaulting team sharing and leaving unset properties to the server', () =>
    createRoot(async (dispose) => {
      const service = commands();
      const composer = createProjectComposer(service);
      composer.setName('  Release  ');
      composer.setDescription('Goals');
      composer.saveDraft(dueDate, dueValue);
      const submission = composer.submit();
      expect(composer.pending()).toBe(true);
      expect(composer.submit()).toBeUndefined();
      expect(service.create).toHaveBeenCalledOnce();
      expect(service.create).toHaveBeenCalledWith({
        name: 'Release',
        description: 'Goals',
        shareWithTeam: true,
        properties: [{ property: dueDate, value: dueValue }],
        tags: [],
      });
      expect(service.saveProperty).not.toHaveBeenCalled();
      expect(await submission?.result).toBe(project);
      dispose();
    }));

  it('drafts tags per tag set, drops emptied sets, and clears them', () =>
    createRoot((dispose) => {
      const service = commands();
      const composer = createProjectComposer(service);
      composer.setTagOptionIds('team-tags', ['eng', 'ops']);
      composer.setTagOptionIds('my-tags', ['mine']);
      composer.setTagOptionIds('my-tags', []);
      expect(composer.tagOptionIds('team-tags')).toEqual(['eng', 'ops']);
      expect(composer.snapshot().tags).toEqual([
        { propertyDefinitionId: 'team-tags', optionIds: ['eng', 'ops'] },
      ]);
      composer.clear();
      expect(composer.tags()).toEqual([]);
      composer.setName('Ops');
      composer.setTagOptionIds('team-tags', ['ops']);
      composer.submit();
      expect(service.create).toHaveBeenCalledWith(
        expect.objectContaining({
          tags: [{ propertyDefinitionId: 'team-tags', optionIds: ['ops'] }],
        })
      );
      dispose();
    }));

  it('does not submit an unnamed project', () =>
    createRoot((dispose) => {
      const service = commands();
      const composer = createProjectComposer(service);
      composer.setName('   ');
      expect(composer.submit()).toBeUndefined();
      expect(composer.pending()).toBe(false);
      expect(service.create).not.toHaveBeenCalled();
      dispose();
    }));

  it("reopens a failure with its draft and the server's reason", () => {
    const draft = {
      name: 'Release',
      description: '',
      shareWithTeam: true,
      properties: [{ property: dueDate, value: dueValue }],
    };
    expect(failedProjectDraft(draft, new Error('Name is too long'))).toEqual({
      ...draft,
      error: 'Name is too long',
    });
    expect(failedProjectDraft(draft, 'offline')).toEqual({
      ...draft,
      error: 'Could not create project.',
    });
  });
});

it('applies project defaults without losing launch presets and retains a retry identity', () =>
  createRoot((dispose) => {
    const service = commands();
    const composer = createProjectComposer(service);
    composer.applyTemplate(
      {
        id: 'template',
        name: 'Release template',
        revision: 2,
        teamId: null,
        canManage: true,
        contents: {
          title: 'Release',
          descriptionMarkdown: 'Checklist',
          shareWithTeam: false,
          propertyIds: ['due'],
          propertyDefaults: { due: dueValue },
          starterTasks: [],
        },
      },
      [dueDate]
    );
    expect(composer.name()).toBe('Release');
    expect(composer.description()).toBe('Checklist');
    expect(composer.shareWithTeam()).toBe(false);
    const first = composer.snapshot();
    const submission = composer.submit();
    expect(first.templateApplication?.creationId).toBeTruthy();
    expect(submission?.draft.templateApplication).toEqual(
      first.templateApplication
    );
    if (!submission) throw new Error('Expected a project submission');
    const reopened = createProjectComposer(
      service,
      failedProjectDraft(submission.draft, new Error('Retry'))
    );
    expect(reopened.snapshot().templateApplication).toEqual(
      first.templateApplication
    );
    const recovery = reopened.snapshot();
    if (!recovery.templateApplication)
      throw new Error('Expected template intent');
    recovery.templateApplication.request = projectTemplateApplyInput(
      recovery,
      'UTC'
    );
    const locked = createProjectComposer(service, recovery, () => false);
    const original = locked.snapshot();
    locked.setName('Changed');
    locked.setDescription('Changed');
    locked.setShareWithTeam(true);
    locked.saveDraft(dueDate, { valueType: 'DATE', value: null });
    locked.detachTemplate();
    expect(locked.recovering()).toBe(true);
    expect(locked.snapshot()).toEqual(original);
    expect(locked.submit()?.draft.templateApplication?.request).toEqual(
      recovery.templateApplication.request
    );
    const cleared = createProjectComposer(service, recovery);
    cleared.clear();
    expect(cleared.recovering()).toBe(false);
    cleared.setName('Different project');
    expect(cleared.name()).toBe('Different project');
    dispose();
  }));

it('starts a template draft without tags, then sends the tags drafted on it with the template', () =>
  createRoot((dispose) => {
    const composer = createProjectComposer(commands());
    composer.setTagOptionIds('team-tags', ['before']);
    composer.applyTemplate(
      {
        id: 'template',
        name: 'Release template',
        revision: 1,
        teamId: null,
        canManage: true,
        contents: {
          title: 'Release',
          descriptionMarkdown: '',
          propertyIds: [],
          propertyDefaults: {},
          starterTasks: [],
        },
      },
      []
    );
    expect(composer.tags()).toEqual([]);
    expect(composer.templateDirty()).toBe(false);
    composer.setTagOptionIds('team-tags', ['eng', 'ops']);
    expect(composer.templateDirty()).toBe(true);
    const submission = composer.submit();
    if (!submission) throw new Error('Expected a project submission');
    const request = projectTemplateApplyInput(submission.draft, 'UTC');
    expect(request.project.propertyValues).toContainEqual({
      propertyDefinitionId: 'team-tags',
      value: { type: 'multi_select_option', option_ids: ['eng', 'ops'] },
    });
    const recovery = failedProjectDraft(submission.draft, new Error('Retry'));
    if (!recovery.templateApplication)
      throw new Error('Expected template intent');
    recovery.templateApplication.request = request;
    const locked = createProjectComposer(commands(), recovery);
    locked.setTagOptionIds('team-tags', []);
    expect(locked.tagOptionIds('team-tags')).toEqual(['eng', 'ops']);
    dispose();
  }));

it('anchors both starter-task offsets to the project start', () => {
  const result = resolveTemplateDates(
    {
      start: { type: 'relative', days: 5 },
      due: { type: 'relative', days: 7 },
    },
    new Date('2026-12-01T00:00:00Z'),
    'UTC',
    undefined,
    true
  );
  expect(result.start?.toISOString()).toBe('2026-12-06T00:00:00.000Z');
  expect(result.due?.toISOString()).toBe('2026-12-08T00:00:00.000Z');
});

it('retains launch properties missing from the current definition list', () =>
  createRoot((dispose) => {
    const preset = [{ property: dueDate, value: dueValue }];
    const composer = createProjectComposer(commands(), {
      name: '',
      description: '',
      shareWithTeam: true,
      properties: preset,
      preset,
    });
    composer.applyTemplate(
      {
        id: 'template',
        name: 'Template',
        revision: 1,
        canManage: true,
        teamId: null,
        contents: {
          title: 'Project',
          descriptionMarkdown: '',
          propertyIds: [],
          propertyDefaults: {},
          starterTasks: [],
        },
      },
      []
    );
    expect(composer.snapshot().properties).toEqual(preset);
    dispose();
  }));

it('keeps a calculated project due date linked until directly edited', () =>
  createRoot((dispose) => {
    const due = {
      ...dueDate,
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.DUE_DATE,
    };
    const composer = createProjectComposer(commands());
    composer.applyTemplate(
      {
        id: 'dates',
        name: 'Dates',
        revision: 1,
        canManage: true,
        teamId: null,
        contents: {
          title: 'Release',
          descriptionMarkdown: '',
          propertyIds: [],
          propertyDefaults: {},
          starterTasks: [],
          dates: {
            start: { type: 'fixed', date: '2026-12-01' },
            due: { type: 'relative', days: 14 },
          },
        },
      },
      [due]
    );
    expect(
      composer.drafts().get(SYSTEM_PROPERTY_IDS.START_DATE)?.value
    ).toMatchObject({ value: new Date(2026, 11, 1) });
    composer.dateDefaults.setAbsolute('start', new Date(2026, 11, 3));
    expect(
      composer.drafts().get(SYSTEM_PROPERTY_IDS.DUE_DATE)?.value
    ).toMatchObject({ value: new Date(2026, 11, 17) });
    composer.saveDraft(due, {
      valueType: 'DATE',
      value: new Date(2026, 11, 20),
    });
    composer.dateDefaults.setAbsolute('start', new Date(2026, 11, 4));
    expect(
      composer.drafts().get(SYSTEM_PROPERTY_IDS.DUE_DATE)?.value
    ).toMatchObject({ value: new Date(2026, 11, 20) });
    const beforeSubmit = composer.snapshot().templateDateState;
    const submission = composer.submit();
    expect(submission?.draft.templateDateState).toEqual(beforeSubmit);
    dispose();
  }));

it('rejects oversized or incomplete starter task lists', () => {
  const task = {
    key: 'task',
    contents: {
      title: 'Task',
      descriptionMarkdown: '',
      propertyIds: [],
      propertyDefaults: {},
    },
    assignee: { kind: 'unassigned' as const },
  };
  expect(
    validStarterTasks(
      Array.from({ length: 100 }, (_, index) => ({
        ...task,
        key: String(index),
      }))
    )
  ).toBe(true);
  expect(
    validStarterTasks(
      Array.from({ length: 101 }, (_, index) => ({
        ...task,
        key: String(index),
      }))
    )
  ).toBe(false);
  expect(
    validStarterTasks([{ ...task, contents: { ...task.contents, title: '' } }])
  ).toBe(false);
  expect(
    validStarterTasks([{ ...task, assignee: { kind: 'person', userId: '' } }])
  ).toBe(false);
});

it('retains a transport-captured request in the failed submission draft', async () => {
  await createRoot(async (dispose) => {
    const service = {
      ...commands(),
      create: vi.fn(async (input: ProjectCreationInput) => {
        await Promise.resolve();
        if (!input.templateApplication)
          throw new Error('Expected template intent');
        input.templateApplication.request = projectTemplateApplyInput(
          input,
          'UTC'
        );
        throw new Error('Retry');
      }),
    };
    const composer = createProjectComposer(service);
    composer.applyTemplate({
      id: 'template',
      name: 'Template',
      revision: 1,
      canManage: true,
      teamId: null,
      contents: {
        title: 'Release',
        descriptionMarkdown: '',
        propertyIds: [],
        propertyDefaults: {},
        starterTasks: [],
      },
    });
    const submission = composer.submit();
    if (!submission) throw new Error('Expected submission');
    await expect(submission.result).rejects.toThrow('Retry');
    expect(submission.draft.templateApplication?.request).toMatchObject({
      templateId: 'template',
      revision: 1,
      timeZone: 'UTC',
      project: { name: 'Release' },
    });
    const reopened = createProjectComposer(
      service,
      failedProjectDraft(submission.draft, new Error('Retry'))
    );
    expect(reopened.recovering()).toBe(true);
    dispose();
  });
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

it('keeps pending template pages from suspending their consumer', async () => {
  const response = Promise.withResolvers<Result<[], never>>();
  const started = Promise.withResolvers<void>();
  templateApi.list.mockReset().mockImplementation(() => {
    started.resolve();
    return response.promise;
  });
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const [open, setOpen] = createSignal(false);
  let suspended = false;
  let source!: ReturnType<ReturnType<typeof useProjectTemplates>['source']>;
  const view = render(() =>
    createComponent(QueryClientProvider, {
      client,
      get children() {
        source = useProjectTemplates().source(open);
        return createComponent(Suspense, {
          get fallback() {
            suspended = true;
            return null;
          },
          get children() {
            const count = createMemo(() => source.templates().length);
            return createComponent(Dynamic, {
              component: 'span',
              get children() {
                return count().toString();
              },
            });
          },
        });
      },
    })
  );

  const beforeOpen = view.container.textContent;
  setOpen(true);
  await started.promise;
  expect(source.loading()).toBe(true);
  expect(suspended).toBe(false);
  expect(view.container.textContent).toBe('0');
  expect(beforeOpen).toBe('0');
  response.resolve(ok([]));
});

it('loads one page on opening, then follows the last ID and resolves a selected template by ID', async () => {
  const first = Array.from({ length: 100 }, (_, index) => ({
    id: `template-${index}`,
    name: `Template ${index}`,
    revision: 1,
    teamId: null,
    canManage: true,
    configuration: {
      descriptionMarkdown: '',
      propertyIds: [],
      defaults: [],
    },
  }));
  const next = { ...first[0], id: 'later', name: 'Later' };
  templateApi.list.mockResolvedValueOnce(ok(first));
  templateApi.list.mockRejectedValueOnce(new Error('Next page unavailable'));
  templateApi.list.mockResolvedValueOnce(ok([next]));
  templateApi.get.mockResolvedValue(ok(next));
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const [open, setOpen] = createSignal(false);
  let source!: ReturnType<ReturnType<typeof useProjectTemplates>['source']>;
  render(() =>
    createComponent(QueryClientProvider, {
      client,
      get children() {
        source = useProjectTemplates().source(open);
        return null;
      },
    })
  );

  expect(templateApi.list).not.toHaveBeenCalled();
  setOpen(true);
  await vi.waitFor(() => expect(source.templates()).toHaveLength(100));
  expect(templateApi.list).toHaveBeenCalledTimes(1);
  expect(source.hasMore()).toBe(true);
  expect((await source.findById('later'))?.id).toBe('later');
  expect(source.templates()).toHaveLength(100);
  await source.loadMore();
  await vi.waitFor(() => expect(source.error()).toBe(true));
  expect(source.templates()).toHaveLength(100);
  await source.refresh();
  await vi.waitFor(() => expect(source.templates()).toHaveLength(101));
  expect(templateApi.list).toHaveBeenLastCalledWith(
    'team',
    expect.any(AbortSignal),
    'template-99'
  );
  expect(source.templates().at(-1)?.id).toBe('later');
  expect(source.hasMore()).toBe(false);
  expect((await source.findById('later'))?.id).toBe('later');
  expect(templateApi.get).toHaveBeenCalledWith('later');
});

it('removes a template immediately without losing the server pagination cursor or waiting for refresh', async () => {
  const first = Array.from({ length: 100 }, (_, index) => ({
    id: `deleting-${index}`,
    name: `Template ${index}`,
    revision: 1,
    teamId: null,
    canManage: true,
    configuration: { descriptionMarkdown: '', propertyIds: [], defaults: [] },
  }));
  const deletion = Promise.withResolvers<ReturnType<typeof ok<void>>>();
  const refresh = Promise.withResolvers<Result<typeof first, never>>();
  templateApi.list
    .mockReset()
    .mockResolvedValueOnce(ok(first))
    .mockReturnValueOnce(refresh.promise);
  templateApi.remove.mockReset().mockReturnValueOnce(deletion.promise);
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  let templates!: ReturnType<typeof useProjectTemplates>;
  let source!: ReturnType<ReturnType<typeof useProjectTemplates>['source']>;
  render(() =>
    createComponent(QueryClientProvider, {
      client,
      get children() {
        templates = useProjectTemplates();
        source = templates.source(() => true);
        return null;
      },
    })
  );
  await vi.waitFor(() => expect(source.templates()).toHaveLength(100));
  const target = source.templates()[99];
  const pending = templates.remove(target);
  await vi.waitFor(() => expect(source.templates()).toHaveLength(99));
  expect(source.hasMore()).toBe(true);
  await source.loadMore();
  await source.refresh();
  expect(templateApi.list).toHaveBeenCalledTimes(1);
  deletion.resolve(ok(undefined));
  await pending;
  await vi.waitFor(() => expect(templateApi.list).toHaveBeenCalledTimes(2));
  refresh.resolve(ok(first.slice(0, 99)));
});

it('does not refetch over a pending deletion and restores only failed deletions', async () => {
  const first = ['first', 'second'].map((id) => ({
    id,
    name: id,
    revision: 1,
    teamId: null,
    canManage: true,
    configuration: { descriptionMarkdown: '', propertyIds: [], defaults: [] },
  }));
  const firstDelete = Promise.withResolvers<ReturnType<typeof ok<void>>>();
  const secondDelete = Promise.withResolvers<ReturnType<typeof ok<void>>>();
  templateApi.list
    .mockReset()
    .mockResolvedValueOnce(ok(first))
    .mockResolvedValue(ok([first[1]]));
  templateApi.remove
    .mockReset()
    .mockReturnValueOnce(firstDelete.promise)
    .mockReturnValueOnce(secondDelete.promise);
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  let templates!: ReturnType<typeof useProjectTemplates>;
  let source!: ReturnType<ReturnType<typeof useProjectTemplates>['source']>;
  render(() =>
    createComponent(QueryClientProvider, {
      client,
      get children() {
        templates = useProjectTemplates();
        source = templates.source(() => true);
        return null;
      },
    })
  );
  await vi.waitFor(() => expect(source.templates()).toHaveLength(2));
  const [firstTemplate, secondTemplate] = source.templates();
  const firstPending = templates.remove(firstTemplate);
  const secondPending = templates
    .remove(secondTemplate)
    .catch((error: unknown) => error);
  await vi.waitFor(() => expect(source.templates()).toHaveLength(0));
  firstDelete.resolve(ok(undefined));
  await firstPending;
  expect(templateApi.list).toHaveBeenCalledTimes(1);
  secondDelete.reject(new Error('Delete failed'));
  expect(await secondPending).toBeInstanceOf(Error);
  await vi.waitFor(() =>
    expect(source.templates().map((template) => template.id)).toEqual([
      'second',
    ])
  );
});

it('keeps whether a drafted date has its time of day, and drops it for a whole day', () => {
  const at = new Date(2026, 10, 26, 14);
  const timed = withProjectPropertyValue(dueDate, {
    valueType: 'DATE',
    value: at,
    hasTime: true,
  });
  expect(timed).toMatchObject({ value: at, hasTime: true });

  const day = withProjectPropertyValue(timed, {
    valueType: 'DATE',
    value: new Date(2026, 10, 27),
  });
  expect(day).toMatchObject({ value: new Date(2026, 10, 27) });
  expect('hasTime' in day).toBe(false);
});
