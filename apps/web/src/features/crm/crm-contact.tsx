import type { ComponentProps } from 'solid-js';
import { RecordTabs } from './components/record-tabs';
import { CrmProvider } from './context/crm-context';
import { CONTACT_SECTIONS, type ContactSection } from './core/record';
import { createAppCrmContext } from './crm-adapter';
import { Contact as View } from './views/contact-detail';
import { ContactVisibilityButton as VisibilityButton } from './views/contact-visibility-button';
import { ContactRecordActions as RecordActions } from './views/record-actions';
import { useRecordTabKeys } from './views/record-tab-keys';

export type { ContactSection } from './core/record';

export function Contact(props: ComponentProps<typeof View>) {
  return (
    <CrmProvider value={createAppCrmContext()}>
      <View {...props} />
    </CrmProvider>
  );
}

/** The contact's section tabs, for a host's top bar. */
export function ContactTabs(props: {
  value: ContactSection;
  onChange: (section: ContactSection) => void;
  compact?: boolean;
}) {
  const tabsRef = useRecordTabKeys({
    sections: () => CONTACT_SECTIONS,
    value: () => props.value,
    onChange: (section) => props.onChange(section),
  });
  return (
    <RecordTabs sections={CONTACT_SECTIONS} tabsRef={tabsRef} {...props} />
  );
}

/** The contact visibility action, for a host's top bar. */
export function ContactVisibilityButton(
  props: ComponentProps<typeof VisibilityButton>
) {
  return (
    <CrmProvider value={createAppCrmContext()}>
      <VisibilityButton {...props} />
    </CrmProvider>
  );
}

/** The record's actions and Share, for a host's top bar. */
export function ContactRecordActions(
  props: ComponentProps<typeof RecordActions>
) {
  return (
    <CrmProvider value={createAppCrmContext()}>
      <RecordActions {...props} />
    </CrmProvider>
  );
}
