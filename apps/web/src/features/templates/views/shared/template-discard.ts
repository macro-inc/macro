import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { confirmDialog } from '@ui';
import { createRoot, getOwner, onCleanup } from 'solid-js';

/** All user dismissals share one owner-bound confirmation; completed saves close directly. */
export function createTemplateDiscardGuard(options: {
  dirty(): boolean;
  pending(): boolean;
  discard(): void;
}) {
  const owner = getOwner();
  let alive = true;
  let closeConfirmation: (() => void) | undefined;
  onCleanup(() => {
    alive = false;
    closeConfirmation?.();
  });
  const close = async () => {
    if (!alive || options.pending() || closeConfirmation) return;
    if (!options.dirty()) {
      options.discard();
      return;
    }
    const { confirmation, dispose } = createRoot(
      (dispose) => ({
        dispose,
        confirmation: confirmDialog(
          () => ({
            title: t('create.templateDiscardTitle'),
            body: t('create.templateDiscardBody'),
            confirmLabel: t('common.discard'),
            cancelLabel: t('viewMenus.keepEditing'),
            tone: 'danger',
          }),
          { owner: getOwner() }
        ),
      }),
      owner
    );
    closeConfirmation = dispose;
    try {
      if ((await confirmation) && alive && !options.pending())
        options.discard();
    } finally {
      closeConfirmation = undefined;
      dispose();
    }
  };
  return () => fireAndForget(close(), 'template-editor');
}
