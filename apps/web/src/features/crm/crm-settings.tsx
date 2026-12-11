import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { activeTabId } from '@core/signal/settingsTab';
import type { ComponentProps } from 'solid-js';
import { useMobileSettings } from '../settings/context/mobile-settings';
import { CrmProvider } from './context/crm-context';
import { createAppCrmContext } from './crm-adapter';
import { createEntryPlace } from './settings-place';
import { Crm as View } from './views/crm-settings';

export function CrmSettings(props: ComponentProps<typeof View>) {
  const settings = useMobileSettings();
  // The phone sheet sits outside every split and starts over when it opens.
  const panel = useSplitPanel();
  const place = panel
    ? createEntryPlace(panel.handle, () => activeTabId() !== 'CRM')
    : undefined;
  return (
    <CrmProvider value={createAppCrmContext()}>
      <View
        {...props}
        place={place}
        onOpenThread={() => {
          settings.close();
          props.onOpenThread?.();
        }}
      />
    </CrmProvider>
  );
}
