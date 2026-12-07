import { registerScope } from '@core/hotkey/utils';

export * from '../../../../../components/app/split-layout/layoutUtils';

const SPLIT_HOTKEY_SCOPE = 'calendar-header-fixture';
// Search registers Cmd+F on the split's scope.
registerScope({ type: 'dom', scopeId: SPLIT_HOTKEY_SCOPE });

export function useSplitPanelOrThrow() {
  return { splitHotkeyScope: SPLIT_HOTKEY_SCOPE };
}
