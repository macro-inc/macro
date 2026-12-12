import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError } from '@core/util/result';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import GlobeIcon from '@icon/system/regular/globe.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Button, Dialog, EntityComposer, Panel } from '@ui';
import { createMemo, createSignal, createUniqueId, Show } from 'solid-js';
import {
  fieldFiltered,
  inputFiltered,
  pasteNormalized,
} from '../components/record-value-editor';
import {
  CompanyDomainTakenError,
  companyDomainOf,
  companyDomainProblem,
  companyDomainTyped,
  MAX_COMPANY_DOMAIN_LENGTH,
} from '../core/company';
import { COMPANY_DOMAIN_HINT } from '../core/pipeline-record';
import { useCreateCompanyMutation } from './use-crm';

export function companyCreationError(cause: unknown): string {
  if (cause instanceof CompanyDomainTakenError) {
    return cause.holder
      ? t('crm.companyDomainTaken', { company: cause.holder })
      : t('crm.companyDomainTakenHidden');
  }
  if (cause instanceof ThrownResultError) {
    if (cause.errors.some((e) => e.code === 'CONFLICT')) {
      return 'A company with this domain already exists.';
    }
    // Create refuses only the domain as a bad request: not a bare domain, or
    // a personal email provider's.
    if (
      cause.errors.some(
        (e) => e.code === 'BAD_REQUEST' && /domain/i.test(e.message)
      )
    ) {
      return t('crm.companyDomainInvalid');
    }
    if (cause.errors.some((e) => e.code === 'FORBIDDEN')) {
      return "CRM isn't enabled for your team.";
    }
  }
  return 'Failed to create company. Try again.';
}

export function CreateCompanyModal(props: {
  open: boolean;
  onClose(): void;
  onCreated(id: string): void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const createCompanyMutation = useCreateCompanyMutation();
  const [name, setName] = createSignal('');
  const [domain, setDomain] = createSignal('');
  const [error, setError] = createSignal<string>();
  const [domainTried, setDomainTried] = createSignal(false);
  const messageId = createUniqueId();
  const companyName = createMemo(() => name().trim());
  const companyDomain = createMemo(() => companyDomainOf(domain()));
  const domainProblem = createMemo(() => companyDomainProblem(domain()));
  const domainHint = () => {
    const problem = domainProblem();
    return problem === 'invalid' || (problem && domainTried())
      ? COMPANY_DOMAIN_HINT
      : undefined;
  };
  const canSubmit = createMemo(
    () =>
      companyName().length > 0 &&
      !domainHint() &&
      !createCompanyMutation.isPending
  );

  function reset() {
    setName('');
    setDomain('');
    setError(undefined);
    setDomainTried(false);
  }

  function resetAndClose() {
    reset();
    props.onClose();
  }

  function close() {
    if (createCompanyMutation.isPending) return;
    resetAndClose();
  }

  async function submit() {
    if (createCompanyMutation.isPending) return;
    if (!companyName()) {
      setError('Enter a company name');
      return;
    }
    if (domainProblem()) {
      setDomainTried(true);
      return;
    }

    setError(undefined);
    try {
      const { id } = await createCompanyMutation.mutateAsync({
        name: companyName(),
        domain: companyDomain(),
      });
      resetAndClose();
      if (id) props.onCreated(id);
      else toast.success('Company queued for creation');
    } catch (cause) {
      console.error('Failed to create company', cause);
      setError(companyCreationError(cause));
    }
  }

  return (
    <Dialog
      open={props.open}
      onOpenChange={(open) => !open && close()}
      onCloseAutoFocus={props.onCloseAutoFocus}
    >
      <Panel hideBorder class="bg-transparent rounded-[inherit] *:max-h-[75vh]">
        <Panel.Body>
          <form
            class="h-full min-h-0"
            aria-label="New company"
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
                <Dialog.Title class="sr-only">New company</Dialog.Title>
                <EntityComposer.Title class="mb-0 min-w-0 flex-1 self-center">
                  <input
                    autofocus
                    aria-label="Company name"
                    placeholder="Company name"
                    autocomplete="off"
                    data-1p-ignore
                    aria-invalid={error() === 'Enter a company name'}
                    class="ph-no-capture w-full min-w-0 text-xl/7 font-medium outline-none bg-transparent placeholder:text-ink-placeholder"
                    value={name()}
                    disabled={createCompanyMutation.isPending}
                    onInput={(event) => {
                      setName(event.currentTarget.value);
                      setError(undefined);
                    }}
                  />
                </EntityComposer.Title>
                <Button
                  variant="ghost"
                  tabIndex={-1}
                  aria-label="Close"
                  tooltip="Close"
                  size="icon-md"
                  disabled={createCompanyMutation.isPending}
                  onClick={close}
                >
                  <XIcon class="size-4 touch:size-6 shrink-0 pointer-events-none" />
                </Button>
              </EntityComposer.Header>
              <EntityComposer.Main class="gap-4">
                <label class="flex min-w-0 items-center gap-2 px-2 text-sm">
                  <GlobeIcon
                    aria-hidden="true"
                    class="size-4 shrink-0 text-ink-muted"
                  />
                  <input
                    aria-label="Domain"
                    placeholder="Domain (optional), like acme.com"
                    autocomplete="off"
                    spellcheck={false}
                    data-1p-ignore
                    inputMode="url"
                    autocapitalize="off"
                    maxLength={MAX_COMPANY_DOMAIN_LENGTH}
                    aria-invalid={domainHint() ? true : undefined}
                    aria-describedby={domainHint() ? messageId : undefined}
                    class="ph-no-capture w-full min-w-0 bg-transparent text-ink outline-none placeholder:text-ink-placeholder"
                    value={domain()}
                    disabled={createCompanyMutation.isPending}
                    onInput={(event) => {
                      setDomain(inputFiltered(event, companyDomainTyped));
                      setError(undefined);
                    }}
                    onCompositionEnd={(event) =>
                      setDomain(
                        fieldFiltered(event.currentTarget, companyDomainTyped)
                      )
                    }
                    onPaste={(event) =>
                      pasteNormalized(event, companyDomainOf, (value) => {
                        setDomain(value);
                        setError(undefined);
                      })
                    }
                    onBlur={() => {
                      // Switching windows is not leaving the field.
                      if (!document.hasFocus()) return;
                      const bare = companyDomain();
                      if (bare && bare !== domain()) setDomain(bare);
                      else if (domainProblem()) setDomainTried(true);
                    }}
                  />
                </label>
              </EntityComposer.Main>
              <Show when={error() ?? domainHint()}>
                {(message) => (
                  <p
                    id={messageId}
                    role="alert"
                    class="px-2 text-sm text-failure"
                  >
                    {message()}
                  </p>
                )}
              </Show>
              <EntityComposer.Footer class="items-center">
                <span class="flex min-w-0 items-center gap-1.5 px-2 text-xs text-ink-muted">
                  <EnvelopeIcon class="size-4 shrink-0" />
                  <span class="truncate">
                    {companyDomain()
                      ? 'Emails from this domain link to the company'
                      : 'Add contacts to the company by email'}
                  </span>
                </span>
                <EntityComposer.Submit
                  type="submit"
                  class="ml-auto"
                  hasContent={canSubmit()}
                  disabled={!canSubmit()}
                >
                  {createCompanyMutation.isPending
                    ? 'Creating…'
                    : 'Create Company'}
                </EntityComposer.Submit>
              </EntityComposer.Footer>
            </EntityComposer.Root>
          </form>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
