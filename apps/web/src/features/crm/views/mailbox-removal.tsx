import { t } from '@app/lib/i18n';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Dropdown } from '@ui';
import type { CrmQuery } from '../context/crm-sources';
import type { SharedMailbox } from '../core/mailbox-removal';
import { SharedMailboxesSection as Section } from './shared/mailbox-removal';

/** Shared mailboxes with each row's ⋯ as a menu. */
export function SharedMailboxesSection(props: {
  query: CrmQuery<SharedMailbox[]>;
  userId: string | undefined;
  nameOf: (userId: string) => string;
  disabled: boolean;
  onRemove: (mailbox: SharedMailbox, opener: HTMLElement | undefined) => void;
}) {
  return (
    <Section
      query={props.query}
      userId={props.userId}
      nameOf={props.nameOf}
      menu={(mailbox) => {
        let trigger: HTMLButtonElement | undefined;
        return (
          <Dropdown placement="bottom-end">
            <Dropdown.Trigger
              ref={trigger}
              variant="ghost"
              size="icon-md"
              class="shrink-0"
              disabled={props.disabled}
              aria-label={t('crm.sharedMailboxOptions', {
                name: mailbox().email,
              })}
            >
              <DotsThreeIcon class="size-4" />
            </Dropdown.Trigger>
            <Dropdown.Content class="min-w-60 max-w-80">
              <Dropdown.Group>
                <Dropdown.Item
                  class="text-failure data-highlighted:bg-failure-bg"
                  onSelect={() => props.onRemove(mailbox(), trigger)}
                >
                  <TrashIcon class="size-4" />
                  {t('crm.sharedMailboxRemove')}
                </Dropdown.Item>
              </Dropdown.Group>
            </Dropdown.Content>
          </Dropdown>
        );
      }}
    />
  );
}
