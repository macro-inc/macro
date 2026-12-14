import {
  useViewControlHotkeys,
  useViewShell,
} from '@app/components/view-shell';
import { ListHeaderSearch } from '@app/components/view-shell/ListHeader';
import { t } from '@app/lib/i18n';
import { useSplitPanel } from '@components/app/split-layout/layoutUtils';
import { isTouchDevice } from '@core/mobile/isTouchDevice';

/** The list header's search, which Ctrl/Cmd+F focuses as in the other list views. */
export function VaultSearch(props: {
  value: string;
  onValueChange: (value: string) => void;
}) {
  const panel = useSplitPanel();
  const shell = useViewShell();
  // A narrow pane replaces Main with the open item and keeps the list header
  // collapsed and hidden, so Ctrl/Cmd+F must not focus the hidden search field.
  const listCovered = () => shell.detail.placement() === 'replace';
  let focusSearch: (() => void) | undefined;
  if (panel) {
    useViewControlHotkeys({
      scopeId: panel.splitHotkeyScope,
      enabled: () =>
        panel.isPanelActive() && !isTouchDevice() && !listCovered(),
      search: {
        description: t('passwords.search'),
        run: () => {
          focusSearch?.();
          return true;
        },
      },
    });
  }
  return (
    <ListHeaderSearch
      label={t('passwords.search')}
      placeholder={t('passwords.search')}
      value={props.value}
      onValueChange={props.onValueChange}
      registerFocus={(focus) => (focusSearch = focus)}
    />
  );
}
