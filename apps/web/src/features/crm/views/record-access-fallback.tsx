import { t } from '@app/lib/i18n';
import { SplitPanelContext } from '@components/app/split-layout/context';
import { registerHotkey } from '@core/hotkey/hotkeys';
import { Show, useContext } from 'solid-js';
import { CrmAccessFallback } from '../components/access-denied';
import { useCrmContext } from '../context/crm-context';

function BackOnEscape(props: { scopeId: string; onBack: () => void }) {
  registerHotkey({
    hotkey: 'escape',
    scopeId: props.scopeId,
    description: () => t('crmRecord.backToView'),
    keyDownHandler: () => {
      props.onBack();
      return true;
    },
    hide: true,
  });
  return null;
}

/**
 * A record opened in the desktop workspace by a member without CRM access.
 * Back and Escape return to the list it was opened from.
 */
export function CrmRecordAccessFallback(props: {
  scopeId: string;
  onBack: () => void;
}) {
  const { accessState, retryAccess, recheckAccess } = useCrmContext();
  const panel = useContext(SplitPanelContext);
  const back = () => {
    recheckAccess?.();
    props.onBack();
  };
  return (
    <>
      <Show when={accessState() === 'denied'}>
        <BackOnEscape scopeId={props.scopeId} onBack={back} />
      </Show>
      <CrmAccessFallback
        state={accessState()}
        onRetry={retryAccess}
        onRecheck={recheckAccess}
        back={{
          label: t('crmRecord.backToView'),
          onBack: back,
          focus: panel?.isPanelActive() ?? true,
        }}
      />
    </>
  );
}
