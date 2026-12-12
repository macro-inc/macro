import { useFocusLock } from '@core/util/createControlledOpenSignal';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import { createSignal } from 'solid-js';
import { dialogOpener, returnFocusTo } from './components/return-focus';

// App-level launchers connect global create actions to the one mounted dialog host.
const [companyOpen, setCompanyOpen] = createSignal(false);
type ContactCreationTarget = {
  company?: { companyId: string };
};
const [contactTarget, setContactTarget] = createSignal<ContactCreationTarget>();
const companyLock = useFocusLock('create-company');
const contactLock = useFocusLock('create-contact');
let companyOpener: HTMLElement | undefined;
let contactOpener: HTMLElement | undefined;
export function openCreateCompanyModal() {
  if (!crmAccessAllowed()) return;
  companyOpener = dialogOpener(document.activeElement);
  companyLock.acquire();
  setCompanyOpen(true);
}
export function openCreateContactModal(company?: { companyId: string }) {
  if (!crmAccessAllowed()) return;
  contactOpener = dialogOpener(document.activeElement);
  contactLock.acquire();
  setContactTarget({ company });
}
export const companyCreation = {
  open: companyOpen,
  close() {
    companyLock.release();
    setCompanyOpen(false);
  },
  returnFocus: returnFocusTo(() => companyOpener),
};
export const contactCreation = {
  target: contactTarget,
  close() {
    contactLock.release();
    setContactTarget(undefined);
  },
  returnFocus: returnFocusTo(() => contactOpener),
};
