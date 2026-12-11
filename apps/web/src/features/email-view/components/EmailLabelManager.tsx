import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { catchToResult } from '@core/util/result';
import PencilIcon from '@icon/system/regular/pencil-simple.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import TrashIcon from '@icon/system/regular/trash-simple.svg';
import { Button, Checkbox, Input, Skeleton } from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { labelNameTaken, type ManagedEmailLabel } from '../label-name';

type SaveResult = 'saved' | 'pending';

/** The same inbox-scoped controls work in the sidebar and an open email. */
export function EmailLabelManager(props: {
  labels: readonly ManagedEmailLabel[];
  selectedIds?: readonly string[];
  loading: boolean;
  failed: boolean;
  pending: boolean;
  onRetry: () => void;
  onCreate: (name: string) => Promise<SaveResult>;
  onDelete: (id: string) => Promise<SaveResult>;
  onAssign?: (id: string, value: boolean) => Promise<SaveResult>;
  onRename?: (id: string, name: string) => Promise<SaveResult>;
}) {
  const [search, setSearch] = createSignal('');
  const [name, setName] = createSignal('');
  const [deleting, setDeleting] = createSignal<ManagedEmailLabel>();
  const [renaming, setRenaming] = createSignal<ManagedEmailLabel>();
  const [rename, setRename] = createSignal('');
  const [waiting, setWaiting] = createSignal(false);
  const [error, setError] = createSignal(false);
  const [limit, setLimit] = createSignal(100);
  const nameTaken = () => labelNameTaken(props.labels, name());
  const renameTaken = () =>
    labelNameTaken(props.labels, rename(), renaming()?.id);
  const filtered = () =>
    props.labels.filter((label) =>
      label.name.toLocaleLowerCase().includes(search().toLocaleLowerCase())
    );

  const run = async (write: () => Promise<SaveResult>, after?: () => void) => {
    if (props.pending) return;
    setError(false);
    setWaiting(false);
    const result = await catchToResult(write);
    if (result.isErr()) {
      setError(true);
      return;
    }
    setWaiting(result.value === 'pending');
    after?.();
  };

  return (
    <div class="flex min-h-0 flex-col gap-3">
      <Input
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
              <li class="flex min-h-9 items-center gap-2 touch:min-h-11">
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
                      disabled={
                        props.pending || props.selectedIds === undefined
                      }
                      onChange={(value) =>
                        fireAndForget(
                          run(() => assign()(label.id, value)),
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
                <Show when={props.onRename}>
                  <Button
                    variant="ghost"
                    size="icon-sm"
                    aria-label={t('emailViews.renameNamedLabel', {
                      name: label.name,
                    })}
                    tooltip={t('common.rename')}
                    disabled={props.pending}
                    onClick={() => {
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
                  aria-label={t('emailViews.deleteNamedLabel', {
                    name: label.name,
                  })}
                  tooltip={t('common.delete')}
                  disabled={props.pending}
                  onClick={() => {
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
      <Show when={renaming()}>
        {(label) => (
          <form
            class="flex flex-col gap-2 rounded-lg border border-edge-muted p-3"
            onSubmit={(event) => {
              event.preventDefault();
              const save = props.onRename;
              const value = rename().trim();
              if (!save || !value || renameTaken()) return;
              fireAndForget(
                run(
                  () => save(label().id, value),
                  () => setRenaming(undefined)
                ),
                'email.labels.rename'
              );
            }}
          >
            <Input
              aria-label={t('emailViews.labelName')}
              aria-invalid={renameTaken() || undefined}
              aria-describedby={
                renameTaken() ? 'email-label-rename-taken' : undefined
              }
              value={rename()}
              maxLength={255}
              readOnly={props.pending}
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
                disabled={props.pending}
                onClick={() => setRenaming(undefined)}
              >
                {t('common.cancel')}
              </Button>
              <Button
                type="submit"
                variant="primary"
                disabled={
                  props.pending ||
                  !rename().trim() ||
                  rename().trim() === label().name ||
                  renameTaken()
                }
              >
                {t('common.rename')}
              </Button>
            </div>
          </form>
        )}
      </Show>
      <Show when={deleting()}>
        {(label) => (
          <div class="flex flex-col gap-2 rounded-lg border border-edge-muted p-3">
            <p class="text-sm">
              {t('emailViews.deleteLabelDescription', { name: label().name })}
            </p>
            <div class="flex justify-end gap-2">
              <Button
                variant="ghost"
                disabled={props.pending}
                onClick={() => setDeleting(undefined)}
              >
                {t('common.cancel')}
              </Button>
              <Button
                variant="danger"
                disabled={props.pending}
                onClick={() =>
                  fireAndForget(
                    run(
                      () => props.onDelete(label().id),
                      () => setDeleting(undefined)
                    ),
                    'email.labels.delete'
                  )
                }
              >
                {t('common.delete')}
              </Button>
            </div>
          </div>
        )}
      </Show>
      <form
        class="flex flex-col gap-1 border-t border-edge-muted pt-3"
        onSubmit={(event) => {
          event.preventDefault();
          const value = name().trim();
          if (!value || nameTaken()) return;
          fireAndForget(
            run(
              () => props.onCreate(value),
              () => setName('')
            ),
            'email.labels.create'
          );
        }}
      >
        <div class="flex items-center gap-2">
          <Input
            class="min-w-0 flex-1"
            aria-label={t('emailViews.newLabelName')}
            aria-invalid={nameTaken() || undefined}
            aria-describedby={
              nameTaken() ? 'email-label-name-taken' : undefined
            }
            placeholder={t('emailViews.newLabelName')}
            maxLength={255}
            value={name()}
            readOnly={props.pending}
            onInput={(event) => setName(event.currentTarget.value)}
          />
          <Button
            type="submit"
            variant="secondary"
            disabled={props.pending || !name().trim() || nameTaken()}
          >
            <PlusIcon class="size-4" />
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
