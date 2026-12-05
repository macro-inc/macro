import { t } from '@app/lib/i18n';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import { Button, ConfirmDialog, ToggleSwitch } from '@ui';
import type { ComponentProps } from 'solid-js';
import { type Component, createSignal, For, Show } from 'solid-js';
import { RoutineEditor } from '../components/routine-editor';
import { TemplateMissingValues } from '../components/template-missing';
import { TemplateReview } from '../components/template-review';
import type { RoutineEditorSlots } from '../context/routine-slots';
import type {
  RoutineCreatorSource,
  RoutineDraftStorage,
} from '../context/routine-sources';
import type { CreatedRoutineItem, ScheduleDraft } from '../core/draft';
import { withNewDraftSteps } from '../core/routine-draft';
import { routineTexts } from '../core/template';
import { templateReview, withPickedItemsShared } from '../core/template-draft';
import { createRoutineComposer } from '../primitives/routine-composer';
import { routineSections } from './routine-sections';

/** Items AI created while drafting, which stay whether or not it's created. */
function CreatedItems(props: {
  label: string;
  items: CreatedRoutineItem[];
  Item: Component<{ item: CreatedRoutineItem }>;
}) {
  return (
    <Show when={props.items.length}>
      <div class="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-ink-muted">
        <span>{props.label}</span>
        <For each={props.items}>{(item) => <props.Item item={item} />}</For>
        <span>They stay even if you don't create the routine.</span>
      </div>
    </Show>
  );
}

/**
 * A routine before it exists: its page, laid out like a saved routine's, that
 * is written only when Create routine succeeds. It starts from the draft New
 * routine left behind (a description, a template, or nothing). `updating`
 * makes it an existing routine brought up to a new version of its template,
 * which Update routine saves.
 */
export function RoutineNewView(props: {
  source: RoutineCreatorSource;
  mobileHeader?: ComponentProps<typeof RoutineEditor>['mobileHeader'];
  storage: RoutineDraftStorage;
  slots: RoutineEditorSlots;
  defaultModel: string;
  /** Decisions are answered by the classifier behind trigger conditions. */
  decisionsEnabled: boolean;
  /** One item AI created while drafting, by name. */
  CreatedItem: Component<{ item: CreatedRoutineItem }>;
  /** A person's name, for the author of a template the draft came from. */
  nameOf(userId: string): string;
  updating?: boolean;
  onCreated(id: string): void;
  onCancel(): void;
}) {
  const connected = props.slots.createConnectedApps();
  const {
    draft,
    change: changeDraft,
    attempted,
    formError,
    submitError,
    create,
    discard,
  } = createRoutineComposer(
    props.source,
    props.storage,
    props.defaultModel,
    props.onCreated,
    connected
  );
  const pending = () => props.source.pending();
  // In a draft from a template, an item picked in one place fills every other
  // place the author's same item was. Filling a placeholder in the
  // instructions remounts the step editors, which read their text only when
  // they mount. The remount waits until the draft holds the filled text:
  // bumped any earlier, the editors would mount again on the old one.
  const [version, setVersion] = createSignal(0);
  const change = (update: (current: ScheduleDraft) => ScheduleDraft) => {
    let filled = false;
    changeDraft((current) => {
      const edited = update(current);
      const shared = withPickedItemsShared(current, edited, new Date());
      filled = routineTexts(shared).join() !== routineTexts(edited).join();
      return shared;
    });
    if (filled) setVersion((value) => value + 1);
  };
  // A draft opened from a shared template: the values it still needs before
  // it can be created. Everything else it filled in is taken as it is.
  const review = () => templateReview(draft(), new Date());
  const missing = () => review()?.missing ?? [];
  let page: HTMLDivElement | undefined;
  /**
   * Creates the routine; a refusal shows under the page, so a Create pressed
   * from the card above brings it into view.
   */
  const createRoutine = () =>
    fireAndForget(
      (async () => {
        await create();
        const refusal = (attempted() && formError()) || submitError();
        if (!refusal) return;
        page
          ?.querySelector<HTMLElement>('[data-create-refusal]')
          ?.scrollIntoView({ block: 'center' });
      })(),
      'routines'
    );
  /** Scrolls to a missing value's first field and flashes each of them. */
  const showField = (fields: readonly string[]) => {
    const elements = fields.flatMap(
      (field) =>
        page?.querySelector<HTMLElement>(
          `[data-missing-field="${CSS.escape(field)}"]`
        ) ?? []
    );
    const [first] = elements;
    if (!first) return;
    const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
    first.scrollIntoView({
      behavior: reduced ? 'auto' : 'smooth',
      block: 'center',
    });
    for (const element of elements)
      element.animate(
        [
          {
            backgroundColor: 'var(--color-failure-bg)',
            boxShadow: '0 0 0 3px var(--color-failure)',
          },
          {
            backgroundColor: 'transparent',
            boxShadow: '0 0 0 3px transparent',
          },
        ],
        { duration: reduced ? 0 : 1800, easing: 'ease-out' }
      );
  };
  const leave = () => {
    discard();
    props.onCancel();
  };
  const [confirming, setConfirming] = createSignal(false);
  const opened = draft();
  /** Leaving drops an unsaved routine; one with anything in it asks first. */
  const cancel = () => {
    const current = draft();
    // An update leaves the routine as it was; only edits made here ask.
    if (props.updating) {
      if (current === opened) leave();
      else setConfirming(true);
      return;
    }
    const started =
      current.name.trim() ||
      current.description?.trim() ||
      // A lone Ask AI step is kept as instructions, not steps.
      current.prompt.trim() ||
      current.triggers?.length ||
      current.steps?.length;
    if (started) setConfirming(true);
    else leave();
  };
  return (
    <>
      {/* A box for the page alone, to find a missing value's field in. */}
      <div ref={page} class="contents">
        <RoutineEditor
          mobile={isTouchDevice()}
          mobileHeader={props.mobileHeader}
          {...routineSections({
            draft,
            onChange: change,
            withSteps: withNewDraftSteps,
            // A new start remounts the whole page (routine-new.tsx); within
            // a page only an item filled into the instructions does.
            version,
            slots: props.slots,
            defaultModel: props.defaultModel,
            decisionsEnabled: props.decisionsEnabled,
            connected,
            runsAs: () => 'You',
            runsAsDescription: 'Steps and AI act with your access.',
            missing: () => ({
              triggers: review()?.triggers ?? [],
              knobs: review()?.knobs ?? [],
              agents: review()?.agents ?? [],
            }),
          })}
          creating
          draft={draft()}
          appearance={draft().appearance}
          off={draft().enabled === false}
          onChange={change}
          disabled={pending()}
          tab="settings"
          onTab={() => {}}
          onBack={cancel}
          notice={
            <Show when={draft().template && review()}>
              {(state) => (
                <TemplateReview
                  updating={props.updating}
                  authorName={props.nameOf(draft().template?.author ?? '')}
                  total={state().total}
                  asked={state().asked}
                  missing={state().missing}
                  pending={pending()}
                  onCreate={createRoutine}
                  onShow={showField}
                />
              )}
            </Show>
          }
          meta={
            // An update leaves whether the routine is on as it is.
            !props.updating && (
              <ToggleSwitch
                class="flex-row-reverse"
                label="Enabled"
                labelClass="text-sm font-medium text-ink"
                checked={draft().enabled ?? true}
                disabled={pending()}
                onChange={(enabled) =>
                  change((current) => ({ ...current, enabled }))
                }
              />
            )
          }
          feedback={
            <>
              <CreatedItems
                label="Created for this routine:"
                items={(draft().created ?? []).filter((item) => item.used)}
                Item={props.CreatedItem}
              />
              <CreatedItems
                label="Created, not used by this routine:"
                items={(draft().created ?? []).filter((item) => !item.used)}
                Item={props.CreatedItem}
              />
              <Show when={attempted() && formError()}>
                {(message) => (
                  <p
                    role="alert"
                    class="text-sm text-failure"
                    data-create-refusal
                  >
                    {message()}
                  </p>
                )}
              </Show>
              <Show when={missing().length}>
                <TemplateMissingValues
                  missing={missing()}
                  updating={props.updating}
                  onShow={showField}
                />
              </Show>
              <Show when={submitError()}>
                {(message) => (
                  <p
                    role="alert"
                    class="text-sm text-failure"
                    data-create-refusal
                  >
                    {message()}
                  </p>
                )}
              </Show>
            </>
          }
          footer={
            <>
              <Button variant="ghost" disabled={pending()} onClick={cancel}>
                Cancel
              </Button>
              <Button
                variant="primary"
                disabled={pending() || missing().length > 0}
                onClick={createRoutine}
              >
                <Show
                  when={props.updating}
                  fallback={pending() ? 'Creating…' : 'Create routine'}
                >
                  {pending()
                    ? t('routineTemplates.updating')
                    : t('routineTemplates.updateRoutine')}
                </Show>
              </Button>
            </>
          }
        />
      </div>
      <ConfirmDialog
        open={confirming()}
        onOpenChange={setConfirming}
        title={
          props.updating
            ? t('routineTemplates.discardUpdateTitle')
            : 'Discard this routine?'
        }
        body={
          props.updating
            ? t('routineTemplates.discardUpdateBody')
            : "It hasn't been created, so its triggers and steps will be lost."
        }
        confirmLabel="Discard"
        cancelLabel="Keep editing"
        tone="danger"
        onConfirm={() => {
          setConfirming(false);
          leave();
        }}
      />
    </>
  );
}
