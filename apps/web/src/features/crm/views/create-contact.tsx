import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import LinkIcon from '@icon/system/regular/link-simple.svg';
import PhoneIcon from '@icon/system/regular/phone.svg';
import UserIcon from '@icon/system/regular/user.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, Dialog, EntityComposer, Panel } from '@ui';
import {
  createMemo,
  createSignal,
  createUniqueId,
  type JSX,
  Show,
} from 'solid-js';
import { match } from 'ts-pattern';
import {
  type CompanyOption,
  CompanySelect,
} from '../components/company-select';
import {
  browserPhoneCountry,
  LinkedinUrlInput,
  type PhoneDraft,
  PhoneNumberInput,
  RoleInput,
} from '../components/contact-field-inputs';
import { useCrmContext } from '../context/crm-context';
import { CONTACT_ROLE_MAX_CHARS } from '../core/contact';
import {
  newContactDetails,
  newContactProblems,
  newContactVisibility,
} from '../core/new-contact';
import type { RecordPrivacy } from '../core/record-privacy';
import { useCompanySelectSearch } from './company-select-search';
import { contactCreationError } from './contact-creation-error';
import {
  CreateVisibilityMenu,
  type NewRecordCompanyVisibility,
} from './create-visibility-menu';
import {
  useCreateContactMutation,
  useIsTeamAdmin,
  useQuickAccessCrmCompaniesQuery,
} from './use-crm';

// A plausible address; the server enforces the real rules.
const EMAIL_PATTERN = /^[^\s@]+@[^\s@]+\.[^\s@]+$/;
// Matches the server's display-name limit.
const MAX_NAME_CHARS = 200;

type FieldError = 'name-missing' | 'name-too-long' | 'email-invalid';

/** Explicitly select any company, including one without a domain. */
function ContactCompanySelect(props: {
  mount: HTMLElement | undefined;
  disabled: boolean;
  value: CompanyOption | undefined;
  onChange: (company: CompanyOption) => void;
  onOpenChange: (open: boolean) => void;
}) {
  const suggestions = useQuickAccessCrmCompaniesQuery();
  const search = useCompanySelectSearch();
  const options = createMemo(() =>
    suggestions.companies().map((company) => ({
      id: company.id,
      name: company.name,
      domain: company.domains[0]?.domain,
    }))
  );
  return (
    <CompanySelect
      id="new-contact-company"
      companies={options()}
      search={search}
      value={props.value}
      onChange={props.onChange}
      onOpenChange={props.onOpenChange}
      loading={suggestions.query.isLoading}
      disabled={props.disabled}
      mount={props.mount}
    />
  );
}

/** One optional detail: its icon, its field, and what's wrong with it below. */
function DetailRow(props: {
  icon: JSX.Element;
  message?: { id: string; text: string; error: boolean };
  ref?: (element: HTMLDivElement) => void;
  children: JSX.Element;
}) {
  return (
    <div class="flex min-w-0 flex-col gap-1 px-2">
      <div ref={props.ref} class="flex min-w-0 items-center gap-2 text-sm">
        {props.icon}
        {props.children}
      </div>
      <Show when={props.message}>
        {(message) => (
          <Show
            when={message().error}
            fallback={
              <p
                id={message().id}
                aria-live="polite"
                class="pl-6 text-xs text-ink-muted"
              >
                {message().text}
              </p>
            }
          >
            <p id={message().id} role="alert" class="pl-6 text-xs text-failure">
              {message().text}
            </p>
          </Show>
        )}
      </Show>
    </div>
  );
}

export function CreateContactModal(props: {
  /** Opens the dialog; without a company, the dialog asks for one. */
  target?: { company?: { companyId: string } };
  onClose(): void;
  onCreated(id: string): void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const context = useCrmContext();
  const createContactMutation = useCreateContactMutation();
  const isTeamAdmin = useIsTeamAdmin();
  const privateRecords = context.privateRecordsEnabled();
  const [name, setName] = createSignal('');
  const [email, setEmail] = createSignal('');
  const [pickedCompany, setPickedCompany] = createSignal<CompanyOption>();
  const [visibility, setVisibility] = createSignal<RecordPrivacy>('team');
  const [role, setRole] = createSignal('');
  const [roleCut, setRoleCut] = createSignal(false);
  const [linkedin, setLinkedin] = createSignal('');
  const [phone, setPhone] = createSignal<PhoneDraft>({
    country: browserPhoneCountry(),
    value: '',
  });
  const [pickerOpen, setPickerOpen] = createSignal(false);
  const [companyOpen, setCompanyOpen] = createSignal(false);
  const [visibilityOpen, setVisibilityOpen] = createSignal(false);
  // Each detail is checked from its first blur or a create on, so the first
  // entry types freely.
  const [linkedinChecked, setLinkedinChecked] = createSignal(false);
  const [phoneChecked, setPhoneChecked] = createSignal(false);
  // The panel clips overflow, so the company menu mounts on the dialog itself.
  const [dialog, setDialog] = createSignal<HTMLElement>();
  // A name or email the dialog refuses is marked on its field; a refused
  // create keeps its cause, worded where it shows.
  const [error, setError] = createSignal<
    { field: FieldError } | { refused: unknown }
  >();
  let linkedinInput: HTMLInputElement | undefined;
  let phoneInput: HTMLInputElement | undefined;
  let phoneRow: HTMLDivElement | undefined;
  const roleMessageId = createUniqueId();
  const linkedinMessageId = createUniqueId();
  const phoneMessageId = createUniqueId();
  const fieldError = () => {
    const current = error();
    return current && 'field' in current ? current.field : undefined;
  };
  const errorMessage = () => {
    const current = error();
    if (!current) return undefined;
    if ('refused' in current)
      return contactCreationError(current.refused, isTeamAdmin());
    return match(current.field)
      .with('name-missing', () => t('crm.contactNameRequired'))
      .with('name-too-long', () =>
        t('crm.contactNameTooLong', { count: MAX_NAME_CHARS })
      )
      .with('email-invalid', () => t('crm.contactEmailInvalid'))
      .exhaustive();
  };
  const company = () => {
    const picked = pickedCompany();
    return props.target?.company ?? (picked && { companyId: picked.id });
  };
  // An id, so writing the same company again starts no new read.
  const companyId = createMemo(() => company()?.companyId);
  const companyPrivacy = context.createRecordPrivacy(
    () => ({ kind: 'company', id: companyId() ?? '' }),
    () => privateRecords() && !!companyId()
  );
  const companyVisibility = createMemo(
    (): NewRecordCompanyVisibility | undefined => {
      if (!companyId()) return undefined;
      const answer = companyPrivacy.answer();
      if (answer)
        return answer.visibility === 'private'
          ? { kind: 'private' }
          : undefined;
      if (companyPrivacy.failed())
        return { kind: 'failed', retry: companyPrivacy.retry };
      return { kind: 'checking' };
    }
  );
  const companyPrivate = () => companyVisibility()?.kind === 'private';
  const phonesShown = () => context.phoneNumbers().enabled;
  const draft = () => ({
    role: role(),
    linkedin: linkedin(),
    phone: phonesShown() ? phone() : undefined,
  });
  const problems = createMemo(() => newContactProblems(draft()));
  const linkedinProblem = () => linkedinChecked() && problems().linkedin;
  const phoneProblem = () => (phoneChecked() ? problems().phone : undefined);
  const roleNotice = () => {
    if (roleCut()) return t('crm.roleCut', { count: CONTACT_ROLE_MAX_CHARS });
    if (role().length >= CONTACT_ROLE_MAX_CHARS)
      return t('crm.roleAtLimit', { count: CONTACT_ROLE_MAX_CHARS });
    return undefined;
  };
  const phoneError = () => {
    const problem = phoneProblem();
    if (problem === 'tooShort') return t('crm.phoneTooShort');
    if (problem === 'invalid') return t('crm.phoneInvalid');
    return undefined;
  };
  const contactName = createMemo(() => name().trim());
  const contactEmail = createMemo(() => email().trim().toLowerCase());
  const canSubmit = createMemo(
    () =>
      contactName().length > 0 &&
      !linkedinProblem() &&
      !phoneProblem() &&
      !createContactMutation.isPending
  );

  function reset() {
    setName('');
    setEmail('');
    setPickedCompany(undefined);
    setVisibility('team');
    setRole('');
    setRoleCut(false);
    setLinkedin('');
    setPhone({ country: browserPhoneCountry(), value: '' });
    setPickerOpen(false);
    setCompanyOpen(false);
    setVisibilityOpen(false);
    setLinkedinChecked(false);
    setPhoneChecked(false);
    setError(undefined);
  }

  function resetAndClose() {
    reset();
    props.onClose();
  }

  function close() {
    if (createContactMutation.isPending) return;
    resetAndClose();
  }

  async function submit() {
    if (createContactMutation.isPending) return;
    setLinkedinChecked(true);
    setPhoneChecked(true);
    if (!contactName()) {
      setError({ field: 'name-missing' });
      return;
    }
    if (Array.from(contactName()).length > MAX_NAME_CHARS) {
      setError({ field: 'name-too-long' });
      return;
    }
    if (contactEmail() && !EMAIL_PATTERN.test(contactEmail())) {
      setError({ field: 'email-invalid' });
      return;
    }
    const details = newContactDetails(draft());
    if (!details) {
      (problems().phone ? phoneInput : linkedinInput)?.focus();
      return;
    }

    setError(undefined);
    try {
      const { id } = await createContactMutation.mutateAsync({
        companyId: companyId(),
        name: contactName(),
        email: contactEmail() || undefined,
        visibility: newContactVisibility({
          chosen: visibility(),
          privateRecords: privateRecords(),
          companyPrivate: companyPrivate(),
        }),
        ...details,
      });
      resetAndClose();
      if (id) props.onCreated(id);
      else toast.success(t('crm.contactQueued'));
    } catch (cause) {
      console.error('Failed to create contact', cause);
      setError({ refused: cause });
    }
  }

  return (
    <Dialog
      open={props.target !== undefined}
      onOpenChange={(open) => !open && close()}
      onCloseAutoFocus={props.onCloseAutoFocus}
      contentRef={(element) => setDialog(element)}
      // A tap above the phone sheet closes only the company list or the
      // visibility menu, as a click outside the desktop dialog does.
      onOutsidePointer={(event) => {
        if (companyOpen() || visibilityOpen()) event.preventDefault();
      }}
    >
      <Panel hideBorder class="bg-transparent rounded-[inherit] *:max-h-[75vh]">
        <Panel.Body>
          <form
            class="h-full min-h-0"
            aria-label={t('crm.newContact')}
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              fireAndForget(submit(), 'crm');
            }}
            onKeyDown={(event) => {
              if (
                event.key === 'Enter' &&
                (event.metaKey || event.ctrlKey) &&
                !event.isComposing
              ) {
                event.preventDefault();
                event.stopPropagation();
                fireAndForget(submit(), 'crm');
              }
            }}
          >
            {/* In the dialog's depth-0 Panel: nested layers measure from a split's depth. */}
            <EntityComposer.Root depth={1}>
              <EntityComposer.Header>
                <Dialog.Title class="sr-only">
                  {t('crm.newContact')}
                </Dialog.Title>
                <EntityComposer.Title class="mb-0 min-w-0 flex-1 self-center">
                  <input
                    autofocus
                    aria-label={t('crm.contactName')}
                    placeholder={t('crm.contactName')}
                    autocomplete="off"
                    data-1p-ignore
                    aria-invalid={
                      fieldError() === 'name-missing' ||
                      fieldError() === 'name-too-long'
                    }
                    class="ph-no-capture w-full min-w-0 text-xl/7 font-medium outline-none bg-transparent placeholder:text-ink-placeholder"
                    value={name()}
                    disabled={createContactMutation.isPending}
                    onInput={(event) => {
                      setName(event.currentTarget.value);
                      setError(undefined);
                    }}
                  />
                </EntityComposer.Title>
                <Button
                  variant="ghost"
                  tabIndex={-1}
                  aria-label={t('common.close')}
                  size="icon-md"
                  disabled={createContactMutation.isPending}
                  onClick={close}
                >
                  <XIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
                </Button>
              </EntityComposer.Header>
              <EntityComposer.Main class="gap-4">
                <label class="flex min-w-0 items-center gap-2 px-2 text-sm">
                  <EnvelopeIcon
                    aria-hidden="true"
                    class="size-4 shrink-0 text-ink-muted"
                  />
                  <span class="flex min-w-0 items-center">
                    <input
                      aria-label={t('crm.email')}
                      type="email"
                      placeholder={t('crm.contactEmailOptional')}
                      autocomplete="off"
                      spellcheck={false}
                      data-1p-ignore
                      aria-invalid={fieldError() === 'email-invalid'}
                      class="ph-no-capture field-sizing-content max-w-full bg-transparent text-ink outline-none placeholder:text-ink-placeholder"
                      value={email()}
                      disabled={createContactMutation.isPending}
                      onInput={(event) => {
                        setEmail(event.currentTarget.value);
                        setError(undefined);
                      }}
                    />
                  </span>
                </label>
                <Show when={!props.target?.company || privateRecords()}>
                  <EntityComposer.Properties class="px-2">
                    <Show when={!props.target?.company}>
                      <ContactCompanySelect
                        mount={dialog()}
                        disabled={createContactMutation.isPending}
                        value={pickedCompany()}
                        onChange={(picked) => {
                          setPickedCompany(picked);
                          setError(undefined);
                        }}
                        onOpenChange={setCompanyOpen}
                      />
                    </Show>
                    <Show when={privateRecords()}>
                      <CreateVisibilityMenu
                        value={visibility()}
                        company={companyVisibility()}
                        disabled={createContactMutation.isPending}
                        onChange={(next) => {
                          setVisibility(next);
                          setError(undefined);
                        }}
                        onOpenChange={setVisibilityOpen}
                      />
                    </Show>
                  </EntityComposer.Properties>
                </Show>
                <DetailRow
                  icon={
                    <UserIcon
                      aria-hidden="true"
                      class="size-4 shrink-0 text-ink-muted"
                    />
                  }
                  message={(() => {
                    const text = roleNotice();
                    return text
                      ? { id: roleMessageId, text, error: false }
                      : undefined;
                  })()}
                >
                  <RoleInput
                    variant="bare"
                    size="sm"
                    aria-label={t('crm.role')}
                    aria-describedby={roleNotice() ? roleMessageId : undefined}
                    placeholder={t('crm.roleOptional')}
                    class="ph-no-capture -ml-1.5 min-w-0 flex-1 px-1.5 text-sm"
                    value={role()}
                    disabled={createContactMutation.isPending}
                    onValueChange={(value, cut) => {
                      setRole(value);
                      setRoleCut(cut);
                      setError(undefined);
                    }}
                  />
                </DetailRow>
                <Show when={phonesShown()}>
                  <DetailRow
                    ref={(element) => {
                      phoneRow = element;
                    }}
                    icon={
                      <PhoneIcon
                        aria-hidden="true"
                        class="size-4 shrink-0 text-ink-muted"
                      />
                    }
                    message={(() => {
                      const text = phoneError();
                      return text
                        ? { id: phoneMessageId, text, error: true }
                        : undefined;
                    })()}
                  >
                    <PhoneNumberInput
                      draft={phone()}
                      onDraftChange={(next) => {
                        setPhone(next);
                        setError(undefined);
                      }}
                      pickerOpen={pickerOpen()}
                      onPickerOpenChange={setPickerOpen}
                      onReturnFocus={() => phoneInput?.focus()}
                      ref={(element: HTMLInputElement) => {
                        phoneInput = element;
                      }}
                      variant="bare"
                      size="sm"
                      aria-label={t('crm.phone')}
                      aria-invalid={!!phoneProblem()}
                      aria-describedby={
                        phoneError() ? phoneMessageId : undefined
                      }
                      class="ph-no-capture -ml-1.5 min-w-0 flex-1 px-1.5 text-sm tabular-nums"
                      disabled={createContactMutation.isPending}
                      onBlur={(event) => {
                        if (!phone().value.trim() || !document.hasFocus())
                          return;
                        // Moving to the country picker is still entering the number.
                        const next = event.relatedTarget;
                        if (next instanceof Node && phoneRow?.contains(next))
                          return;
                        if (pickerOpen()) return;
                        setPhoneChecked(true);
                      }}
                    />
                  </DetailRow>
                </Show>
                <DetailRow
                  icon={
                    <LinkIcon
                      aria-hidden="true"
                      class="size-4 shrink-0 text-ink-muted"
                    />
                  }
                  message={
                    linkedinProblem()
                      ? {
                          id: linkedinMessageId,
                          text: t('crm.linkedinInvalid'),
                          error: true,
                        }
                      : undefined
                  }
                >
                  <LinkedinUrlInput
                    ref={(element: HTMLInputElement) => {
                      linkedinInput = element;
                    }}
                    variant="bare"
                    size="sm"
                    aria-label={t('crm.linkedin')}
                    placeholder={t('crm.linkedinOptional')}
                    aria-invalid={linkedinProblem()}
                    aria-describedby={
                      linkedinProblem() ? linkedinMessageId : undefined
                    }
                    class="ph-no-capture -ml-1.5 min-w-0 flex-1 px-1.5 text-sm"
                    value={linkedin()}
                    disabled={createContactMutation.isPending}
                    onValueChange={(value) => {
                      setLinkedin(value);
                      setError(undefined);
                    }}
                    onBlur={() => {
                      if (linkedin().trim() && document.hasFocus())
                        setLinkedinChecked(true);
                    }}
                  />
                </DetailRow>
              </EntityComposer.Main>
              <Show when={errorMessage()}>
                {(message) => (
                  <p role="alert" class="px-2 text-sm text-failure">
                    {message()}
                  </p>
                )}
              </Show>
              <EntityComposer.Footer class="items-center">
                <EntityComposer.Submit
                  type="submit"
                  class="ml-auto"
                  hasContent={canSubmit()}
                  disabled={!canSubmit()}
                >
                  {createContactMutation.isPending
                    ? t('crm.creatingRecord')
                    : t('crm.createContact')}
                </EntityComposer.Submit>
              </EntityComposer.Footer>
            </EntityComposer.Root>
          </form>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
