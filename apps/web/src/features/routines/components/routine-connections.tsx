import XIcon from '@icon/system/regular/x.svg';
import { Button } from '@ui';
import { type Accessor, For, Show } from 'solid-js';
import type { RoutineEditorSlots } from '../context/routine-slots';
import type { RoutineApp } from '../core/draft';
import { RoutineSettingRow } from './routine-editor';

/**
 * The routine's required apps, one row each, and the button that adds them.
 * Its code steps call them and its Ask AI step uses them as tools. An app
 * the viewer hasn't connected has a Connect button on its row: saving needs
 * every one connected.
 */
export function ConnectionRows(props: {
  apps: RoutineApp[];
  connected: Accessor<ReadonlySet<string> | undefined>;
  onChange(apps: RoutineApp[]): void;
  Picker: RoutineEditorSlots['Apps'];
  Connect: RoutineEditorSlots['ConnectApp'];
}) {
  return (
    <>
      <For each={props.apps}>
        {(app) => {
          /** Undefined until the viewer's connections load. */
          const connected = () => props.connected()?.has(app.app_slug);
          return (
            <RoutineSettingRow
              label={app.server_name}
              description={
                connected() === undefined ? undefined : connected() ? (
                  <span class="text-success">Connected</span>
                ) : (
                  <span class="text-failure">
                    Not connected. Connect it before the routine runs.
                  </span>
                )
              }
            >
              <div class="flex items-center gap-1">
                <Show when={connected() === false}>
                  <props.Connect app={app} />
                </Show>
                <Button
                  variant="ghost"
                  size="icon-sm"
                  class="touch:size-11"
                  aria-label={`Remove ${app.server_name}`}
                  onClick={() =>
                    props.onChange(
                      props.apps.filter(
                        (other) => other.app_slug !== app.app_slug
                      )
                    )
                  }
                >
                  <XIcon class="size-4" />
                </Button>
              </div>
            </RoutineSettingRow>
          );
        }}
      </For>
      {/* One row holds the picker whether or not apps are listed, so it stays
          mounted, and open, across picks. */}
      <div class="flex min-h-16 items-center gap-4 border-t border-edge-divider px-6 py-3 first:border-t-0 @max-[600px]/routine:px-4">
        <Show when={!props.apps.length}>
          <div class="flex min-w-0 flex-1 flex-col gap-0.5">
            <span class="text-base text-ink">No connections added</span>
          </div>
        </Show>
        <div class="ml-auto shrink-0">
          <props.Picker
            apps={props.apps}
            onChange={props.onChange}
            variant="button"
          />
        </div>
      </div>
    </>
  );
}
