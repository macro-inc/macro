import { t } from '@app/lib/i18n';
import { MobileDrawer } from '@components/app/mobile/MobileDrawer';
import DotsThreeIcon from '@icon/system/regular/dots-three.svg';
import TrashIcon from '@icon/system/regular/trash.svg';
import { Button } from '@ui';
import { createSignal, Show } from 'solid-js';
import type { CrmQuery } from '../../context/crm-sources';
import type { SharedMailbox } from '../../core/mailbox-removal';
import { SharedMailboxesSection as Section } from '../shared/mailbox-removal';

/** A shared mailbox's ⋯ and the sheet it opens, titled with whose it is. */
function MailboxSheet(props: {
  mailbox: SharedMailbox;
  name: string;
  disabled: boolean;
  onRemove: (opener: HTMLElement | undefined) => void;
}) {
  const [open, setOpen] = createSignal(false);
  let trigger: HTMLButtonElement | undefined;
  return (
    <MobileDrawer side="bottom" open={open()} onOpenChange={setOpen}>
      <MobileDrawer.Trigger
        ref={trigger}
        as={Button}
        variant="ghost"
        size="icon-md"
        class="size-11 shrink-0"
        disabled={props.disabled}
        aria-label={t('crm.sharedMailboxOptions', {
          name: props.mailbox.email,
        })}
      >
        <DotsThreeIcon class="size-4" />
      </MobileDrawer.Trigger>
      <MobileDrawer.Portal>
        <MobileDrawer.Overlay />
        <MobileDrawer.Content aria-label={props.name}>
          <MobileDrawer.Handle />
          <div class="px-4 pb-3">
            <MobileDrawer.Title class="text-base font-semibold break-words text-ink">
              {props.name}
            </MobileDrawer.Title>
            <Show when={props.mailbox.email !== props.name}>
              <MobileDrawer.Description class="text-xs break-words text-ink-muted">
                {props.mailbox.email}
              </MobileDrawer.Description>
            </Show>
          </div>
          <MobileDrawer.ScrollBody>
            <div class="flex flex-col gap-4 pb-6">
              <MobileDrawer.Section>
                <MobileDrawer.Item
                  class="text-failure"
                  onClick={() => {
                    setOpen(false);
                    props.onRemove(trigger);
                  }}
                >
                  <TrashIcon class="size-4 shrink-0" />
                  <span>{t('crm.sharedMailboxRemove')}</span>
                </MobileDrawer.Item>
              </MobileDrawer.Section>
            </div>
          </MobileDrawer.ScrollBody>
        </MobileDrawer.Content>
      </MobileDrawer.Portal>
    </MobileDrawer>
  );
}

/** Shared mailboxes with each row's ⋯ as a sheet. */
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
      menu={(mailbox, name) => (
        <MailboxSheet
          mailbox={mailbox()}
          name={name()}
          disabled={props.disabled}
          onRemove={(opener) => props.onRemove(mailbox(), opener)}
        />
      )}
    />
  );
}
