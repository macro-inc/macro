import { SidePanel } from '@components/app/side-panel';
import { Match, Switch } from 'solid-js';
import type { CrmRecordRef } from '../core/record';
import { CompanyRecordActions, ContactRecordActions } from './record-actions';

export function RecordHeaderActions(props: { record: CrmRecordRef }) {
  return (
    <div class="ml-auto flex shrink-0 items-center gap-2 touch:gap-1">
      <Switch>
        <Match when={props.record.type === 'company' && props.record.id} keyed>
          {(id) => <CompanyRecordActions companyId={id} />}
        </Match>
        <Match when={props.record.type === 'contact' && props.record.id} keyed>
          {(id) => <ContactRecordActions contactId={id} />}
        </Match>
      </Switch>
      <SidePanel.Toggle />
    </div>
  );
}
