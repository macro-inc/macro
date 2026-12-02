import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import type { Property } from '@property/types';
import {
  ConfirmDialog,
  Dialog,
  type ManagedDialogProps,
  openDialog,
} from '@ui';
import deepEqual from 'fast-deep-equal';
import {
  type Accessor,
  createEffect,
  createSignal,
  getOwner,
  on,
  onCleanup,
  Show,
} from 'solid-js';
import { createStore, unwrap } from 'solid-js/store';
import {
  type ProjectsContext,
  ProjectsProvider,
  useProjectsContext,
} from '../../projects/context/projects-context';
import type { ProjectComposer } from '../../projects/primitives/create-project';
import { CreateProject } from '../../projects/views/create-project';
import type { TemplateContents } from '../../templates/core/contents';
import { TemplateSelector } from '../../templates/template-selector';
import { createTemplateDiscardGuard } from '../../templates/views/shared/template-discard';
import type {
  ProjectTemplateEditorSession,
  ProjectTemplates,
} from '../context/project-templates';
import {
  type ProjectTemplateContents,
  type SavedProjectTemplate,
  validStarterTasks,
} from '../core/template';
import {
  projectTemplateContents,
  projectTemplateDraft,
} from '../primitives/editor';

export function ProjectTemplateControls(props: {
  composer: ProjectComposer;
  definitions: {
    properties: Accessor<readonly Property[]>;
    loading: Accessor<boolean>;
  };
  capabilities: ProjectTemplates;
  onApplied(): void;
}) {
  const context = useProjectsContext();
  const [open, setOpen] = createSignal(false);
  const source = props.capabilities.source(open);
  const owner = getOwner();
  const [updating, setUpdating] = createSignal(false);
  let active = true;
  onCleanup(() => {
    active = false;
  });
  const busy = () =>
    props.composer.pending() || props.composer.recovering() || updating();
  const selected = () => props.composer.template();
  let lookupVersion = 0;
  createEffect(
    on(
      () =>
        [
          open(),
          source.loading(),
          source.error(),
          source.templates(),
          selected()?.id,
        ] as const,
      ([isOpen, loading, error, templates, id]) => {
        const version = ++lookupVersion;
        if (
          !isOpen ||
          loading ||
          error ||
          !id ||
          templates.some((item) => item.id === id)
        )
          return;
        const viewer = props.capabilities.userId();
        const team = props.capabilities.team()?.id;
        fireAndForget(
          (async () => {
            const template = await source.findById(id);
            if (
              !template &&
              active &&
              lookupVersion === version &&
              selected()?.id === id &&
              props.capabilities.userId() === viewer &&
              props.capabilities.team()?.id === team
            )
              props.composer.detachTemplate();
          })(),
          'project-template-lookup'
        );
      }
    )
  );
  const apply = (template: SavedProjectTemplate, preserveText = false) => {
    if (
      !props.capabilities.enabled() ||
      props.composer.pending() ||
      props.composer.recovering() ||
      props.definitions.loading()
    )
      return;
    const previous = props.composer.snapshot();
    props.composer.applyTemplate(
      structuredClone(unwrap(template)),
      props.definitions.properties()
    );
    if (preserveText && previous.name.trim())
      props.composer.setName(previous.name);
    if (preserveText && previous.description.trim())
      props.composer.setDescription(previous.description);
    props.onApplied();
  };
  const select = (template?: SavedProjectTemplate) => {
    const selectNow = () => {
      if (template) apply(template);
      else {
        props.composer.clear();
        props.onApplied();
      }
    };
    if (!props.composer.templateDirty()) return selectNow();
    const viewer = props.capabilities.userId();
    const team = props.capabilities.team()?.id;
    openDialog(
      (dialog) => (
        <ConfirmDialog
          {...dialog}
          title={t('create.projectTemplateSwitchTitle')}
          body={t('create.projectTemplateSwitchBody')}
          confirmLabel={t('create.projectTemplateSwitch')}
          onConfirm={() => {
            if (
              !active ||
              props.capabilities.userId() !== viewer ||
              props.capabilities.team()?.id !== team ||
              !props.capabilities.enabled()
            )
              return;
            dialog.onOpenChange(false);
            selectNow();
          }}
        />
      ),
      {},
      { owner }
    );
  };
  const edit = (original?: SavedProjectTemplate) => {
    if (
      !props.capabilities.enabled() ||
      props.definitions.loading() ||
      props.composer.pending() ||
      props.composer.recovering()
    )
      return;
    const contents = original?.contents ?? {
      ...projectTemplateContents(
        props.composer.snapshot(),
        props.definitions.properties()
      ),
      starterTasks: selected()?.contents.starterTasks ?? [],
    };
    openDialog(
      ProjectTemplateEditorDialog,
      {
        capabilities: props.capabilities,
        context,
        definitions: props.definitions.properties(),
        contents,
        original,
        onSaved: (saved) => apply(saved, true),
      },
      { owner }
    );
  };
  const updateFields = async () => {
    const template = selected();
    if (!template?.canManage || busy() || !props.capabilities.enabled()) return;
    const viewer = props.capabilities.userId();
    setUpdating(true);
    try {
      const current = projectTemplateContents(
        props.composer.snapshot(),
        props.definitions.properties()
      );
      const saved = await props.capabilities.save({
        id: template.id,
        revision: template.revision,
        creationId: crypto.randomUUID(),
        name: template.name,
        teamId: template.teamId,
        contents: {
          ...current,
          title: template.contents.title,
          descriptionMarkdown: template.contents.descriptionMarkdown,
          starterTasks: template.contents.starterTasks,
        },
      });
      if (active && props.capabilities.userId() === viewer) apply(saved, true);
    } catch {
      if (active) toast.failure(t('create.projectTemplateError'));
    } finally {
      if (active) setUpdating(false);
    }
  };
  const pickerProps = () => ({
    open: open(),
    onOpenChange: setOpen,
    selectedKey: selected()?.id ?? 'none',
    selectedLabel: selected()?.name ?? t('create.projectTemplateNone'),
    items: source.templates().map((template) => ({
      key: template.id,
      label: template.name,
      shared: Boolean(template.teamId),
      select: () => select(template),
      edit: template.canManage ? () => edit(template) : undefined,
    })),
    loading: source.loading() || props.definitions.loading(),
    error: source.error(),
    hasMore: source.hasMore(),
    loadingMore: source.loadingMore(),
    loadMore: () => fireAndForget(source.loadMore(), 'project-templates-page'),
    teamName: props.capabilities.team()?.name ?? '',
    dirty: Boolean(selected() && props.composer.templateDirty()),
    pending: busy(),
    onRetry: () => fireAndForget(source.refresh(), 'project-templates'),
    onNew: () => edit(),
    onSelectNone: () => select(),
    onReset: () => {
      const template = selected();
      if (template) apply(template, true);
    },
    onUpdate: selected()?.canManage
      ? () => fireAndForget(updateFields(), 'project-templates')
      : undefined,
    labels: {
      pickerTitle: t('create.projectTemplatePicker'),
      none: t('create.projectTemplateNone'),
      new: t('create.projectTemplateNew'),
    },
  });
  return (
    <TemplateSelector
      {...pickerProps()}
      disabled={
        props.composer.pending() ||
        props.composer.recovering() ||
        props.definitions.loading()
      }
    />
  );
}

export function ProjectTemplateEditorDialog(
  props: ManagedDialogProps & {
    capabilities: ProjectTemplates;
    context: ProjectsContext;
    definitions: readonly Property[];
    contents: ProjectTemplateContents;
    original?: SavedProjectTemplate;
    onSaved?(template: SavedProjectTemplate): void;
  }
) {
  const initial = structuredClone(unwrap(props.contents));
  const sources = props.capabilities.editorSources();
  const [state, setState] = createStore({
    name: props.original?.name ?? '',
    teamId: props.original?.teamId ?? null,
    tasks: initial.starterTasks,
    pending: false,
    error: '',
  });
  const creationId = crypto.randomUUID();
  const viewer = props.capabilities.userId();
  const team = props.capabilities.team()?.id;
  let alive = true;
  let request: Parameters<ProjectTemplates['save']>[0] | undefined;
  onCleanup(() => {
    alive = false;
  });
  const current = () =>
    alive &&
    props.capabilities.enabled() &&
    props.capabilities.userId() === viewer &&
    props.capabilities.team()?.id === team;
  const owner = getOwner();
  let readContents: () => TemplateContents = () => initial;
  const editorState = () => ({
    name: state.name,
    teamId: state.teamId,
    contents: readContents(),
    starterTasks: state.tasks,
  });
  let baseline: ReturnType<typeof editorState> | undefined;
  const close = createTemplateDiscardGuard({
    dirty: () => baseline !== undefined && !deepEqual(baseline, editorState()),
    pending: () => state.pending,
    discard: () => props.onOpenChange(false),
  });
  const save = async (contents: TemplateContents) => {
    if (!current() || state.pending || sources.loading() || !state.name.trim())
      return;
    if (!validStarterTasks(state.tasks)) {
      setState('error', t('create.projectTemplateTasksInvalid'));
      return;
    }
    const next = {
      id: props.original?.id,
      revision: props.original?.revision,
      creationId,
      name: state.name.trim(),
      teamId: state.teamId,
      contents: {
        ...contents,
        propertyIds: [
          ...new Set([
            ...contents.propertyIds,
            ...initial.propertyIds.filter(
              (id) =>
                !props.definitions.some(
                  (definition) => definition.propertyDefinitionId === id
                )
            ),
          ]),
        ],
        propertyDefaults: {
          ...Object.fromEntries(
            Object.entries(initial.propertyDefaults).filter(
              ([id]) =>
                !props.definitions.some(
                  (definition) => definition.propertyDefinitionId === id
                )
            )
          ),
          ...contents.propertyDefaults,
        },
        starterTasks: structuredClone(unwrap(state.tasks)),
      },
    };
    if (
      !props.original &&
      request &&
      JSON.stringify(request) !== JSON.stringify(next)
    ) {
      setState('error', t('create.projectTemplateConflict'));
      return;
    }
    request = next;
    setState({ pending: true, error: '' });
    try {
      const saved = await props.capabilities.save(next);
      if (!current()) return;
      props.onSaved?.(saved);
      props.onOpenChange(false);
    } catch {
      if (current()) setState('error', t('create.projectTemplateError'));
    } finally {
      if (alive) setState('pending', false);
    }
  };
  const remove = async () => {
    if (!props.original || !current() || state.pending) return;
    setState({ pending: true, error: '' });
    try {
      await props.capabilities.remove(props.original);
      if (current()) props.onOpenChange(false);
    } catch {
      if (current()) setState('error', t('create.projectTemplateError'));
    } finally {
      if (alive) setState('pending', false);
    }
  };
  const requestDelete = () =>
    openDialog(
      (dialog) => (
        <ConfirmDialog
          {...dialog}
          title={t('create.taskTemplateDeleteTitle', {
            name: props.original?.name ?? '',
          })}
          body={t('create.taskTemplateDeleteBody')}
          confirmLabel={t('create.taskTemplateDelete')}
          tone="danger"
          onConfirm={() => {
            dialog.onOpenChange(false);
            fireAndForget(remove(), 'project-templates');
          }}
        />
      ),
      {},
      { owner }
    );
  const session: ProjectTemplateEditorSession = {
    mode: props.original ? 'editing' : 'new',
    name: () => state.name,
    teamId: () => state.teamId,
    team: props.capabilities.team,
    saving: () => state.pending,
    definitions: props.definitions,
    tasks: () => state.tasks,
    taskTemplates: sources.templates,
    taskProperties: sources.properties,
    setName: (name) => setState('name', name),
    setTeamId: (teamId) => {
      if (!props.original && (!teamId || teamId === team))
        setState('teamId', teamId);
    },
    setTasks: (tasks) => setState({ tasks }),
    onReady: (read) => {
      readContents = read;
      baseline = structuredClone(unwrap(editorState()));
    },
    remove: props.original?.canManage ? requestDelete : undefined,
    save,
  };
  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open) close();
      }}
      aria-label={
        props.original
          ? t('create.projectTemplateEdit')
          : t('create.projectTemplateNew')
      }
      class="w-[min(48rem,calc(100vw-2rem))] max-h-[90dvh] p-0 overflow-auto"
    >
      <ProjectsProvider context={props.context}>
        <Show when={state.error}>
          <p role="alert" class="p-3 text-sm text-failure">
            {state.error}
          </p>
        </Show>
        <CreateProject
          initialDraft={projectTemplateDraft(initial, props.definitions)}
          templateEditor={session}
          onClose={close}
          onSubmit={() => {}}
        />
      </ProjectsProvider>
    </Dialog>
  );
}
