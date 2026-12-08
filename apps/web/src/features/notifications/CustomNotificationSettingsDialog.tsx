import { t } from '@app/lib/i18n';
import {
  ActionDialogShell,
  Button,
  Checkbox,
  Dialog,
  type ManagedDialogProps,
  openDialog,
} from '@ui';
import { createSignal, For, Show } from 'solid-js';
import { notificationKindLabel } from './components/notification-settings-labels';
import {
  kindsFor,
  type NotificationSettingKind,
  type NotificationSettingsSubject,
} from './core/notification-kinds';

type CustomNotificationSettingsProps = {
  subject: NotificationSettingsSubject;
  /** The channel, section or session the settings are for. */
  targetName: string;
  enabled: ReadonlySet<NotificationSettingKind>;
  /** Where a channel's settings come from: "This channel" or "Inherited from …". */
  source?: string;
  onSave: (kinds: ReadonlySet<NotificationSettingKind>) => void;
};

function CustomNotificationSettingsDialog(
  props: ManagedDialogProps & CustomNotificationSettingsProps
) {
  const [kinds, setKinds] = createSignal<NotificationSettingKind[]>(
    kindsFor(props.subject).filter((kind) => props.enabled.has(kind))
  );

  const toggle = (kind: NotificationSettingKind, checked: boolean) =>
    setKinds((current) =>
      checked
        ? [...current, kind]
        : current.filter((existing) => existing !== kind)
    );

  const save = () => {
    props.onSave(new Set(kinds()));
    props.onOpenChange(false);
  };

  return (
    <Dialog
      open={props.open}
      onOpenChange={props.onOpenChange}
      position="center"
      class="w-full max-w-sm"
    >
      <form
        onSubmit={(event) => {
          event.preventDefault();
          save();
        }}
      >
        <ActionDialogShell>
          <ActionDialogShell.Body>
            <ActionDialogShell.Header>
              <ActionDialogShell.Title>
                {t('channelSections.customNotificationsTitle')}
              </ActionDialogShell.Title>
              <ActionDialogShell.Description>
                {t('channelSections.customNotificationsDescription', {
                  name: props.targetName,
                })}
              </ActionDialogShell.Description>
            </ActionDialogShell.Header>
            <Show when={props.source}>
              {(source) => (
                <div
                  class="px-2 text-xs text-ink-muted"
                  data-notification-settings-source
                >
                  {source()}
                </div>
              )}
            </Show>
            <div class="flex flex-col">
              <For each={kindsFor(props.subject)}>
                {(kind) => (
                  <Checkbox
                    class="flex w-full gap-2 rounded-lg px-2 py-2 not-touch:hover:bg-hover"
                    checked={kinds().includes(kind)}
                    onChange={(checked) => toggle(kind, checked)}
                  >
                    <Checkbox.Control />
                    <Checkbox.Label class="text-sm">
                      {notificationKindLabel(kind)}
                    </Checkbox.Label>
                  </Checkbox>
                )}
              </For>
            </div>
          </ActionDialogShell.Body>
          <ActionDialogShell.Footer>
            <Button
              type="button"
              variant="ghost"
              onClick={() => props.onOpenChange(false)}
            >
              {t('common.cancel')}
            </Button>
            <Button type="submit" variant="primary">
              {t('channelSections.customNotificationsSave')}
            </Button>
          </ActionDialogShell.Footer>
        </ActionDialogShell>
      </form>
    </Dialog>
  );
}

/** The subject's notification kinds as checkboxes, saved together as a full set. */
export function openCustomNotificationSettings(
  props: CustomNotificationSettingsProps
) {
  openDialog(CustomNotificationSettingsDialog, props);
}
