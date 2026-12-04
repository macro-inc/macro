import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import { queryClient } from '@queries/client';
import { sharePermissionsQueryOptions } from '@queries/share/share-permissions';
import { useQuery } from '@tanstack/solid-query';
import {
  Button,
  cn,
  Dialog,
  type ManagedDialogProps,
  openDialog,
  Surface,
} from '@ui';
import { createSignal, For, Match, Show, Switch } from 'solid-js';
import {
  isSharedReadTooLarge,
  useSharedReadActions,
  useSharedReadPreview,
} from '../queries/shared-reads';

/** How many preview rows the dialog shows. */
const PREVIEW_ROWS = 8;

type ApproveSharedReadProps = { documentId: string; name: string };

/** A cell of the query's answer, as words. */
function cellText(cell: unknown): string {
  if (cell == null) return '';
  if (typeof cell === 'object' && 'value' in cell) {
    const value = (cell as { value: unknown }).value;
    if (Array.isArray(value)) return value.map(String).join(', ');
    return value == null ? '' : String(value);
  }
  return String(cell);
}

type Answer = {
  columns?: { name: string }[];
  rows?: unknown[][];
};

/**
 * Before the owner shares a read: what is shared (a preview, today's count,
 * kept up to date or frozen) and who gains it, counted now.
 */
function ApproveSharedReadDialog(
  props: ApproveSharedReadProps & ManagedDialogProps
) {
  const preview = useSharedReadPreview(
    () => props.documentId,
    () => props.name
  );
  const actions = useSharedReadActions(() => props.documentId);
  // A public link holds shared rows unless the owner chooses otherwise, so
  // the choice starts on Freeze while the artifact's link is public, and
  // choosing to keep it up to date then keeps it current there too.
  const sharing = useQuery(
    () => sharePermissionsQueryOptions(props.documentId, 'document'),
    () => queryClient
  );
  const [choice, setFrozen] = createSignal<boolean>();
  const linkIsPublic = () => sharing.data?.linkShare === 'PUBLIC';
  const frozen = () => choice() ?? linkIsPublic();
  /** Why approving failed: the answer is too large, or anything else. */
  const [failed, setFailed] = createSignal<false | 'tooLarge' | 'other'>(false);
  const [rowsOpen, setRowsOpen] = createSignal(false);

  const answer = (): Answer =>
    preview.isSuccess ? (preview.data.result as Answer) : {};
  const shownRows = () => (answer().rows ?? []).slice(0, PREVIEW_ROWS);

  const approve = async () => {
    if (!preview.isSuccess) return;
    setFailed(false);
    try {
      await actions.approve.mutateAsync({
        name: props.name,
        savedQueryId: preview.data.savedQueryId,
        frozen: frozen(),
        currentOnPublicLink: !frozen() && linkIsPublic(),
      });
      props.onOpenChange(false);
    } catch (error) {
      setFailed(isSharedReadTooLarge(error) ? 'tooLarge' : 'other');
    }
  };

  return (
    <Dialog open={props.open} onOpenChange={props.onOpenChange}>
      <Surface
        depth={2}
        class="flex max-h-[75dvh] w-[560px] max-w-full flex-col gap-4 overflow-y-auto rounded-xl bg-dialog p-4 text-sm text-ink"
      >
        <Dialog.Title class="text-base font-medium">
          {t('artifactAccess.approveTitle', { name: props.name })}
        </Dialog.Title>
        <Switch>
          <Match when={preview.isError}>
            <p role="alert" class="text-failure-ink">
              {isSharedReadTooLarge(preview.error)
                ? t('artifactAccess.answerTooLarge')
                : t('artifactAccess.previewFailed')}
            </p>
          </Match>
          <Match when={preview.isSuccess && preview.data}>
            {(data) => (
              <>
                <section class="flex flex-col gap-2">
                  <h3 class="text-xs text-ink-muted">
                    {t('artifactAccess.whatIsShared')}
                  </h3>
                  <p>
                    {t('artifactAccess.whatIsSharedBody', {
                      database: data().databaseName,
                      count: data().rowCount,
                    })}
                  </p>
                  <Button
                    variant="ghost"
                    size="sm"
                    class="self-start"
                    aria-expanded={rowsOpen()}
                    aria-controls="shared-read-preview-rows"
                    onClick={() => setRowsOpen((open) => !open)}
                  >
                    {t('artifactAccess.previewToggle')}
                    <CaretDownIcon
                      class={cn(
                        'size-4 transition-transform',
                        rowsOpen() && 'rotate-180'
                      )}
                    />
                  </Button>
                  <Show when={rowsOpen()}>
                    <div
                      id="shared-read-preview-rows"
                      class="flex flex-col gap-2"
                    >
                      <div class="max-h-64 overflow-auto rounded-md border border-edge-muted">
                        <table class="text-xs">
                          <thead class="sticky top-0 bg-dialog">
                            <tr>
                              <For each={answer().columns ?? []}>
                                {(column) => (
                                  <th class="px-2 py-1 text-left font-medium text-ink-muted">
                                    <div class="max-w-48 truncate">
                                      {column.name}
                                    </div>
                                  </th>
                                )}
                              </For>
                            </tr>
                          </thead>
                          <tbody>
                            <For each={shownRows()}>
                              {(row) => (
                                <tr class="border-t border-edge-muted">
                                  <For each={row}>
                                    {(cell) => (
                                      <td class="px-2 py-1">
                                        <div class="max-w-48 truncate">
                                          {cellText(cell)}
                                        </div>
                                      </td>
                                    )}
                                  </For>
                                </tr>
                              )}
                            </For>
                          </tbody>
                        </table>
                      </div>
                      <Show when={data().rowCount > PREVIEW_ROWS}>
                        <p class="text-xs text-ink-muted">
                          {t('artifactAccess.previewTruncated', {
                            shown: PREVIEW_ROWS,
                            count: data().rowCount,
                          })}
                        </p>
                      </Show>
                    </div>
                  </Show>
                  <div
                    role="radiogroup"
                    aria-label={t('artifactAccess.whatIsShared')}
                    class="flex flex-col gap-2"
                  >
                    <label class="flex items-start gap-2">
                      <input
                        type="radio"
                        name="shared-read-freshness"
                        checked={!frozen()}
                        onChange={() => setFrozen(false)}
                      />
                      <span>
                        <span class="font-medium">
                          {t('artifactAccess.keepUpToDate')}
                        </span>
                        <span class="block text-ink-muted">
                          {t('artifactAccess.keepUpToDateBody')}
                        </span>
                      </span>
                    </label>
                    <label class="flex items-start gap-2">
                      <input
                        type="radio"
                        name="shared-read-freshness"
                        checked={frozen()}
                        onChange={() => setFrozen(true)}
                      />
                      <span>
                        <span class="font-medium">
                          {t('artifactAccess.freeze')}
                        </span>
                        <span class="block text-ink-muted">
                          {t('artifactAccess.freezeBody')}
                        </span>
                      </span>
                    </label>
                  </div>
                </section>
                <section class="flex flex-col gap-1">
                  <h3 class="text-xs text-ink-muted">
                    {t('artifactAccess.whoGainsAccess')}
                  </h3>
                  <p>
                    {t('artifactAccess.whoGains', {
                      cannot: data().exposure.cannotOpen,
                      total: data().exposure.audience,
                      database: data().databaseName,
                    })}
                  </p>
                  <p class="text-ink-muted">
                    {t('artifactAccess.whoGainsLater')}
                  </p>
                </section>
              </>
            )}
          </Match>
        </Switch>
        <Show when={failed()}>
          <p role="alert" class="text-failure-ink">
            {failed() === 'tooLarge'
              ? t('artifactAccess.answerTooLarge')
              : t('artifactAccess.actionFailed')}
          </p>
        </Show>
        <div class="flex justify-end gap-2">
          <Button variant="ghost" onClick={() => props.onOpenChange(false)}>
            {t('artifactAccess.cancel')}
          </Button>
          <Button
            disabled={!preview.isSuccess || actions.approve.isPending}
            onClick={() => fireAndForget(approve(), 'artifact-shared-read')}
          >
            {t('artifactAccess.approveAction')}
          </Button>
        </div>
      </Surface>
    </Dialog>
  );
}

/** Open the approval dialog for one of the artifact's reads. */
export function openApproveSharedRead(props: ApproveSharedReadProps) {
  return openDialog(ApproveSharedReadDialog, props, {
    key: `artifact-shared-read:${props.documentId}:${props.name}`,
  });
}
