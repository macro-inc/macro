import { useDevtoolsAllowed } from '@app/features/devtools/primitives/allowed';
import { openDevtools } from '@app/features/devtools/primitives/shell';
import {
  clearAllDebugSettings,
  DEBUG_SETTINGS,
  type DebugSettingDef,
  debugSettings,
  getDebugSetting,
  setDebugSetting,
} from '@app/lib/debugSettings';
import { useSettingsState } from '@core/constant/SettingsState';
import { Button, ToggleSwitch } from '@ui';
import { For, Show } from 'solid-js';
import { CacheSyncDebug } from './components/cache-sync-debug';
import { SettingsCard, SettingsPage, SettingsRow } from './primitives';

function DebugSettingRow(props: { setting: DebugSettingDef }) {
  const checked = () => getDebugSetting(props.setting.key);

  return (
    <SettingsRow
      label={props.setting.label}
      description={props.setting.description}
    >
      <ToggleSwitch
        size="md"
        checked={checked()}
        onChange={(value) => setDebugSetting(props.setting.key, value)}
      />
    </SettingsRow>
  );
}

export function Admin() {
  const hasActiveSettings = () => Object.keys(debugSettings()).length > 0;
  const devtoolsAllowed = useDevtoolsAllowed();
  const { closeSettings } = useSettingsState();

  return (
    <SettingsPage
      title="Debug"
      description="Local toggles and diagnostics for debugging — only visible to Macro staff."
      actions={
        <Button
          variant="secondary"
          size="sm"
          disabled={!hasActiveSettings()}
          onClick={clearAllDebugSettings}
        >
          Reset all
        </Button>
      }
    >
      <Show when={devtoolsAllowed()}>
        <SettingsCard>
          <SettingsRow
            label="Devtools"
            description="Feature flags, logs, and what the app reports while it runs."
          >
            <Button
              variant="secondary"
              size="sm"
              onClick={() => {
                // Settings goes first: devtools opens over the page behind it.
                closeSettings();
                openDevtools();
              }}
            >
              Open devtools
            </Button>
          </SettingsRow>
        </SettingsCard>
      </Show>

      <SettingsCard>
        <For each={DEBUG_SETTINGS}>
          {(setting) => <DebugSettingRow setting={setting} />}
        </For>
      </SettingsCard>

      <CacheSyncDebug />
    </SettingsPage>
  );
}
