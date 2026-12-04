import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { createSignal } from 'solid-js';
import type { CrmShareRecord } from '../../context/crm-context';

/** What a record's actions asked the app to open, oldest first. */
export type OpenedAction =
  | { action: 'email'; recipients: string[] }
  | { action: 'task'; key: string; references: string[] }
  | ({ action: 'chat' | 'share' } & CrmShareRecord);

export const [opened, setOpened] = createSignal<OpenedAction[]>([]);

export const recordOpened = (action: OpenedAction) =>
  setOpened((previous) => [...previous, action]);

/** The app's Share opens its forward dialog; here it records the record. */
export function ShareStandIn(props: { record: CrmShareRecord }) {
  return (
    <HeaderActionButton
      grouped
      label="Share"
      icon={<span aria-hidden="true">↗</span>}
      onClick={() => recordOpened({ action: 'share', ...props.record })}
    />
  );
}
