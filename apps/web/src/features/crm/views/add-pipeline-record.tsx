import { t } from '@app/lib/i18n';
import { registerHotkey, useHotkeyDOMScope } from '@core/hotkey/hotkeys';
import { isTouchDevice } from '@core/mobile/isTouchDevice';
import { fireAndForget } from '@core/util/fireAndForget';
import EnvelopeIcon from '@icon/system/regular/envelope.svg';
import GlobeIcon from '@icon/system/regular/globe.svg';
import TableIcon from '@icon/system/regular/table.svg';
import XIcon from '@icon/system/regular/x.svg';
import { Key } from '@solid-primitives/keyed';
import {
  Button,
  buttonClasses,
  Dialog,
  EntityComposer,
  Hotkey,
  Panel,
} from '@ui';
import { Skeleton } from '@ui/components/Skeleton';
import {
  createMemo,
  createSignal,
  createUniqueId,
  type JSX,
  Match,
  Show,
  Switch,
} from 'solid-js';
import {
  GridCell,
  type GridCellProps,
} from '../../database/components/grid-cell';
import type {
  DatabaseCellValue,
  DatabaseViewColumn,
} from '../../database/core/database-view';
import type { GridCellControl } from '../../database/core/grid-cell-editor';
import { canEditCell, titleColumn } from '../../database/core/table';
import type { RecordCreation } from '../../database/primitives/record-actions';
import { PropertyIcon } from '../../database-shared/property-icon';
import {
  type CompanyOption,
  CompanySelect,
} from '../components/company-select';
import { PickedRecord, RecordSearch } from '../components/record-search';
import {
  fieldFiltered,
  inputFiltered,
  pasteNormalized,
} from '../components/record-value-editor';
import { startingValues } from '../core/add-to-pipeline';
import {
  companyDomainOf,
  companyDomainProblem,
  companyDomainTyped,
  MAX_COMPANY_DOMAIN_LENGTH,
} from '../core/company';
import type { TrackedPipeline } from '../core/pipeline';
import {
  COMPANY_DOMAIN_HINT,
  contactCompany,
  type DomainCompany,
  newRecordChoice,
  type RecordChoice,
  type RecordChoiceProblem,
  type RecordField,
  type RecordOption,
  recordChoiceProblem,
} from '../core/pipeline-record';
import {
  missingStageFields,
  requiredStageFields,
  type StageRequirement,
} from '../core/stage-requirements';
import { useCompanySelectSearch } from './company-select-search';
import { contactCreationError } from './contact-creation-error';
import { companyCreationError } from './create-company';
import {
  useCreateCompanyMutation,
  useCreateContactMutation,
  useIsTeamAdmin,
  useQuickAccessCrmCompaniesQuery,
  useQuickAccessCrmContactsQuery,
} from './use-crm';

/** Why Add was refused: at the record, at pipeline fields, or for the row as a whole. */
type Refusal =
  | { kind: 'record'; problem: RecordChoiceProblem }
  | { kind: 'missing' }
  | { kind: 'deleted-option' }
  | { kind: 'row'; message: string };

const missingMessage = (columns: DatabaseViewColumn[]) =>
  `Fill in ${columns.map((column) => column.name).join(', ')} for the selected stage.`;

const deletedOptionMessage = (column: DatabaseViewColumn) =>
  `The selected ${column.name} option was deleted. Choose another value.`;

type CellRenderers = Pick<
  GridCellProps,
  | 'renderTextEditor'
  | 'renderTextValue'
  | 'renderLinkValue'
  | 'renderMentionPicker'
  | 'renderMentionValue'
>;

/** A form for a whole pipeline row: its company or contact, then every field the pipeline has. */
export function AddPipelineRecordDialog(
  props: CellRenderers & {
    pipeline: Pick<TrackedPipeline, 'name' | 'recordType'>;
    columns: DatabaseViewColumn[];
    requirements?: StageRequirement[];
    requirementsLoading?: boolean;
    requirementsError?: boolean;
    /** Values the row starts with, such as the stage of the board lane it was added in. */
    initialValues: Record<string, DatabaseCellValue>;
    /** The company or contact the row is for, when it is added from that record's page. */
    record?: RecordOption;
    onCreate: (creation: RecordCreation) => Promise<boolean>;
    onClose: () => void;
  }
) {
  const company = props.pipeline.recordType === 'company';
  const createCompany = useCreateCompanyMutation(false);
  const createContact = useCreateContactMutation(false);
  const isTeamAdmin = useIsTeamAdmin();
  // A row added from the record's own page has no record to pick or create,
  // so it reads neither list.
  const companies = props.record
    ? undefined
    : useQuickAccessCrmCompaniesQuery();
  const contacts =
    company || props.record ? undefined : useQuickAccessCrmContactsQuery();
  // Only a new contact chooses a company.
  const companySearch =
    company || props.record ? undefined : useCompanySelectSearch();
  // A company the server search found lies beyond Quick Access: keep the one
  // picked, so the draft can show it and the contact can join it.
  const [pickedCompany, setPickedCompany] = createSignal<CompanyOption>();
  const pickedBeyondList = () => {
    const picked = pickedCompany();
    return picked &&
      !companies?.companies().some((entry) => entry.id === picked.id)
      ? picked
      : undefined;
  };
  const companyList = () => companies?.companies() ?? [];
  const options = (): RecordOption[] =>
    contacts
      ? contacts.contacts().map((contact) => ({
          id: contact.id,
          name: contact.name || contact.email || '',
          detail: contact.email ?? '',
        }))
      : companyList().map((entry) => ({
          id: entry.id,
          name: entry.name,
          detail: entry.domains[0]?.domain ?? '',
        }));
  const domainCompanies = () => {
    const listed = companyList().flatMap<DomainCompany>((entry) =>
      entry.domains.length
        ? entry.domains.map((domain) => ({
            id: entry.id,
            domain: domain.domain,
          }))
        : [{ id: entry.id, domain: undefined }]
    );
    const picked = pickedBeyondList();
    return picked
      ? [...listed, { id: picked.id, domain: picked.domain }]
      : listed;
  };
  const companyOptions = createMemo(() => {
    const listed = companyList().map((company) => ({
      id: company.id,
      name: company.name,
      domain: company.domains[0]?.domain,
    }));
    const picked = pickedBeyondList();
    return picked ? [...listed, picked] : listed;
  });
  // One intent per dialog, so submitting again never adds a second row.
  const intentId = `pipeline-record:${createUniqueId()}`;
  const [choice, setChoice] = createSignal<RecordChoice | undefined>(
    props.record && { kind: 'existing', record: props.record }
  );
  // System fields such as Outcome and currency start from their defaults.
  const initialValues = startingValues(props.columns, props.initialValues);
  const [draftValues, setDraftValues] = createSignal(initialValues);
  const [selectedOptions, setSelectedOptions] = createSignal<
    Record<string, string>
  >(
    Object.fromEntries(
      props.columns.flatMap((column) => {
        if (column.dataType !== 'SELECT_STRING' || column.isMultiSelect)
          return [];
        const option = column.options.find(
          (option) => option.label === initialValues[column.id]
        );
        return option ? [[column.id, option.id]] : [];
      })
    )
  );
  // Keep selections tied to option identities while schema polling renames labels.
  // Deleted columns leave the submitted row; surviving drafts retain their edits.
  const values = createMemo<Record<string, DatabaseCellValue>>(() =>
    Object.fromEntries(
      props.columns.flatMap((column) => {
        const value = draftValues()[column.id];
        if (value === undefined) return [];
        const selected = selectedOptions()[column.id];
        const option =
          selected && column.options.find((option) => option.id === selected);
        return [[column.id, option ? option.label : value]];
      })
    )
  );
  const [newOption, setNewOption] = createSignal<string>();
  const [pending, setPending] = createSignal(false);
  const [refusal, setRefusal] = createSignal<Refusal>();
  const [domainTried, setDomainTried] = createSignal(false);
  const fieldIds = createUniqueId();
  const recordFieldId = `${fieldIds}-record`;
  const recordMessageId = `${recordFieldId}-problem`;
  const rowMessageId = `${fieldIds}-row-problem`;
  const nameInputId = `${recordFieldId}-name`;
  const emailInputId = `${recordFieldId}-email`;
  const domainInputId = `${recordFieldId}-domain`;
  const columnFieldId = (columnId: string) => `${fieldIds}-${columnId}`;
  const [dialog, setDialog] = createSignal<HTMLElement>();
  let fieldList: HTMLDivElement | undefined;
  const title = () => titleColumn(props.columns);
  const fields = () =>
    props.columns.filter(
      (column) =>
        column.id !== title()?.id && !column.relation && canEditCell(column)
    );
  const required = () =>
    requiredStageFields(props.columns, props.requirements ?? [], values());
  const noun = company ? 'deal' : 'contact';
  const submitLabel = company ? 'Add deal' : 'Add contact';
  const existing = () => {
    const current = choice();
    return current?.kind === 'existing' ? current.record : undefined;
  };
  const newCompany = () => {
    const current = choice();
    return current?.kind === 'new-company' ? current : undefined;
  };
  const newContact = () => {
    const current = choice();
    return current?.kind === 'new-contact' ? current : undefined;
  };
  /** What the new company's domain needs, once it is worth saying. */
  const domainHint = () => {
    const problem = companyDomainProblem(newCompany()?.domain ?? '');
    return problem === 'invalid' || (problem && domainTried())
      ? COMPANY_DOMAIN_HINT
      : undefined;
  };
  const recordProblem = () => {
    const current = refusal();
    return current?.kind === 'record' ? current.problem : undefined;
  };
  const recordMessage = () => recordProblem()?.message ?? domainHint();
  const invalidRecordField = (): RecordField | undefined =>
    recordProblem()?.field ?? (domainHint() ? 'domain' : undefined);
  // The company picker marks itself; the other record fields have no frame
  // of their own, so their box shows it.
  const recordBoxInvalid = () => {
    const field = invalidRecordField();
    return field !== undefined && field !== 'company';
  };
  const recordDescribedBy = (field: RecordField) =>
    invalidRecordField() === field ? recordMessageId : undefined;
  const missingNow = () => {
    const titleField = title();
    return missingStageFields(
      required().filter((column) => column.id !== titleField?.id),
      values()
    );
  };
  /** The fields a refused Add found missing, as they stand now. */
  const stillMissing = () =>
    refusal()?.kind === 'missing' ? missingNow() : [];
  const shown = (column: DatabaseViewColumn) =>
    fields().some((field) => field.id === column.id);
  const deletedSelection = () =>
    props.columns.find(
      (column) =>
        column.dataType === 'SELECT_STRING' &&
        !column.isMultiSelect &&
        selectedOptions()[column.id] &&
        !column.options.some(
          (option) => option.id === selectedOptions()[column.id]
        )
    );
  /** The field a refused Add found holding a deleted option, while it still does. */
  const deletedOption = () =>
    refusal()?.kind === 'deleted-option' ? deletedSelection() : undefined;
  const fieldMessage = (columnId: string) => {
    const column = deletedOption();
    return column?.id === columnId ? deletedOptionMessage(column) : undefined;
  };
  const fieldMissing = (columnId: string) =>
    stillMissing().some((column) => column.id === columnId);
  // Above the buttons, outside the scrolling fields: the missing fields, which
  // can be several and far apart, so the list stays in view while any is
  // empty, and a refused field the form doesn't show.
  const rowMessage = () => {
    const current = refusal();
    if (current?.kind === 'row') return current.message;
    const column = deletedOption();
    if (column) return shown(column) ? undefined : deletedOptionMessage(column);
    const missing = stillMissing();
    return missing.length ? missingMessage(missing) : undefined;
  };
  const suggestedCompany = () => {
    const match = contactCompany(newContact()?.email ?? '', domainCompanies());
    return companyOptions().find((company) => company.id === match?.id);
  };
  const changeChoice = (next: RecordChoice | undefined) => {
    if (next?.kind !== 'new-company') setDomainTried(false);
    setChoice(next);
    setRefusal((current) =>
      current?.kind === 'record' || current?.kind === 'row'
        ? undefined
        : current
    );
  };
  // Choosing a record, going back to the search, or a submit that creates the
  // record replaces the control that had focus, which would leave it on the
  // page behind the dialog. A choice moves focus on to the next field (not to
  // Change, which a second Enter would press), going back focuses the search,
  // and a failed submit focuses the submit button for another try. Phones
  // leave focus alone, as the other CRM pickers do.
  const focusLost = () => {
    const active = document.activeElement;
    return !active || active === document.body || active === dialog();
  };
  /** Tries each target in turn while focus is still lost. */
  const focusReplacement = (...targets: (() => void)[]) => {
    if (isTouchDevice()) return;
    queueMicrotask(() => {
      for (const focus of targets) {
        if (!focusLost()) return;
        focus();
      }
    });
  };
  const cellControls = new Map<string, GridCellControl>();
  const focusFirstField = () => {
    const first = fields()[0];
    if (first) cellControls.get(first.id)?.focus();
  };
  const focusPicker = () =>
    dialog()
      ?.querySelector<HTMLElement>('[data-picker-focus]:not(:disabled)')
      ?.focus();
  const choose = (next: RecordChoice | undefined) => {
    changeChoice(next);
    if (next) focusReplacement(focusFirstField, focusPicker);
    else focusReplacement(focusPicker);
  };
  const companySelectId = createUniqueId();
  // A refused Add brings the field it is about into view with its message,
  // and on a keyboard moves focus there.
  const reveal = (fieldId: string, focus: () => void) =>
    queueMicrotask(() => {
      if (!isTouchDevice()) focus();
      document.getElementById(fieldId)?.scrollIntoView({ block: 'nearest' });
    });
  const revealRecordField = (field: RecordField) => {
    const control = {
      name: nameInputId,
      email: emailInputId,
      domain: domainInputId,
      company: companySelectId,
    }[field];
    reveal(recordFieldId, () => document.getElementById(control)?.focus());
  };
  const refuseRecord = (problem: RecordChoiceProblem) => {
    setRefusal({ kind: 'record', problem });
    revealRecordField(problem.field);
  };
  const focusSubmit = () =>
    dialog()
      ?.querySelector<HTMLElement>('button[type="submit"]:not(:disabled)')
      ?.focus();
  const refuseFields = (columns: DatabaseViewColumn[], next: Refusal) => {
    setRefusal(next);
    const first = fields().find((field) =>
      columns.some((column) => column.id === field.id)
    );
    if (first)
      reveal(columnFieldId(first.id), () =>
        cellControls.get(first.id)?.focus()
      );
    else if (!isTouchDevice()) queueMicrotask(focusSubmit);
  };
  const write = (columnId: string, value: DatabaseCellValue) => {
    setDraftValues((current) => ({ ...current, [columnId]: value }));
    setSelectedOptions((current) => {
      const next = { ...current };
      const column = props.columns.find((column) => column.id === columnId);
      const option =
        column?.dataType === 'SELECT_STRING' && !column.isMultiSelect
          ? column.options.find((option) => option.label === value)
          : undefined;
      if (option) next[columnId] = option.id;
      else delete next[columnId];
      return next;
    });
    // Missing fields and a deleted option follow the values, and the record's
    // refusal its own edits; only a failed save is cleared by any edit.
    setRefusal((current) => (current?.kind === 'row' ? undefined : current));
    return Promise.resolve(true);
  };

  /** The record's id, creating it first when it is new; a created record stays picked for a retry. */
  async function savedRecordId(current: RecordChoice): Promise<string> {
    if (current.kind === 'existing') return current.record.id;
    if (current.kind === 'new-company') {
      const domain = companyDomainOf(current.domain) ?? '';
      const { id } = await createCompany.mutateAsync({
        name: current.name.trim(),
        domain: domain || undefined,
      });
      if (!id) throw new Error('The company has no saved ID yet.');
      setChoice({
        kind: 'existing',
        record: { id, name: current.name.trim(), detail: domain },
      });
      return id;
    }
    const email = current.email.trim().toLowerCase();
    const joins = current.companyId
      ? companyOptions().find((company) => company.id === current.companyId)
      : undefined;
    if (!joins) throw new Error('A new contact needs a company.');
    const { id } = await createContact.mutateAsync({
      companyId: joins.id,
      name: current.name.trim(),
      email,
    });
    if (!id) throw new Error('The contact has no saved ID yet.');
    setChoice({
      kind: 'existing',
      record: { id, name: current.name.trim(), detail: email },
    });
    return id;
  }

  const [attachHotkeys, hotkeyScope] = useHotkeyDOMScope(
    'add-pipeline-record',
    true
  );
  registerHotkey({
    hotkey: 'cmd+enter',
    scopeId: hotkeyScope,
    description: submitLabel,
    keyDownHandler: () => {
      fireAndForget(submit(), 'crm');
      return true;
    },
    runWithInputFocused: true,
  });

  async function submit() {
    // A field still being edited saves its value when it loses focus.
    const editing = document.activeElement;
    if (editing instanceof HTMLElement && fieldList?.contains(editing))
      editing.blur();
    const current = choice();
    const titleField = title();
    if (
      pending() ||
      props.requirementsLoading ||
      props.requirementsError ||
      !current ||
      !titleField
    )
      return;
    if (
      current.kind === 'new-company' &&
      companyDomainProblem(current.domain)
    ) {
      setDomainTried(true);
      revealRecordField('domain');
      return;
    }
    const problem = recordChoiceProblem(current, domainCompanies());
    if (problem) {
      refuseRecord(problem);
      return;
    }
    const deleted = deletedSelection();
    if (deleted) {
      refuseFields([deleted], { kind: 'deleted-option' });
      return;
    }
    const missing = missingNow();
    if (missing.length) {
      refuseFields(missing, { kind: 'missing' });
      return;
    }
    setRefusal(undefined);
    setPending(true);
    let failed = false;
    try {
      const recordId = await savedRecordId(current);
      const saved = await props.onCreate({
        values: { ...values(), [titleField.id]: recordId },
        open: false,
        intentId,
        option: newOption(),
      });
      if (saved) props.onClose();
      else {
        failed = true;
        setRefusal({
          kind: 'row',
          message: `Could not add this ${noun}. Try again.`,
        });
      }
    } catch (cause) {
      failed = true;
      console.error(`Failed to add a pipeline ${noun}`, cause);
      setRefusal({
        kind: 'row',
        message: company
          ? companyCreationError(cause)
          : contactCreationError(cause, isTeamAdmin()),
      });
    } finally {
      setPending(false);
    }
    if (failed) focusReplacement(focusSubmit);
  }

  function close() {
    if (!pending()) props.onClose();
  }

  const recordPicker = () => (
    <Switch
      fallback={
        <RecordSearch
          recordType={props.pipeline.recordType}
          options={options()}
          loading={(contacts ?? companies)?.query.isLoading ?? false}
          mount={dialog()}
          onPick={(record) => choose({ kind: 'existing', record })}
          onCreate={(search) =>
            changeChoice(newRecordChoice(props.pipeline.recordType, search))
          }
        />
      }
    >
      <Match when={existing()}>
        {(record) => (
          <PickedRecord
            recordType={props.pipeline.recordType}
            record={record()}
            disabled={pending()}
            onChange={props.record ? undefined : () => choose(undefined)}
          />
        )}
      </Match>
      <Match when={newCompany()}>
        {(draft) => (
          <NewRecordFields
            nameId={nameInputId}
            nameDescribedBy={recordDescribedBy('name')}
            name={draft().name}
            namePlaceholder="Company name"
            disabled={pending()}
            onName={(name) => changeChoice({ ...draft(), name })}
            onCancel={() => choose(undefined)}
            cancelLabel="Choose an existing company"
          >
            <GlobeIcon
              aria-hidden="true"
              class="size-4 shrink-0 text-ink-muted"
            />
            <input
              id={domainInputId}
              aria-label={t('crm.domain')}
              placeholder={t('crm.domain')}
              autocomplete="off"
              spellcheck={false}
              data-1p-ignore
              class="ph-no-capture w-full min-w-0 bg-transparent text-ink outline-none placeholder:text-ink-placeholder"
              inputMode="url"
              autocapitalize="off"
              maxLength={MAX_COMPANY_DOMAIN_LENGTH}
              aria-invalid={invalidRecordField() === 'domain' || undefined}
              aria-describedby={recordDescribedBy('domain')}
              value={draft().domain}
              disabled={pending()}
              onInput={(event) =>
                changeChoice({
                  ...draft(),
                  domain: inputFiltered(event, companyDomainTyped),
                })
              }
              onCompositionEnd={(event) =>
                changeChoice({
                  ...draft(),
                  domain: fieldFiltered(
                    event.currentTarget,
                    companyDomainTyped
                  ),
                })
              }
              onPaste={(event) =>
                pasteNormalized(event, companyDomainOf, (domain) =>
                  changeChoice({ ...draft(), domain })
                )
              }
              onBlur={() => {
                // Switching windows is not leaving the field.
                if (!document.hasFocus()) return;
                const domain = companyDomainOf(draft().domain);
                // Tidying the domain is no edit: a refusal that just moved
                // focus to another field stays.
                if (domain && domain !== draft().domain)
                  setChoice({ ...draft(), domain });
                else if (companyDomainProblem(draft().domain))
                  setDomainTried(true);
              }}
            />
          </NewRecordFields>
        )}
      </Match>
      <Match when={newContact()}>
        {(draft) => (
          <>
            <NewRecordFields
              nameId={nameInputId}
              nameDescribedBy={recordDescribedBy('name')}
              name={draft().name}
              namePlaceholder="Contact name"
              disabled={pending()}
              onName={(name) => changeChoice({ ...draft(), name })}
              onCancel={() => choose(undefined)}
              cancelLabel="Choose an existing contact"
            >
              <EnvelopeIcon
                aria-hidden="true"
                class="size-4 shrink-0 text-ink-muted"
              />
              <input
                id={emailInputId}
                aria-label={t('crm.email')}
                aria-invalid={invalidRecordField() === 'email' || undefined}
                aria-describedby={recordDescribedBy('email')}
                placeholder={t('crm.email')}
                type="email"
                autocomplete="off"
                spellcheck={false}
                data-1p-ignore
                class="ph-no-capture w-full min-w-0 bg-transparent text-ink outline-none placeholder:text-ink-placeholder"
                value={draft().email}
                disabled={pending()}
                onInput={(event) =>
                  changeChoice({
                    ...draft(),
                    email: event.currentTarget.value,
                  })
                }
              />
            </NewRecordFields>
            <CompanySelect
              id={companySelectId}
              companies={companyOptions()}
              search={companySearch}
              value={companyOptions().find(
                (company) => company.id === draft().companyId
              )}
              onChange={(company) => {
                setPickedCompany(company);
                changeChoice({ ...draft(), companyId: company.id });
              }}
              loading={companies?.query.isLoading ?? false}
              disabled={pending()}
              mount={dialog()}
              aria-invalid={invalidRecordField() === 'company'}
              aria-describedby={recordDescribedBy('company')}
            />
            <Show when={!draft().companyId && suggestedCompany()} keyed>
              {(suggestion) => {
                let suggestionText: HTMLSpanElement | undefined;
                return (
                  <Button
                    type="button"
                    variant="ghost"
                    size="sm"
                    class="max-w-full self-start"
                    tooltip={{
                      content: `Use suggested company: ${suggestion.name}`,
                      measureTarget: () => suggestionText,
                    }}
                    disabled={pending()}
                    onClick={() => {
                      changeChoice({ ...draft(), companyId: suggestion.id });
                      focusReplacement(focusFirstField, () =>
                        document.getElementById(companySelectId)?.focus()
                      );
                    }}
                  >
                    <span ref={suggestionText} class="truncate">
                      Use suggested company: {suggestion.name}
                    </span>
                  </Button>
                );
              }}
            </Show>
          </>
        )}
      </Match>
    </Switch>
  );

  const cell = (column: () => DatabaseViewColumn) => (
    <GridCell
      column={column()}
      rowCells={values()}
      value={values()[column().id] ?? null}
      emptyLabel="Empty"
      canEdit={!pending()}
      renderTextEditor={props.renderTextEditor}
      renderTextValue={props.renderTextValue}
      renderLinkValue={props.renderLinkValue}
      renderMentionPicker={props.renderMentionPicker}
      renderMentionValue={props.renderMentionValue}
      popupMount={dialog()}
      onReady={(control) => {
        if (control) cellControls.set(column().id, control);
        else cellControls.delete(column().id);
      }}
      onMention={(mention) => write(column().id, mention.id)}
      onWrite={(value) => write(column().id, value)}
      onAddOption={(label, value) => {
        setNewOption(label);
        return write(column().id, value ?? label);
      }}
    />
  );

  return (
    <Dialog
      open
      class="sm:w-140"
      onOpenChange={(open) => !open && close()}
      contentRef={(element) => {
        setDialog(element);
        attachHotkeys(element);
      }}
      onEscapeKeyDown={(event) => {
        // Escape in a field's editor cancels that edit, not the whole form.
        if (
          event.target instanceof HTMLElement &&
          fieldList?.contains(event.target) &&
          event.target.closest('input, textarea, [contenteditable="true"]')
        )
          event.preventDefault();
      }}
    >
      <Panel hideBorder class="bg-transparent rounded-[inherit] *:max-h-[80vh]">
        <Panel.Body>
          <form
            class="h-full min-h-0"
            aria-label={submitLabel}
            noValidate
            onSubmit={(event) => {
              event.preventDefault();
              fireAndForget(submit(), 'crm');
            }}
          >
            {/* In the dialog's depth-0 Panel: nested layers measure from a split's depth. */}
            <EntityComposer.Root depth={1} class="gap-0 p-0">
              <EntityComposer.Header class="border-b border-edge-muted/60 px-5 py-3">
                <Dialog.Title class="flex min-w-0 flex-1 items-center gap-2 text-sm font-semibold">
                  {submitLabel}
                  <span class="flex min-w-0 items-center gap-1 rounded-md bg-hover px-1.5 py-0.5 text-xs font-medium text-ink-muted">
                    <TableIcon class="size-3.5 shrink-0" />
                    <span class="truncate">{props.pipeline.name}</span>
                  </span>
                </Dialog.Title>
                <Dialog.CloseButton
                  tabIndex={-1}
                  aria-label="Close"
                  class={buttonClasses({ size: 'icon-md' })}
                  disabled={pending()}
                >
                  <XIcon class="size-4 shrink-0 touch:size-6" />
                </Dialog.CloseButton>
              </EntityComposer.Header>
              <EntityComposer.Main class="gap-5 overflow-y-auto px-5 py-5">
                <StackedField id={recordFieldId} column={title()}>
                  <div
                    data-invalid={recordBoxInvalid() || undefined}
                    class={`${FIELD_BOX} flex min-h-9 flex-col justify-center gap-2 px-2.5 py-1.5 [&_input]:text-[13px] [&_input]:font-normal [&_svg]:size-4 [&>label]:border-t [&>label]:border-edge-muted/60 [&>label]:pt-2`}
                  >
                    {recordPicker()}
                  </div>
                  <Show when={recordMessage()}>
                    {(message) => (
                      <FieldMessage id={recordMessageId} text={message()} />
                    )}
                  </Show>
                </StackedField>
                <div ref={fieldList} class="flex flex-col gap-5">
                  <Key each={fields()} by="id">
                    {(column) => (
                      <StackedField
                        id={columnFieldId(column().id)}
                        column={column()}
                        required={required().some(
                          (field) => field.id === column().id
                        )}
                        message={fieldMessage(column().id)}
                        describedBy={
                          fieldMissing(column().id) ? rowMessageId : undefined
                        }
                      >
                        <div
                          data-invalid={
                            !!fieldMessage(column().id) ||
                            fieldMissing(column().id) ||
                            undefined
                          }
                          class={FIELD_BOX}
                        >
                          {cell(column)}
                        </div>
                      </StackedField>
                    )}
                  </Key>
                </div>
                <Show
                  when={props.requirementsLoading && !props.requirementsError}
                >
                  <Skeleton.Root
                    label="Loading stage requirements"
                    class="flex flex-col gap-2"
                  >
                    <Skeleton.Line size="xs" width={96} />
                    <Skeleton.Box radius="full" class="h-8 w-full" />
                  </Skeleton.Root>
                </Show>
              </EntityComposer.Main>
              {/* Outside the scrolling fields, so it shows wherever they are scrolled. */}
              <Show when={props.requirementsError}>
                <p role="status" class="px-5 py-3 text-sm text-ink-muted">
                  Could not load stage requirements. Reopen this form to retry.
                </p>
              </Show>
              <Show when={rowMessage()}>
                {(message) => (
                  <p
                    id={rowMessageId}
                    role="alert"
                    class="px-5 py-3 text-sm text-failure"
                  >
                    {message()}
                  </p>
                )}
              </Show>
              <EntityComposer.Footer class="items-center justify-end border-t border-edge-muted/60 px-5 py-3">
                <Button
                  variant="secondary"
                  class="gap-3 not-touch:h-[33.75px] not-touch:px-[15px]"
                  disabled={pending()}
                  onClick={close}
                >
                  Cancel
                  <Hotkey shortcut="escape" theme="subtle" />
                </Button>
                <EntityComposer.Submit
                  type="submit"
                  hasContent={!!choice()}
                  disabled={
                    !choice() ||
                    pending() ||
                    !!domainHint() ||
                    props.requirementsLoading ||
                    props.requirementsError
                  }
                >
                  {pending() ? 'Adding…' : submitLabel}
                </EntityComposer.Submit>
              </EntityComposer.Footer>
            </EntityComposer.Root>
          </form>
        </Panel.Body>
      </Panel>
    </Dialog>
  );
}

const FIELD_BOX =
  'rounded-lg border border-edge-frame bg-control transition-[border-color,box-shadow] duration-120 focus-within:border-ink/40 focus-within:ring-2 focus-within:ring-ink/10 data-invalid:border-failure data-invalid:ring-2 data-invalid:ring-failure/20 motion-reduce:transition-none [&_[data-cell-display]]:hover:bg-transparent [&_[data-cell-display]]:focus-visible:ring-0 [&_[data-cell-text-editor]]:border-0 [&_[data-cell-text-editor]]:bg-transparent [&_[data-cell-text-editor]]:ring-0';

/** What is wrong with a field, under it. */
function FieldMessage(props: { id: string; text: string }) {
  return (
    <p id={props.id} role="alert" class="text-xs text-failure">
      {props.text}
    </p>
  );
}

/**
 * A field with its label stacked above the input, and what is wrong with it
 * below. The group carries the message for controls that can't take it.
 */
function StackedField(props: {
  id: string;
  column: DatabaseViewColumn | undefined;
  required?: boolean;
  message?: string;
  /** A message about the field shown elsewhere, when it has none of its own. */
  describedBy?: string;
  children: JSX.Element;
}) {
  const labelId = `${props.id}-label`;
  const messageId = `${props.id}-message`;
  return (
    <div
      id={props.id}
      role="group"
      aria-labelledby={props.column ? labelId : undefined}
      aria-describedby={props.message ? messageId : props.describedBy}
      class="flex min-w-0 flex-col gap-1.5"
    >
      <Show when={props.column}>
        {(column) => (
          <div
            id={labelId}
            class="flex min-w-0 items-center gap-1.5 text-xs font-medium text-ink-muted"
          >
            <PropertyIcon
              type={column().dataType}
              relation={!!column().relation}
              entityType={column().specificEntityType}
            />
            <span class="truncate">{column().name}</span>
            <Show when={props.required}>
              <span class="text-accent">Required</span>
            </Show>
          </div>
        )}
      </Show>
      {props.children}
      <Show when={props.message}>
        {(message) => <FieldMessage id={messageId} text={message()} />}
      </Show>
    </div>
  );
}

/** A record being added with the row: its name as the title, then its identifying field. */
function NewRecordFields(props: {
  nameId: string;
  /** The message the name is refused with, when it is. */
  nameDescribedBy?: string;
  name: string;
  namePlaceholder: string;
  disabled: boolean;
  cancelLabel: string;
  onName: (name: string) => void;
  onCancel: () => void;
  children: JSX.Element;
}) {
  return (
    <>
      <div class="flex min-w-0 items-center gap-2">
        <input
          ref={(element) => queueMicrotask(() => element.focus())}
          id={props.nameId}
          aria-label={props.namePlaceholder}
          aria-invalid={!!props.nameDescribedBy || undefined}
          aria-describedby={props.nameDescribedBy}
          placeholder={props.namePlaceholder}
          autocomplete="off"
          data-1p-ignore
          class="ph-no-capture w-full min-w-0 bg-transparent text-xl/7 font-medium outline-none placeholder:text-ink-placeholder"
          value={props.name}
          disabled={props.disabled}
          onInput={(event) => props.onName(event.currentTarget.value)}
        />
        <Button
          variant="ghost"
          size="xs"
          class="shrink-0"
          disabled={props.disabled}
          onClick={props.onCancel}
        >
          {props.cancelLabel}
        </Button>
      </div>
      <label class="flex min-w-0 items-center gap-2 text-sm">
        {props.children}
      </label>
    </>
  );
}
