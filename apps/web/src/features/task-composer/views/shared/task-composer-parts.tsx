import { TemplateDatePair } from '@app/features/templates/components/template-date-pair';
import { TemplateDatePill } from '@app/features/templates/components/template-date-pill';
import { t } from '@app/lib/i18n';
import { EditorSystemMessage } from '@block-md/component/EditorSystemMessage';
import { InlinePropertyValue } from '@block-md/component/InlinePropertyValue';
import { RecoverTaskDrafts } from '@block-md/component/RecoverTaskDrafts';
import { TaskComposerPropertyEditor } from '@block-md/component/TaskComposerPropertyEditor';
import { SimilarTasksSection } from '@block-md/component/TaskDuplicateList';
import { MarkdownShell } from '@core/component/LexicalMarkdown/builder/MarkdownShell';
import { ScrollArea } from '@core/component/ScrollArea';
import { fireAndForget } from '@core/util/fireAndForget';
import PaperclipIcon from '@icon/system/regular/paperclip.svg';
import { Property } from '@property';
import { Modals } from '@property/component/modal';
import { PropertiesProvider } from '@property/context/PropertiesContext';
import {
  StartDueEditor,
  type StartDueEditorProps,
} from '@property/editors/popover/StartDueEditor';
import { startDueEditorFor } from '@property/editors/popover/start-due-editor-for';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { InlineTagsPill } from '@property/tags';
import type { Property as PropertyType } from '@property/types';
import { isDateProperty } from '@property/utils';
import {
  type DateField,
  dateFieldOf,
  withStartDateBeforeDue,
} from '@property/utils/start-due';
import { propertyDisplayName } from '@property/utils/system-labels';
import { Key } from '@solid-primitives/keyed';
import { Button, EntityComposer, ToggleSwitch, Tooltip } from '@ui';
import {
  type Component,
  createContext,
  type JSX,
  Show,
  Suspense,
  useContext,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { tabbable } from 'tabbable';
import { CustomerContactPill } from '../../components/customer-contact-pill';
import {
  ComposeTaskTitleEditor,
  TaskTitleAccessory,
} from '../../components/title-editor';
import { TASK_COMPOSER_TITLE_ATTRIBUTE } from '../../new-task-title-focus';
import type { TaskComposerController } from '../../primitives/task-composer';

const TaskComposerPartsContext = createContext<TaskComposerController>();

function useTaskComposer() {
  const composer = useContext(TaskComposerPartsContext);
  if (!composer) {
    throw new Error('TaskComposerParts must be rendered inside Root');
  }
  return composer;
}

/** The pickers the parts open; a touch sheet's view picks in stacked sheets. */
type TaskComposerPickers = {
  tagsPill: typeof InlineTagsPill;
  propertyEditor: typeof Property.PopoverEditor;
  datesEditor: Component<StartDueEditorProps>;
};

const TaskComposerPickersContext = createContext<TaskComposerPickers>({
  tagsPill: InlineTagsPill,
  propertyEditor: Property.PopoverEditor,
  datesEditor: StartDueEditor,
});

function Root(props: {
  composer: TaskComposerController;
  /** The tags pill; `InlineTagsSheetPill` inside a touch sheet. */
  tagsPill?: typeof InlineTagsPill;
  /** The editor property pills open; `Property.SheetEditor` inside a touch sheet. */
  propertyEditor?: typeof Property.PopoverEditor;
  /** The Start Date and Due Date picker; `StartDueSheetEditor` inside a touch sheet. */
  datesEditor?: Component<StartDueEditorProps>;
  children: JSX.Element;
}) {
  const pickers: TaskComposerPickers = {
    get tagsPill() {
      return props.tagsPill ?? InlineTagsPill;
    },
    get propertyEditor() {
      return props.propertyEditor ?? Property.PopoverEditor;
    },
    get datesEditor() {
      return props.datesEditor ?? StartDueEditor;
    },
  };
  return (
    <TaskComposerPartsContext.Provider value={props.composer}>
      <TaskComposerPickersContext.Provider value={pickers}>
        {/* Hosted in a split, the popover split's depth-0 Panel, or the
            template editor dialog: nested layers measure from a split's depth. */}
        <EntityComposer.Root
          depth={1}
          tabIndex={-1}
          ref={props.composer.setContainerRef}
        >
          {props.children}
        </EntityComposer.Root>
      </TaskComposerPickersContext.Provider>
    </TaskComposerPartsContext.Provider>
  );
}

function ContinueInSplit() {
  const composer = useTaskComposer();
  return (
    <Show when={composer.isPopover() && !composer.isTemplateMode()}>
      <EntityComposer.Expand
        onMouseDown={composer.continueInSplit}
        disabled={composer.isCreating()}
      />
    </Show>
  );
}

function ClearDraft() {
  const composer = useTaskComposer();
  return (
    <Show when={!composer.isTemplateMode() && composer.hasDraftChanges()}>
      <Button
        onMouseDown={composer.clearDraft}
        disabled={composer.isCreating()}
        tabIndex={-1}
        size="xs"
        variant="secondary"
      >
        {t('tasksView.clearDraft')}
      </Button>
    </Show>
  );
}

/** `ClearDraft` as a text-only action, for the touch sheet's header. */
function Clear() {
  const composer = useTaskComposer();
  return (
    <Show when={!composer.isTemplateMode() && composer.hasDraftChanges()}>
      <Button
        variant="ghost"
        size="sm"
        disabled={composer.isCreating()}
        onClick={composer.clearDraft}
      >
        {t('common.clear')}
      </Button>
    </Show>
  );
}

function Close() {
  const composer = useTaskComposer();
  return (
    <Show when={composer.isPopover()}>
      <EntityComposer.Close
        onMouseDown={composer.close}
        disabled={composer.isSavingTemplate()}
      />
    </Show>
  );
}

/** Other unconfirmed submissions, and a notice when this draft is one. */
function Recovery() {
  const composer = useTaskComposer();
  return (
    <>
      <RecoverTaskDrafts
        userId={composer.draftOwner}
        drafts={composer
          .submissions()
          .filter((draft) => draft.id !== composer.recovered?.id)}
        onOpen={composer.recoverDraft}
      />
      <Show when={composer.recovered}>
        <div class="border-b border-edge-muted p-3 text-sm">
          {t('tasksView.recoveredDraftNotice')}
        </div>
      </Show>
    </>
  );
}

function Title() {
  const composer = useTaskComposer();
  const pickers = useContext(TaskComposerPickersContext);
  return (
    <EntityComposer.Title {...{ [TASK_COMPOSER_TITLE_ATTRIBUTE]: '' }}>
      <Show
        when={
          !composer.isTemplateMode() && composer.tagLayoutMode() === 'title'
        }
      >
        <TaskTitleAccessory>
          <Dynamic
            component={pickers.tagsPill}
            docTags={composer.composerTags}
            variant="secondary"
            size="xs"
            showPlaceholder
            class="shrink-0"
            onActiveChange={composer.handleTitleTagPickerActive}
          />
        </TaskTitleAccessory>
      </Show>
      <Show when={composer.isTemplateMode() ? 'template' : 'task'} keyed>
        {(mode) => (
          <ComposeTaskTitleEditor
            value={composer.title}
            onChange={composer.setTitle}
            disabled={composer.isCreating}
            onSubmit={() => {
              const submit =
                mode === 'template'
                  ? composer.saveTemplate
                  : composer.createTask;
              fireAndForget(submit(), 'compose-task');
            }}
            bodyEditor={composer.bodyEditor}
            containerRef={composer.containerRef}
            onUserInput={() => {
              if (composer.errorMessage()) composer.setErrorMessage('');
            }}
            onTagSelected={mode === 'task' ? composer.applyTitleTag : undefined}
            onDeleteTagsAtStart={
              mode === 'task' ? composer.deleteTitleTagsAtStart : undefined
            }
            portalScope={composer.portalScope()}
            ref={composer.setTitleEditorRoot}
            autofocus={mode === 'task' && composer.autofocusTitle}
            releaseEscape={composer.isPopover() || mode === 'template'}
          />
        )}
      </Show>
    </EntityComposer.Title>
  );
}

function Body() {
  const composer = useTaskComposer();
  const initialState =
    composer.bodyEditor()?.getEditorState().toJSON() ??
    composer.initialState.editorState;
  const initialValue = composer.content();
  const editorConfig = composer.createEditorConfig();
  return (
    <EntityComposer.Body class="mb-0">
      <ScrollArea.Root class="h-full w-full">
        <ScrollArea.Viewport class="h-full flex-auto">
          <div>
            <MarkdownShell
              config={editorConfig}
              onConnect={composer.onBodyReady}
              initialState={initialState}
              initialValue={
                initialState ? undefined : initialValue || undefined
              }
              placeholder={
                composer.props.placeholder ?? t('tasksView.addDescription')
              }
              portalScope={composer.portalScope()}
            />
          </div>
        </ScrollArea.Viewport>
        <ScrollArea.Scrollbar />
      </ScrollArea.Root>
    </EntityComposer.Body>
  );
}

function Attach() {
  const composer = useTaskComposer();
  let input: HTMLInputElement | undefined;
  const attachSelectedFiles = async (event: Event) => {
    const target = event.currentTarget as HTMLInputElement;
    const files = Array.from(target.files ?? []);
    target.value = '';
    await composer.attachFiles(files);
  };
  return (
    <>
      <input
        ref={(el) => {
          input = el;
        }}
        type="file"
        class="hidden"
        multiple
        accept="image/*,video/*"
        onChange={attachSelectedFiles}
      />
      <Button
        onMouseDown={() => input?.click()}
        tabIndex={-1}
        tooltip={t('tasksView.attachMedia')}
        variant="ghost"
        size="icon-md"
      >
        <PaperclipIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
      </Button>
    </>
  );
}

/** The property pills, tags, and Add property; `class` places the row. */
function Properties(props: { class?: string }) {
  const composer = useTaskComposer();
  const pickers = useContext(TaskComposerPickersContext);
  // With start dates, a Start Date pill sits right before the Due Date pill,
  // as in the task's header, and each opens its own date's picker.
  const startDateEnabled = () =>
    composer.startDatesEnabled() ||
    composer.isTemplateMode() ||
    Boolean(composer.dateDefaults.dates());
  const draftDate = (definitionId: string) => {
    const property = composer.draftProperty(definitionId);
    return property && isDateProperty(property) ? property : undefined;
  };
  const pills = () => {
    const shown = composer.properties();
    const start = draftDate(SYSTEM_PROPERTY_IDS.START_DATE);
    if (!startDateEnabled() || !start) return shown;
    return withStartDateBeforeDue(shown, start);
  };
  const shownPills = () => {
    const values = pills();
    if (
      !composer.isTemplateMode() ||
      !draftDate(SYSTEM_PROPERTY_IDS.START_DATE)
    )
      return values;
    return values.filter(
      (property) =>
        property.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.DUE_DATE
    );
  };
  const datesEditor = (field: DateField) =>
    startDueEditorFor({
      field,
      enabled: startDateEnabled,
      other: () =>
        draftDate(
          field === 'start'
            ? SYSTEM_PROPERTY_IDS.DUE_DATE
            : SYSTEM_PROPERTY_IDS.START_DATE
        ),
      saveOther: (property, value) =>
        composer.saveHandler.saveProperty(property, value),
      get editor() {
        return pickers.datesEditor;
      },
      get fallback() {
        return pickers.propertyEditor;
      },
    });
  const editors = { start: datesEditor('start'), due: datesEditor('due') };
  const editorFor = (property: PropertyType) => {
    const field = dateFieldOf(property.propertyDefinitionId);
    // Relative due rules own cross-field updates; the picker edits only the chosen date.
    if (field && composer.dateDefaults.dates()) return pickers.propertyEditor;
    return field ? editors[field] : pickers.propertyEditor;
  };
  const datePrefix = (property: PropertyType) => {
    if (!startDateEnabled()) return undefined;
    const field = dateFieldOf(property.propertyDefinitionId);
    if (!field) return undefined;
    return field === 'start' ? t('taskDates.start') : t('taskDates.due');
  };
  return (
    <Suspense fallback={<div class="h-7" />}>
      <PropertiesProvider
        entityType="TASK"
        canEdit={true}
        properties={composer.properties}
        onRefresh={() => {}}
        onPropertyAdded={() => {}}
        onPropertyDeleted={() => {}}
        saveHandler={composer.saveHandler}
      >
        <EntityComposer.Properties
          class={props.class}
          on:keydown={(e) => {
            // Shift+Tab or ArrowUp on the first property returns to the description.
            if (!(e.key === 'ArrowUp' || (e.key === 'Tab' && e.shiftKey))) {
              return;
            }
            const target = e.target as HTMLElement;
            if (tabbable(e.currentTarget).indexOf(target) !== 0) return;
            const editor = composer.bodyEditor();
            if (!editor) return;
            e.preventDefault();
            e.stopPropagation();
            editor.focus(undefined, { defaultSelection: 'rootEnd' });
          }}
        >
          {/* Keyed by definition: a pill whose value changes keeps its open editor. */}
          <Key each={shownPills()} by="propertyDefinitionId">
            {(property) => {
              const templateDate = () => {
                const value = property();
                const field = dateFieldOf(value.propertyDefinitionId);
                return composer.isTemplateMode() &&
                  isDateProperty(value) &&
                  field
                  ? { property: value, field }
                  : undefined;
              };
              return (
                <Show
                  when={templateDate()}
                  fallback={
                    <InlinePropertyValue
                      property={property()}
                      emptyLabel={propertyDisplayName(property())}
                      showLabel={datePrefix(property()) ? false : undefined}
                      editor={editorFor(property())}
                      prefix={datePrefix(property())}
                    />
                  }
                >
                  {(date) => (
                    <Show
                      when={date().field === 'start'}
                      fallback={
                        <TemplateDatePill
                          property={date().property}
                          field={date().field}
                          defaults={composer.dateDefaults}
                          disabled={composer.isSavingTemplate()}
                        />
                      }
                    >
                      <TemplateDatePair
                        start={date().property}
                        due={draftDate(SYSTEM_PROPERTY_IDS.DUE_DATE)}
                        defaults={composer.dateDefaults}
                        disabled={composer.isSavingTemplate()}
                      />
                    </Show>
                  )}
                </Show>
              );
            }}
          </Key>
          <CustomerContactPill
            values={composer.propertyValues}
            onChange={composer.setPropertyValues}
            editor={pickers.propertyEditor}
          />
          <Show when={composer.tagLayoutMode() === 'bottom'}>
            <Dynamic
              component={pickers.tagsPill}
              docTags={composer.composerTags}
              variant="secondary"
              size="xs"
              showPlaceholder
            />
          </Show>
          <TaskComposerPropertyEditor
            definitions={composer.availableProperties()}
            properties={composer.draftProperties()}
            onAdd={composer.addProperty}
            onSave={composer.setPropertyValue}
          />
        </EntityComposer.Properties>
        <Modals />
      </PropertiesProvider>
    </Suspense>
  );
}

function ErrorMessage() {
  const composer = useTaskComposer();
  return (
    <Show when={composer.errorMessage()}>
      <div class="w-full border-b border-edge-muted" />
      <div class="p-2">
        <EditorSystemMessage variant="error">
          {composer.errorMessage()}
        </EditorSystemMessage>
      </div>
    </Show>
  );
}

function ShareToggle() {
  const composer = useTaskComposer();
  return (
    <Show when={composer.team()}>
      {(team) => (
        <Tooltip class="min-w-0 max-w-full" label={composer.sharingHint()}>
          <ToggleSwitch
            class="min-w-0 max-w-full"
            checked={composer.shareWithTeam()}
            onChange={composer.setShareWithTeam}
            disabled={composer.isCreating()}
            label={t('create.taskTemplateShareWithTeam', {
              name: team().name,
            })}
            labelClass="min-w-0 truncate text-xs text-ink-muted font-normal"
          />
        </Tooltip>
      )}
    </Show>
  );
}

function LinkInSourceToggle() {
  const composer = useTaskComposer();
  return (
    <Show when={!composer.isTemplateMode() && composer.props.linkInSource}>
      {(linkInSource) => (
        <ToggleSwitch
          labelClass="text-xs text-ink-muted font-normal whitespace-nowrap"
          onChange={composer.setLinkInSourceEnabled}
          checked={composer.linkInSourceEnabled()}
          label={linkInSource().label}
        />
      )}
    </Show>
  );
}

function CreateMoreToggle() {
  const composer = useTaskComposer();
  return (
    <Show when={!composer.isTemplateMode()}>
      <ToggleSwitch
        labelClass="text-xs text-ink-muted font-normal whitespace-nowrap"
        onChange={composer.setCreateMore}
        disabled={!!composer.recovered || composer.isCreating()}
        checked={composer.createMore()}
        label={t('tasksView.createMoreToggle')}
      />
    </Show>
  );
}

function Submit() {
  const composer = useTaskComposer();
  const label = () => {
    if (composer.isTemplateMode()) return t('create.taskTemplateSave');
    return composer.createMore()
      ? t('create.taskCreateMore')
      : t('create.taskCreate');
  };
  const submit = () => {
    const action = composer.isTemplateMode()
      ? composer.saveTemplate
      : composer.createTask;
    fireAndForget(action(), 'compose-task');
  };
  return (
    <EntityComposer.Submit
      variant="primary"
      size="sm"
      onClick={submit}
      disabled={!composer.canSubmit() || composer.isCreating()}
      hasContent={composer.canSubmit()}
    >
      {label()}
    </EntityComposer.Submit>
  );
}

function CancelTemplate() {
  const composer = useTaskComposer();
  return (
    <Show when={composer.isTemplateMode()}>
      <Button
        variant="ghost"
        size="sm"
        disabled={composer.isSavingTemplate()}
        onClick={composer.cancelTemplateEdit}
      >
        {t('create.taskTemplateCancel')}
      </Button>
    </Show>
  );
}
function SimilarTasks() {
  const composer = useTaskComposer();
  return (
    <SimilarTasksSection
      title={composer.title}
      content={composer.content}
      onOpenTask={composer.openSimilarTask}
    />
  );
}

/**
 * Parts of the task composer. A view creates the controller with
 * `createTaskComposer`, hands it to `Root`, and lays out the parts it shows.
 */
export const TaskComposerParts = {
  Root,
  ContinueInSplit,
  ClearDraft,
  Clear,
  Close,
  Recovery,
  Title,
  Body,
  Attach,
  Properties,
  ErrorMessage,
  ShareToggle,
  LinkInSourceToggle,
  CreateMoreToggle,
  Submit,
  CancelTemplate,
  SimilarTasks,
};
