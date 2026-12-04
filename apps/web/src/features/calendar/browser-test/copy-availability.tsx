import '@fontsource-variable/inter';
import '../../../index.css';
import { interfaceLanguageReady } from '@app/lib/i18n';
import { ToastRegion } from '@core/component/Toast/ToastRegion';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { queryClient } from '@queries/client';
import { QueryClientProvider } from '@tanstack/solid-query';
import { render } from 'solid-js/web';
import { CopyAvailabilityDialog } from '../availability/CopyAvailabilityDialog';

document.documentElement.dataset.touchDevice = String(isTouchDevice());

// The app's first render waits for the interface language too (`index.tsx`).
await interfaceLanguageReady(10_000);

/** The dialog the sidebar's Copy availability opens, over the occurrence read. */
function Fixture() {
  return (
    <QueryClientProvider client={queryClient}>
      <CopyAvailabilityDialog open onOpenChange={() => {}} />
      <ToastRegion />
    </QueryClientProvider>
  );
}

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
