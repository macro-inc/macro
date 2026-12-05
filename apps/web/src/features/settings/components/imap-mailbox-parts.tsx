import { ListSkeleton } from '@app/components/view-shell/ListSkeleton';
import { type TranslationKey, t } from '@app/lib/i18n';
import CheckIcon from '@icon/system/regular/check.svg';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import type {
  AccountMailSettings,
  FolderRole,
  FolderSetting,
} from '@service-email/generated/schemas';
import { Checkbox, Dropdown } from '@ui';
import { For, Show } from 'solid-js';
import {
  outsideSync,
  SELECTABLE_ROLES,
  type SelectableRole,
} from '../core/imap-folder-settings';

const ROLE_LABELS: Record<FolderRole, TranslationKey> = {
  inbox: 'imap.roleInbox',
  sent: 'imap.roleSent',
  drafts: 'imap.roleDrafts',
  archive: 'imap.roleArchive',
  trash: 'imap.roleTrash',
  junk: 'imap.roleJunk',
  other: 'imap.roleOther',
};
const AUTOMATIC = 'automatic';

/** Both servers on one read-only line. */
export function ImapServerSummary(props: { settings: AccountMailSettings }) {
  const server = (endpoint: AccountMailSettings['imap']) =>
    `${endpoint.host}:${endpoint.port}`;
  return (
    <p class="ph-no-capture text-sm text-ink-muted [overflow-wrap:anywhere]">
      {t('imap.serversSummary', {
        incoming: server(props.settings.imap),
        outgoing: server(props.settings.smtp),
      })}
    </p>
  );
}

/** Placeholder for the server line and the first folder rows. */
export function ImapSettingsSkeleton() {
  return (
    <ListSkeleton.Root label={t('imap.loadingSettings')} class="grid gap-4">
      <ListSkeleton.Bar class="h-3 w-3/4" />
      <div class="grid gap-5 pt-2">
        <For each={[0, 1, 2]}>
          {() => (
            <div class="flex items-center justify-between gap-3">
              <ListSkeleton.Bar class="h-3 w-32" />
              <ListSkeleton.Bar class="size-4 rounded" />
            </div>
          )}
        </For>
      </div>
    </ListSkeleton.Root>
  );
}

/**
 * One folder as a settings row: its name and status, its sync choice, and a
 * menu to override its role. Inbox is always synced and keeps its role.
 */
export function ImapFolderRow(props: {
  folder: FolderSetting;
  roleOverride: SelectableRole | undefined;
  included: boolean;
  disabled: boolean;
  onRole: (role: SelectableRole | undefined) => void;
  onIncluded: (included: boolean) => void;
}) {
  const isInbox = () => props.folder.detectedRole === 'inbox';
  const status = () => {
    const parts: string[] = [];
    if (isInbox()) parts.push(t('imap.alwaysSynced'));
    if (props.roleOverride)
      parts.push(
        t('imap.assignedRole', { role: t(ROLE_LABELS[props.roleOverride]) })
      );
    if (props.folder.effectiveRole === 'drafts')
      parts.push(t('imap.serverDraftsNotSynced'));
    if (outsideSync(props.folder)) parts.push(t('imap.outsideSync'));
    return parts.join(' · ');
  };
  return (
    <div class="flex min-h-11 items-center justify-between gap-3 py-1.5">
      <div class="flex min-w-0 flex-col">
        <span class="ph-no-capture truncate text-sm">{props.folder.name}</span>
        <Show when={status()}>
          <span class="text-xs text-ink-muted">{status()}</span>
        </Show>
      </div>
      <Show when={!isInbox()}>
        <div class="flex shrink-0 items-center gap-1">
          <Show when={props.folder.effectiveRole !== 'drafts'}>
            <Checkbox
              disabled={props.disabled}
              checked={props.included}
              onChange={props.onIncluded}
              class="text-sm"
            >
              <Checkbox.Control />
              <Checkbox.Label>
                <span aria-hidden="true">{t('imap.syncFolder')}</span>
                <span class="sr-only">
                  {t('imap.syncNamedFolder', { folder: props.folder.name })}
                </span>
              </Checkbox.Label>
            </Checkbox>
          </Show>
          <Dropdown placement="bottom-end">
            <Dropdown.Trigger
              variant="ghost"
              size="icon-sm"
              disabled={props.disabled}
              aria-label={t('imap.roleFor', { folder: props.folder.name })}
            >
              <DotsThreeIcon class="size-4" />
            </Dropdown.Trigger>
            <Dropdown.Content class="min-w-60 max-w-[calc(100vw-1rem)]">
              <Dropdown.Group>
                <Dropdown.GroupLabel>{t('imap.role')}</Dropdown.GroupLabel>
                <Dropdown.RadioGroup
                  value={props.roleOverride ?? AUTOMATIC}
                  onChange={(value) =>
                    props.onRole(
                      SELECTABLE_ROLES.find((role) => role === value)
                    )
                  }
                >
                  <RoleOption value={AUTOMATIC}>
                    {t('imap.automaticRole', {
                      role: t(ROLE_LABELS[props.folder.detectedRole]),
                    })}
                  </RoleOption>
                  <For each={SELECTABLE_ROLES}>
                    {(role) => (
                      <RoleOption value={role}>
                        {t(ROLE_LABELS[role])}
                      </RoleOption>
                    )}
                  </For>
                </Dropdown.RadioGroup>
              </Dropdown.Group>
            </Dropdown.Content>
          </Dropdown>
        </div>
      </Show>
    </div>
  );
}

function RoleOption(props: { value: string; children: string }) {
  return (
    <Dropdown.RadioItem value={props.value}>
      <span class="flex-1">{props.children}</span>
      <Dropdown.ItemIndicator>
        <CheckIcon class="size-3.5 text-ink" />
      </Dropdown.ItemIndicator>
    </Dropdown.RadioItem>
  );
}
