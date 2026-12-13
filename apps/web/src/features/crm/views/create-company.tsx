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
import { useCrmContext } from '../context/crm-context';
import {
  CompanyDomainTakenError,
  companyDomainOf,
  companyDomainProblem,
  companyDomainTyped,
  MAX_COMPANY_DOMAIN_LENGTH,
} from '../core/company';
import type { RecordPrivacy } from '../core/record-privacy';
import { CreateVisibilityMenu } from './create-visibility-menu';
import { recordCreationRefusal } from './record-creation-refusal';
import { useCreateCompanyMutation } from './use-crm';

export function companyCreationError(cause: unknown): string {
  const refusal = recordCreationRefusal(cause);
  if (refusal) return refusal;
  if (cause instanceof CompanyDomainTakenError) {
    return cause.holder
      ? t('crm.companyDomainTaken', { company: cause.holder })
      : t('crm.companyDomainTakenHidden');
  }
  if (cause instanceof ThrownResultError) {
    if (cause.errors.some((e) => e.code === 'CONFLICT')) {
      return t('crm.companyExists');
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
      return t('crm.crmNotEnabled');
    }
  }
  return t('crm.companyCreateFailed');
}

export function CreateCompanyModal(props: {
  open: boolean;
  onClose(): void;
  onCreated(id: string): void;
  onCloseAutoFocus?: (event: Event) => void;
}) {
  const createCompanyMutation = useCreateCompanyMutation();
  const privateRecords = useCrmContext().privateRecordsEnabled();
  const [name, setName] = createSignal('');
  const [domain, setDomain] = createSignal('');
  const [visibility, setVisibility] = createSignal<RecordPrivacy>('team');
  // A missing name is marked on the field; a refused create keeps its cause,
  // worded where it shows.
  const [error, setError] = createSignal<
    { nameMissing: true } | { refused: unknown }
  >();
  const [domainTried, setDomainTried] = createSignal(false);
  const messageId = createUniqueId();
  const companyName = createMemo(() => name().trim());
  const companyDomain = createMemo(() => companyDomainOf(domain()));
  const domainProblem = createMemo(() => companyDomainProblem(domain()));
  const domainHint = () => {
    const problem = domainProblem();
    return problem === 'invalid' || (problem && domainTried())
      ? t('crm.companyDomainHint')
      : undefined;
  };
  const nameMissing = () => {
    const current = error();
    return !!current && 'nameMissing' in current;
  };
  const errorMessage = () => {
    const current = error();
    if (!current) return undefined;
    return 'refused' in current
      ? companyCreationError(current.refused)
      : t('crm.companyNameRequired');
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
    setVisibility('team');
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
      setError({ nameMissing: true });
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
        visibility: privateRecords() ? visibility() : 'team',
      });
      resetAndClose();
      if (id) props.onCreated(id);
      else toast.success(t('crm.companyQueued'));
    } catch (cause) {
      console.error('Failed to create company', cause);
      setError({ refused: cause });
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
            aria-label={t('crm.newCompany')}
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
                  {t('crm.newCompany')}
                </Dialog.Title>
                <EntityComposer.Title class="mb-0 min-w-0 flex-1 self-center">
                  <input
                    autofocus
                    aria-label={t('crm.companyName')}
                    placeholder={t('crm.companyName')}
                    autocomplete="off"
                    data-1p-ignore
                    aria-invalid={nameMissing()}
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
                  aria-label={t('common.close')}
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
                    aria-label={t('crm.domain')}
                    placeholder={t('crm.companyDomainOptional')}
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
                <Show when={privateRecords()}>
                  <EntityComposer.Properties class="px-2">
                    <CreateVisibilityMenu
                      value={visibility()}
                      inherited={false}
                      disabled={createCompanyMutation.isPending}
                      onChange={(next) => {
                        setVisibility(next);
                        setError(undefined);
                      }}
                    />
                  </EntityComposer.Properties>
                </Show>
              </EntityComposer.Main>
              <Show when={errorMessage() ?? domainHint()}>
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
                      ? t('crm.companyDomainLinksEmail')
                      : t('crm.companyAddContactsByEmail')}
                  </span>
                </span>
                <EntityComposer.Submit
                  type="submit"
                  class="ml-auto"
                  hasContent={canSubmit()}
                  disabled={!canSubmit()}
                >
                  {createCompanyMutation.isPending
                    ? t('crm.creatingRecord')
                    : t('crm.createCompany')}
                </EntityComposer.Submit>
              </EntityComposer.Footer>
            </EntityComposer.Root>
          </form>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}
