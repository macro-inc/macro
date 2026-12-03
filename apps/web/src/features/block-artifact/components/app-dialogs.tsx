/**
 * Macro's dialogs for a page's use of the viewer's own connected apps:
 * connecting an app the page uses, and confirming a write the page asks
 * for. The page only proposes; the person decides here, in Macro.
 */

import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { appConnectorKey, connectConnector } from '@queries/connectors';
import {
  ConfirmDialog,
  confirmDialog,
  type ManagedDialogProps,
  openDialog,
} from '@ui';
import { createSignal, For, Show } from 'solid-js';
import type { AppWrite } from '../bridge/bridge';
import { appName } from '../bridge/dialogs';

type ConnectAppProps = {
  app: string;
  /** Called once, with whether the app is now connected. */
  onSettled: (connected: boolean) => void;
};

/**
 * Asks the person to connect `app`. Connect starts the connection inside
 * the click, so a sign-in page that needs a popup is allowed to open one.
 */
function ConnectAppDialog(props: ConnectAppProps & ManagedDialogProps) {
  const [pending, setPending] = createSignal(false);
  let settled = false;
  const settle = (connected: boolean) => {
    if (settled) return;
    settled = true;
    props.onSettled(connected);
    props.onOpenChange(false);
  };
  const name = () => appName(props.app);

  // `connectConnector` reserves its popup before its first await, so calling
  // it straight from the click keeps the popup allowed.
  const connect = async () => {
    setPending(true);
    try {
      const outcome = await connectConnector({
        key: appConnectorKey(props.app),
      });
      settle(outcome === 'connected');
    } catch {
      toast.failure(t('artifacts.connectAppFailed', { app: name() }));
      settle(false);
    }
  };

  return (
    <ConfirmDialog
      open={props.open}
      onOpenChange={(open) => {
        if (!open) settle(false);
      }}
      onConfirm={() => fireAndForget(connect(), 'artifact-connect-app')}
      pending={pending()}
      title={t('artifacts.connectAppTitle', { app: name() })}
      body={t('artifacts.connectAppBody', { app: name() })}
      confirmLabel={t('artifacts.connectAppConfirm')}
      cancelLabel={t('artifacts.connectAppCancel')}
    />
  );
}

/** Ask the person to connect `app`; `true` once it is connected. */
export async function connectAppForPage(app: string): Promise<boolean> {
  return await new Promise<boolean>((resolve) => {
    openDialog(
      ConnectAppDialog,
      { app, onSettled: resolve },
      { key: `artifact-connect-app-${app}` }
    );
  });
}

/** An argument's value as the confirmation shows it. */
function shownValue(value: unknown): string {
  return typeof value === 'string' ? value : JSON.stringify(value);
}

/**
 * Show a page's write to a connected app: the app, the tool in the app's
 * own words, and every argument the page chose. `true` to make it.
 */
export async function confirmAppWrite(write: AppWrite): Promise<boolean> {
  const name = appName(write.app);
  const entries = Object.entries(write.arguments);
  return await confirmDialog({
    title: t('artifacts.appWriteTitle', { app: name }),
    body: (
      <div class="flex flex-col gap-2">
        <p>{t('artifacts.appWriteBody', { app: name, tool: write.tool })}</p>
        <Show when={write.description}>
          {(description) => <p class="text-ink-muted">{description()}</p>}
        </Show>
        <Show
          when={entries.length > 0}
          fallback={<p>{t('artifacts.appWriteNoDetails')}</p>}
        >
          <dl class="grid max-h-60 grid-cols-[auto_1fr] gap-x-3 gap-y-1 overflow-y-auto text-xs">
            <For each={entries}>
              {([key, value]) => (
                <>
                  <dt class="font-medium">{key}</dt>
                  <dd class="break-all font-mono">{shownValue(value)}</dd>
                </>
              )}
            </For>
          </dl>
        </Show>
      </div>
    ),
    confirmLabel: t('artifacts.appWriteConfirm'),
    cancelLabel: t('artifacts.appWriteCancel'),
  });
}
