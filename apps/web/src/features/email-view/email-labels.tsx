import { t } from '@app/lib/i18n';
import { usePending } from '@app/observability/flow';
import { useEmailLinksContext } from '@core/context/emailLinks';
import { fireAndForget } from '@core/util/fireAndForget';
import { useEmailLabelMutation } from '@queries/email/label-mutations';
import { useEmailUserLabelsQuery } from '@queries/email/labels';
import { useEmailThreadLabelsQuery } from '@queries/email/thread-labels';
import { queryReadyGate } from '@queries/gate';
import {
  Button,
  Dialog,
  Dropdown,
  type ManagedDialogProps,
  useImperativeDialog,
} from '@ui';
import { createSignal, For, Show, Suspense } from 'solid-js';
import { EmailLabelManager } from './components/EmailLabelManager';

type EmailLabelsOptions = { linkId?: string; threadId?: string };

function EmailLabelsDialog(props: ManagedDialogProps & EmailLabelsOptions) {
  const { links } = useEmailLinksContext();
  const [picked, setPicked] = createSignal(props.linkId);
  const inbox = () =>
    picked() ? links().find((link) => link.id === picked()) : links()[0];
  const catalog = useEmailUserLabelsQuery(() => props.open);
  const threadLabels = useEmailThreadLabelsQuery(
    () => props.threadId ?? '',
    true
  );
  const mutation = useEmailLabelMutation();
  usePending('email.labels.catalog', () => catalog.isLoading);
  const labels = () =>
    queryReadyGate(catalog)
      ? catalog.data.labels.filter(
          (label) => label.linkId === inbox()?.id && label.type === 'User'
        )
      : [];

  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => !mutation.isPending && props.onOpenChange(open)}
      class="w-[90%] max-w-110"
      visibleScrim
    >
      <div class="flex max-h-[80dvh] min-h-0 flex-col gap-4 overflow-y-auto p-5">
        <div class="flex flex-col gap-1">
          <Dialog.Title class="text-base font-semibold">
            {props.threadId
              ? t('emailViews.labels')
              : t('emailViews.manageLabels')}
          </Dialog.Title>
          <Dialog.Description class="text-sm text-ink-muted">
            {props.threadId
              ? t('emailViews.threadLabelsDescription')
              : t('emailViews.manageLabelsDescription')}
          </Dialog.Description>
        </div>
        <Show when={!props.threadId && links().length > 1}>
          <Dropdown>
            <Dropdown.Trigger
              as={Button}
              variant="secondary"
              disabled={mutation.isPending}
            >
              {inbox()?.email_address}
            </Dropdown.Trigger>
            <Dropdown.Content>
              <For each={links()}>
                {(link) => (
                  <Dropdown.Item onSelect={() => setPicked(link.id)}>
                    {link.email_address}
                  </Dropdown.Item>
                )}
              </For>
            </Dropdown.Content>
          </Dropdown>
        </Show>
        <Show when={inbox()?.id} keyed>
          {(linkId) => (
            <EmailLabelManager
              labels={labels()}
              selectedIds={threadLabels.data?.map((label) => label.id)}
              loading={
                catalog.isLoading ||
                (!!props.threadId && threadLabels.isLoading)
              }
              failed={
                catalog.isError || (!!props.threadId && threadLabels.isError)
              }
              pending={mutation.isPending}
              onRetry={() =>
                fireAndForget(
                  Promise.all([
                    catalog.refetch(),
                    ...(props.threadId ? [threadLabels.refetch()] : []),
                  ]),
                  'email.labels.retry'
                )
              }
              onCreate={(name) =>
                mutation.mutateAsync({ kind: 'create', linkId, name })
              }
              onDelete={(labelId) =>
                mutation.mutateAsync({
                  kind: 'delete',
                  linkId,
                  labelId,
                })
              }
              onRename={
                inbox()?.provider === 'GMAIL'
                  ? (labelId, name) =>
                      mutation.mutateAsync({
                        kind: 'rename',
                        linkId,
                        labelId,
                        name,
                      })
                  : undefined
              }
              onAssign={(() => {
                const threadId = props.threadId;
                if (!threadId) return;
                return (labelId: string, value: boolean) =>
                  mutation.mutateAsync({
                    kind: 'assign',
                    linkId,
                    threadId,
                    labelId,
                    value,
                  });
              })()}
            />
          )}
        </Show>
        <div class="flex justify-end">
          <Button
            variant="primary"
            disabled={mutation.isPending}
            onClick={() => props.onOpenChange(false)}
          >
            {t('common.close')}
          </Button>
        </div>
      </div>
    </Dialog>
  );
}

export function useEmailLabelsDialog() {
  return useImperativeDialog<ManagedDialogProps & EmailLabelsOptions>(
    (props) => (
      <Suspense fallback={null}>
        <EmailLabelsDialog {...props} />
      </Suspense>
    )
  );
}
