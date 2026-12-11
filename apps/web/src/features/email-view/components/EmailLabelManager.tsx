import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import { Button, Checkbox, Input, Skeleton, Spinner } from '@ui';
import { createSignal, For, onCleanup, onMount, Show } from 'solid-js';
import { labelNameTaken, type ManagedEmailLabel } from '../label-name';

type SaveResult = 'saved' | 'pending';
type CreatedLabel = { status: SaveResult; labelId?: string };

/** The key a new label saves under, beside the existing labels' ids. */
const NEW_LABEL = ':new';

/** Whether nothing holds focus, as after a focused control goes away. */
const focusLost = () =>
  !document.activeElement || document.activeElement === document.body;

/**
 * A control whose own write runs stays focusable and ignores presses: a
 * native `disabled` would drop keyboard focus to the page.
 */
const busyProps = (busy: boolean) => ({
  'aria-disabled': busy || undefined,
  'aria-busy': busy || undefined,
  'data-disabled': busy ? '' : undefined,
});

/** The same inbox-scoped controls work in the sidebar and an open email. */
export function EmailLabelManager(props: {
  labels: readonly ManagedEmailLabel[];
  selectedIds?: readonly string[];
  loading: boolean;
  failed: boolean;
  onRetry: () => void;
  onCreate: (name: string) => Promise<CreatedLabel>;
  onDelete: (id: string) => Promise<SaveResult>;
  onAssign?: (id: string, value: boolean) => Promise<SaveResult>;
  onRename?: (id: string, name: string) => Promise<SaveResult>;
}) {
  let root: HTMLDivElement | undefined;
  let searchField: HTMLInputElement | undefined;
  let nameField: HTMLInputElement | undefined;
  const [search, setSearch] = createSignal('');
  const [name, setName] = createSignal('');
  const [deleting, setDeleting] = createSignal<ManagedEmailLabel>();
  const [renaming, setRenaming] = createSignal<ManagedEmailLabel>();
  const [rename, setRename] = createSignal('');
  const [saving, setSaving] = createSignal<readonly string[]>([]);
  const [waiting, setWaiting] = createSignal(false);
  const [error, setError] = createSignal(false);
  const [limit, setLimit] = createSignal(100);
  let mounted = true;
  onCleanup(() => {
    mounted = false;
  });
  const isSaving = (key: string) => saving().includes(key);
  const nameTaken = () => labelNameTaken(props.labels, name());
  const renameTaken = () =>
    labelNameTaken(props.labels, rename(), renaming()?.id);
  const filtered = () =>
    props.labels.filter((label) =>
      label.name.toLocaleLowerCase().includes(search().toLocaleLowerCase())
    );

  /** Focus a row's control, or the search field when the row isn't shown. */
  const focusRow = (id: string, action: 'rename' | 'delete') =>
    (
      root?.querySelector<HTMLElement>(
        `li[data-label-id="${CSS.escape(id)}"] [data-label-action="${action}"]`
      ) ?? searchField
    )?.focus();
  /** After a row goes, focus the row now in its place, or the search field. */
  const focusRowAt = (index: number) => {
    const rows = root?.querySelectorAll<HTMLElement>('li[data-label-id]');
    const row = rows?.[Math.min(index, rows.length - 1)];
    (row?.querySelector<HTMLElement>('input, button') ?? searchField)?.focus();
  };

  /**
   * Writes to different labels run side by side; a label's own controls wait
   * for its write. `after` receives whether focus was in the manager when the
   * write started, so a control that goes away hands focus on only then.
   * Resolves whether the write was accepted, also after the manager closed.
   */
  const run = async (
    key: string,
    write: () => Promise<SaveResult>,
    after?: (hadFocus: boolean) => void
  ): Promise<boolean> => {
    if (isSaving(key)) return false;
    const hadFocus = !!root?.contains(document.activeElement);
    setSaving((keys) => [...keys, key]);
    setError(false);
    setWaiting(false);
    const result = await catchToResult(write);
    setSaving((keys) => keys.filter((other) => other !== key));
    if (!mounted) {
      // Closing the dialog doesn't stop a write, so its failure is still said.
      if (result.isErr()) toast.failure(t('emailViews.labelSaveFailed'));
      return result.isOk();
    }
    if (result.isErr()) {
      setError(true);
      return false;
    }
    if (result.value === 'pending') setWaiting(true);
    after?.(hadFocus);
    return true;
  };

  /** A form's own write, with its submit button busy until it settles. */
  const submit = async (
    setSubmitted: (value: boolean) => void,
    ...write: Parameters<typeof run>
  ) => {
    setSubmitted(true);
    await run(...write);
    setSubmitted(false);
  };

  const create = async (value: string) => {
    let createdId: string | undefined;
    const created = await run(
      NEW_LABEL,
      async () => {
        const label = await props.onCreate(value);
        createdId = label.labelId;
        return label.status;
      },
      (hadFocus) => {
        setName('');
        if (hadFocus && focusLost()) nameField?.focus();
      }
    );
    // Made from a conversation, the label goes on it, as in Gmail, also when
    // the dialog closed while it was being made.
    const assign = props.onAssign;
    if (!created || !assign) return;
    const key = value.toLocaleLowerCase();
    const id =
      createdId ??
      props.labels.find((label) => label.name.toLocaleLowerCase() === key)?.id;
    if (id) await run(id, () => assign(id, true));
  };

  return (
    <div ref={root} class="flex min-h-0 flex-col gap-3">
      <Input
        ref={searchField}
        aria-label={t('emailViews.findLabels')}
        placeholder={t('emailViews.findLabels')}
        value={search()}
        onInput={(event) => {
          setSearch(event.currentTarget.value);
          setLimit(100);
        }}
      />
      <Show when={props.failed}>
        <div
          role="alert"
          class="flex items-center justify-between gap-2 text-sm"
        >
          <span>{t('emailViews.labelsLoadFailed')}</span>
          <Button variant="ghost" onClick={props.onRetry}>
            {t('common.retry')}
          </Button>
        </div>
      </Show>
      <Show when={props.loading}>
        <Skeleton.Root label={t('emailViews.loadingLabels')}>
          <Skeleton.Box radius="full" class="h-8 w-full" />
        </Skeleton.Root>
      </Show>
      <div class="max-h-[40dvh] min-h-0 overflow-y-auto">
        <ul class="flex flex-col gap-1">
          <For each={filtered().slice(0, limit())}>
            {(label) => (
              <li
                data-label-id={label.id}
                aria-busy={isSaving(label.id) || undefined}
                class="flex min-h-9 items-center gap-2 touch:min-h-11"
              >
                <Show
                  when={props.onAssign}
                  fallback={
                    <span class="min-w-0 flex-1 break-words text-sm">
                      {label.name}
                    </span>
                  }
                >
                  {(assign) => (
                    <Checkbox
                      class="min-w-0 flex-1"
                      checked={props.selectedIds?.includes(label.id) ?? false}
                      disabled={props.selectedIds === undefined}
                      readOnly={isSaving(label.id)}
                      onChange={(value) =>
                        fireAndForget(
                          run(label.id, () => assign()(label.id, value)),
                          'email.labels.assign'
                        )
                      }
                    >
                      <Checkbox.Control />
                      <Checkbox.Label class="min-w-0 break-words text-sm">
                        {label.name}
                      </Checkbox.Label>
                    </Checkbox>
                  )}
                </Show>
                <Show when={isSaving(label.id)}>
                  <Spinner
                    size="sm"
                    class="text-ink-muted"
                    label={t('emailViews.savingLabel')}
                  />
                </Show>
                <Show when={props.onRename}>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    data-label-action="rename"
                    aria-label={t('emailViews.renameNamedLabel', {
                      name: label.name,
                    })}
                    tooltip={t('common.rename')}
                    {...busyProps(isSaving(label.id))}
                    onClick={() => {
                      if (isSaving(label.id)) return;
                      setError(false);
                      setDeleting(undefined);
                      setRename(label.name);
                      setRenaming(label);
                    }}
                  >
                    <PencilIcon class="size-4" />
                  </Button>
                </Show>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  data-label-action="delete"
                  aria-label={t('emailViews.deleteNamedLabel', {
                    name: label.name,
                  })}
                  tooltip={t('common.delete')}
                  {...busyProps(isSaving(label.id))}
                  onClick={() => {
                    if (isSaving(label.id)) return;
                    setError(false);
                    setRenaming(undefined);
                    setDeleting(label);
                  }}
                >
                  <TrashIcon class="size-4" />
                </Button>
              </li>
            )}
          </For>
        </ul>
        <Show when={filtered().length > limit()}>
          <Button
            variant="ghost"
            onClick={() => setLimit((value) => value + 100)}
          >
            {t('common.showMore')}
          </Button>
        </Show>
        <Show when={!props.loading && !props.failed && filtered().length === 0}>
          <p class="py-2 text-sm text-ink-muted">{t('emailViews.noLabels')}</p>
        </Show>
      </div>
      <Show when={renaming()} keyed>
        {(label) => {
          let field: HTMLInputElement | undefined;
          const busy = () => isSaving(label.id);
          const [submitted, setSubmitted] = createSignal(false);
          onMount(() => {
            field?.focus();
            field?.select();
          });
          return (
            <form
              class="flex flex-col gap-2 rounded-lg border border-edge-muted p-3"
              onSubmit={(event) => {
                event.preventDefault();
                const save = props.onRename;
                const value = rename().trim();
                if (busy() || !save || !value || renameTaken()) return;
                if (value === label.name) return;
                fireAndForget(
                  submit(
                    setSubmitted,
                    label.id,
                    () => save(label.id, value),
                    (hadFocus) => {
                      // Another label's form may have opened meanwhile.
                      if (renaming()?.id === label.id) setRenaming(undefined);
                      if (hadFocus && focusLost()) focusRow(label.id, 'rename');
                    }
                  ),
                  'email.labels.rename'
                );
              }}
            >
              <Input
                ref={field}
                aria-label={t('emailViews.labelName')}
                aria-invalid={renameTaken() || undefined}
                aria-describedby={
                  renameTaken() ? 'email-label-rename-taken' : undefined
                }
                value={rename()}
                maxLength={255}
                readOnly={busy()}
                onInput={(event) => setRename(event.currentTarget.value)}
              />
              <Show when={renameTaken()}>
                <p id="email-label-rename-taken" class="text-xs text-failure">
                  {t('emailViews.labelNameTaken')}
                </p>
              </Show>
              <div class="flex justify-end gap-2">
                <Button
                  variant="ghost"
                  {...busyProps(busy())}
                  onClick={() => {
                    if (busy()) return;
                    setRenaming(undefined);
                    focusRow(label.id, 'rename');
                  }}
                >
                  {t('common.cancel')}
                </Button>
                <Button
                  type="submit"
                  variant="primary"
                  {...busyProps(busy())}
                  disabled={
                    !busy() &&
                    (!rename().trim() ||
                      rename().trim() === label.name ||
                      renameTaken())
                  }
                >
                  <Show when={submitted()}>
                    <Spinner decorative class="size-4" />
                  </Show>
                  {t('common.rename')}
                </Button>
              </div>
            </form>
          );
        }}
      </Show>
      <Show when={deleting()} keyed>
        {(label) => {
          let box: HTMLDivElement | undefined;
          const busy = () => isSaving(label.id);
          const [submitted, setSubmitted] = createSignal(false);
          onMount(() =>
            box
              ?.querySelector<HTMLElement>('[data-label-confirm="cancel"]')
              ?.focus()
          );
          return (
            <div
              ref={box}
              class="flex flex-col gap-2 rounded-lg border border-edge-muted p-3"
            >
              <p class="text-sm">
                {t('emailViews.deleteLabelDescription', { name: label.name })}
              </p>
              <div class="flex justify-end gap-2">
                <Button
                  variant="ghost"
                  data-label-confirm="cancel"
                  {...busyProps(busy())}
                  onClick={() => {
                    if (busy()) return;
                    setDeleting(undefined);
                    focusRow(label.id, 'delete');
                  }}
                >
                  {t('common.cancel')}
                </Button>
                <Button
                  variant="danger"
                  {...busyProps(busy())}
                  onClick={() => {
                    if (busy()) return;
                    const index = filtered().findIndex(
                      (other) => other.id === label.id
                    );
                    fireAndForget(
                      submit(
                        setSubmitted,
                        label.id,
                        () => props.onDelete(label.id),
                        (hadFocus) => {
                          if (deleting()?.id === label.id)
                            setDeleting(undefined);
                          if (hadFocus && focusLost()) focusRowAt(index);
                        }
                      ),
                      'email.labels.delete'
                    );
                  }}
                >
                  <Show when={submitted()}>
                    <Spinner decorative class="size-4" />
                  </Show>
                  {t('common.delete')}
                </Button>
              </div>
            </div>
          );
        }}
      </Show>
      <form
        class="flex flex-col gap-1 border-t border-edge-muted pt-3"
        onSubmit={(event) => {
          event.preventDefault();
          const value = name().trim();
          if (isSaving(NEW_LABEL) || !value || nameTaken()) return;
          fireAndForget(create(value), 'email.labels.create');
        }}
      >
        <div class="flex items-center gap-2">
          <Input
            ref={nameField}
            class="min-w-0 flex-1"
            aria-label={t('emailViews.newLabelName')}
            aria-invalid={nameTaken() || undefined}
            aria-describedby={
              nameTaken() ? 'email-label-name-taken' : undefined
            }
            placeholder={t('emailViews.newLabelName')}
            maxLength={255}
            value={name()}
            readOnly={isSaving(NEW_LABEL)}
            onInput={(event) => setName(event.currentTarget.value)}
          />
          <Button
            type="submit"
            variant="secondary"
            {...busyProps(isSaving(NEW_LABEL))}
            disabled={!isSaving(NEW_LABEL) && (!name().trim() || nameTaken())}
          >
            <Show
              when={isSaving(NEW_LABEL)}
              fallback={<PlusIcon class="size-4" />}
            >
              <Spinner decorative class="size-4" />
            </Show>
            {t('emailViews.createLabel')}
          </Button>
        </div>
        <Show when={nameTaken()}>
          <p id="email-label-name-taken" class="text-xs text-failure">
            {t('emailViews.labelNameTaken')}
          </p>
        </Show>
      </form>
      <Show when={error()}>
        <p role="alert" class="text-sm text-failure">
          {t('emailViews.labelSaveFailed')}
        </p>
      </Show>
      <Show when={waiting()}>
        <div class="flex items-center justify-between gap-2 text-sm text-ink-muted">
          <p role="status">{t('emailViews.labelSyncPending')}</p>
          <Button variant="ghost" onClick={props.onRetry}>
            {t('emailViews.refreshLabels')}
          </Button>
        </div>
      </Show>
    </div>
  );
}
