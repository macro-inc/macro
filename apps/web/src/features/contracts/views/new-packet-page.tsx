import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { fileDrop } from '@core/directive/fileDrop';
import { fireAndForget } from '@core/util/fireAndForget';
import ArrowRightIcon from '@icon/system/regular/arrow-right.svg';
import CaretDownIcon from '@icon/system/regular/caret-down.svg';
import FileArrowUpIcon from '@icon/system/regular/file-arrow-up.svg';
import PlusIcon from '@icon/system/regular/plus.svg';
import UploadIcon from '@icon/system/regular/upload-simple.svg';
import UserIcon from '@icon/system/regular/user.svg';
import XIcon from '@icon/system/regular/x.svg';
import {
  Badge,
  Button,
  Dropdown,
  Input,
  inputOutlineFocusClasses,
  Tabs,
} from '@ui';
import { cn } from '@ui/utils/classname';
import {
  createSignal,
  createUniqueId,
  For,
  type JSX,
  onCleanup,
  Show,
} from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { match } from 'ts-pattern';
import { v7 as uuidv7 } from 'uuid';
import { toneVars } from '../components/tone';
import {
  type DocumentOrigin,
  type DocumentSource,
  useContractsContext,
} from '../context/contracts-context';
import type {
  Packet,
  PacketDocument,
  RecipientRole,
  SigningOrder,
} from '../core/packet';
import {
  createPacketDraft,
  type DraftProblem,
} from '../primitives/packet-draft';
import { documentFailureText, failureText } from './shared/failure-text';

// A directive is used only from JSX; this keeps the import.
false && fileDrop;

const EXPIRATION_CHOICES = [7, 14, 30, 60, 90];
const REMINDER_CHOICES = [1, 3, 7];
const SIGNER_TONES = ['blue', 'orange', 'violet', 'teal', 'pink'] as const;

function problemText(problem: DraftProblem): string {
  return match(problem)
    .with('title', () => t('contracts.problemTitle'))
    .with('documents', () => t('contracts.problemDocuments'))
    .with('database', () => t('contracts.problemDatabase'))
    .with('recipient_details', () => t('contracts.problemRecipientDetails'))
    .with('signers', () => t('contracts.problemSigners'))
    .exhaustive();
}

function roleLabel(role: RecipientRole): string {
  return role === 'signer'
    ? t('contracts.roleSigner')
    : t('contracts.roleCopy');
}

/** One step of the new-packet flow, as the header lists them. */
function Step(props: { position: number; label: string; current?: boolean }) {
  return (
    <li
      aria-current={props.current ? 'step' : undefined}
      class="flex items-center gap-2"
      classList={{
        'text-ink': !!props.current,
        'text-ink-extra-muted': !props.current,
      }}
    >
      <span
        class="flex size-5 shrink-0 items-center justify-center rounded-full text-xs tabular-nums"
        classList={{
          'bg-ink font-semibold text-surface': !!props.current,
          'border border-edge': !props.current,
        }}
      >
        {props.position}
      </span>
      {props.label}
    </li>
  );
}

function StepRule() {
  return <li aria-hidden="true" class="h-px w-5 shrink-0 bg-edge" />;
}

/** A titled part of the form; `aside` sits across from the title. */
function Section(props: {
  title: string;
  aside?: JSX.Element;
  children: JSX.Element;
}) {
  const titleId = createUniqueId();
  return (
    <section aria-labelledby={titleId} class="flex flex-col gap-3">
      <div class="flex min-h-7 flex-wrap items-center justify-between gap-x-3 gap-y-2">
        <h3 id={titleId} class="text-base font-semibold tracking-tight">
          {props.title}
        </h3>
        {props.aside}
      </div>
      {props.children}
    </section>
  );
}

/** What a settings row's menu button shows: its name, then its value. */
function SettingValue(props: { label: string; children: JSX.Element }) {
  return (
    <>
      <span class="w-24 shrink-0 text-left font-normal text-ink-extra-muted">
        {props.label}
      </span>
      <span class="flex min-w-0 flex-1 items-center gap-2 text-left font-normal">
        {props.children}
      </span>
      <CaretDownIcon class="size-3 shrink-0 text-ink-extra-muted" />
    </>
  );
}

/**
 * Step one of a new packet, as a page: its documents, who signs and in what
 * order, and where it lives. Creating the draft moves on to placing fields.
 * Leaving the page any other way forgets what was imported for it.
 */
export function NewPacketPage(props: {
  /** The database the packet starts in. */
  databaseId: string;
  onClose: () => void;
  onCreated: (packet: Packet) => void;
  /** Offered beside Upload PDF where the host has documents to choose from. */
  documentSource?: DocumentSource;
}) {
  const context = useContractsContext();
  const draft = createPacketDraft({
    databaseId: props.databaseId,
    // Recipients are stored with the packet under the ids they get here.
    newId: uuidv7,
  });
  // Imports can overlap (several files, a picker and an upload at once);
  // the page is importing while any of them is still running.
  const [imports, setImports] = createSignal(0);
  const importing = () => imports() > 0;
  const [creating, setCreating] = createSignal(false);
  const [dropping, setDropping] = createSignal(false);
  // Place fields was pressed: what still stops it is said beside it.
  const [attempted, setAttempted] = createSignal(false);
  const noticeId = createUniqueId();
  let fileInput!: HTMLInputElement;
  let closed = false;
  // The packet was created from these documents; it keeps them.
  let kept = false;
  onCleanup(() => {
    closed = true;
    // A packet still being created may yet take them. If it does not, the
    // server forgets documents no packet took.
    if (kept || creating()) return;
    for (const document of draft.state.documents) {
      fireAndForget(context.discardDocument(document.id), 'contracts.discard');
    }
  });

  /** Store one file as a document of the packet, or say why it cannot be. */
  async function addFile(file: File, origin: DocumentOrigin) {
    const imported = await context.importDocument(file, origin);
    if (imported.isOk() && closed) {
      // The page was left while this file was being stored: nothing will
      // use it, so it is not kept.
      await context.discardDocument(imported.value.id);
      return;
    }
    if (imported.isOk()) {
      draft.addDocument(imported.value);
      return;
    }
    toast.failure(documentFailureText(imported.error, file.name));
  }

  async function addFiles(files: ArrayLike<File> | null | undefined) {
    if (!files) return;
    setImports((count) => count + 1);
    for (const file of Array.from(files)) {
      await addFile(file, { source: 'upload' });
    }
    setImports((count) => count - 1);
    fileInput.value = '';
  }

  /** A document chosen from where the sender already keeps it. */
  async function addFromSource(
    file: File,
    convertedFrom?: PacketDocument['convertedFrom']
  ) {
    setImports((count) => count + 1);
    await addFile(file, { source: 'drive', convertedFrom });
    setImports((count) => count - 1);
  }

  /** A document taken out of the packet is not kept in storage. */
  function removeDocument(documentId: string) {
    draft.removeDocument(documentId);
    fireAndForget(context.discardDocument(documentId), 'contracts.discard');
  }

  /** What stops the draft from being created, if anything. */
  const blocker = (): string | undefined => {
    const problem = draft.problem();
    if (problem) return problemText(problem);
    return importing() ? t('contracts.waitForUploads') : undefined;
  };

  async function create(event: SubmitEvent) {
    event.preventDefault();
    if (creating()) return;
    setAttempted(true);
    if (blocker()) return;

    setCreating(true);
    const result = await context.createDraft(draft.toInput(context.viewer()));
    setCreating(false);
    if (result.isErr()) {
      toast.failure(failureText(result.error));
      return;
    }
    // Left while the packet was being created: it stays a draft in the list.
    if (closed) return;
    kept = true;
    props.onCreated(result.value);
  }

  const signingRecipients = () =>
    draft.state.recipients.filter((recipient) => recipient.role === 'signer');
  /** Signers take a hue in signing order; copy recipients stay neutral. */
  const toneOf = (recipientId: string) => {
    const index = signingRecipients().findIndex(
      (recipient) => recipient.id === recipientId
    );
    return index === -1 ? 'neutral' : SIGNER_TONES[index % SIGNER_TONES.length];
  };
  /** Signers who will be asked to sign: rows left empty are not counted. */
  const signerCount = () =>
    draft.filledSigners().length + (draft.state.includeSelf ? 1 : 0);
  const pageCount = () =>
    draft.state.documents.reduce(
      (pages, document) => pages + document.pageCount,
      0
    );
  const hasRecipients = () =>
    draft.state.recipients.length > 0 || draft.state.includeSelf;
  const databaseLabel = () => {
    const chosen = context
      .databases()
      .filter((database) => draft.state.databaseIds.includes(database.id));
    return chosen.length === 1
      ? chosen[0].name
      : t('contracts.databaseCount', { count: chosen.length });
  };
  const signingOrders = (): { value: SigningOrder; label: string }[] => [
    { value: 'sequential', label: t('contracts.signInOrder') },
    { value: 'parallel', label: t('contracts.signAllAtOnce') },
  ];

  return (
    <section
      aria-label={t('contracts.newPacket')}
      class="flex h-full min-h-0 flex-col"
      // A file dropped anywhere on the page is added, never opened by the
      // browser in place of the app.
      use:fileDrop={{
        disabled: creating(),
        multiple: true,
        onDragStart: () => setDropping(true),
        onDragEnd: () => setDropping(false),
        onDrop: (files) =>
          fireAndForget(addFiles(files), 'contracts.import-document'),
      }}
    >
      <form
        class="flex min-h-0 flex-1 flex-col"
        onSubmit={(event) =>
          fireAndForget(create(event), 'contracts.create-draft')
        }
      >
        <header class="flex min-h-12 shrink-0 flex-wrap items-center gap-x-2 gap-y-1 border-b border-edge-muted px-3 py-2">
          <h2 class="text-sm font-semibold tracking-tight">
            {t('contracts.newPacket')}
          </h2>
          <div class="flex-1" />
          <ol class="flex items-center gap-2.5 text-sm font-medium">
            <Step position={1} label={t('contracts.stepSetUp')} current />
            <StepRule />
            <Step position={2} label={t('contracts.placeFields')} />
            <StepRule />
            <Step position={3} label={t('contracts.reviewAndSend')} />
          </ol>
          <div class="flex-1" />
          <Show when={attempted() ? blocker() : undefined}>
            {(reason) => (
              <span role="alert" class="text-sm text-failure-ink">
                {reason()}
              </span>
            )}
          </Show>
          <Button
            variant="ghost"
            size="md"
            disabled={creating()}
            onClick={() => props.onClose()}
          >
            {t('contracts.cancel')}
          </Button>
          <Button
            type="submit"
            variant="primary"
            size="md"
            loading={creating()}
            aria-describedby={noticeId}
          >
            {t('contracts.placeFields')}
            <ArrowRightIcon class="size-3.5" />
          </Button>
        </header>

        {/* Nothing in the packet changes while it is being created. */}
        <fieldset disabled={creating()} class="contents">
          <div class="@container min-h-0 flex-1 overflow-auto">
            <div class="flex min-h-full flex-col @4xl:flex-row">
              <div class="flex min-w-0 flex-1 justify-center px-8 py-12">
                <div class="flex w-full max-w-180 flex-col gap-10">
                  <div class="flex flex-col gap-1.5">
                    <Input
                      variant="bare"
                      size="xl"
                      class={cn(
                        '-mx-4 w-[calc(100%+2rem)] text-3xl font-semibold tracking-tight',
                        inputOutlineFocusClasses
                      )}
                      aria-label={t('contracts.packetTitle')}
                      placeholder={t('contracts.untitledPacket')}
                      autocomplete="off"
                      value={draft.state.title}
                      onInput={(event) =>
                        draft.setTitle(event.currentTarget.value)
                      }
                    />
                    <Show when={draft.state.documents.length > 0}>
                      <ul class="flex flex-wrap gap-x-2 text-sm text-ink-extra-muted [&>li+li]:before:mr-2 [&>li+li]:before:content-['·']">
                        <li>
                          {t('contracts.documentCount', {
                            count: draft.state.documents.length,
                          })}
                        </li>
                        <li>
                          {t('contracts.pageCount', { count: pageCount() })}
                        </li>
                        <li>
                          {t('contracts.signerCount', { count: signerCount() })}
                        </li>
                      </ul>
                    </Show>
                  </div>

                  <Section
                    title={t('contracts.documents')}
                    aside={
                      <Show when={draft.state.documents.length > 1}>
                        <span class="text-sm text-ink-extra-muted">
                          {t('contracts.documentsHint')}
                        </span>
                      </Show>
                    }
                  >
                    <input
                      ref={fileInput}
                      type="file"
                      accept="application/pdf"
                      multiple
                      class="hidden"
                      aria-hidden="true"
                      tabIndex={-1}
                      onChange={(event) =>
                        fireAndForget(
                          addFiles(event.currentTarget.files),
                          'contracts.import-document'
                        )
                      }
                    />
                    <Show when={draft.state.documents.length > 0}>
                      <ul class="overflow-hidden rounded-xl border border-edge-muted">
                        <For each={draft.state.documents}>
                          {(document) => (
                            <li class="flex min-h-13 items-center gap-3 border-b border-edge-muted/60 pr-2 pl-3 last:border-b-0">
                              <span class="rounded-sm bg-failure-bg px-1 font-mono text-xxs font-medium text-failure-ink">
                                PDF
                              </span>
                              <span class="min-w-0 flex-1 truncate">
                                {document.name}
                              </span>
                              <span class="shrink-0 text-sm text-ink-extra-muted">
                                {t('contracts.pageCount', {
                                  count: document.pageCount,
                                })}
                              </span>
                              <Button
                                variant="ghost"
                                size="icon-sm"
                                aria-label={t('contracts.removeDocument', {
                                  name: document.name,
                                })}
                                onClick={() => removeDocument(document.id)}
                              >
                                <XIcon class="size-3.5" />
                              </Button>
                            </li>
                          )}
                        </For>
                      </ul>
                    </Show>
                    {/* One element in both states, so a picker open while the
                      first document lands stays mounted. */}
                    <div
                      data-dropping={dropping() ? '' : undefined}
                      class={cn(
                        'flex rounded-xl border border-dashed border-edge transition-colors duration-120 motion-reduce:transition-none',
                        draft.state.documents.length === 0
                          ? 'min-h-52 flex-col items-center justify-center gap-4 p-6 text-center'
                          : 'min-h-12 flex-wrap items-center gap-2 py-2 pr-2 pl-3.5',
                        dropping() && 'border-ink-muted bg-ink/5'
                      )}
                    >
                      <Show
                        when={draft.state.documents.length === 0}
                        fallback={
                          <span class="min-w-40 flex-1 text-sm text-ink-extra-muted">
                            {t('contracts.dropToAdd')}
                          </span>
                        }
                      >
                        <div class="flex flex-col items-center gap-1.5">
                          <FileArrowUpIcon class="size-7 text-ink-muted" />
                          <p class="font-medium">{t('contracts.dropTitle')}</p>
                          <p class="text-sm text-ink-muted">
                            {t('contracts.dropBody')}
                          </p>
                        </div>
                      </Show>
                      <span class="flex flex-wrap items-center justify-center gap-1.5">
                        <Button
                          variant="secondary"
                          size="sm"
                          loading={importing()}
                          onClick={() => fileInput.click()}
                        >
                          <UploadIcon class="size-3.5" />
                          {t('contracts.uploadPdf')}
                        </Button>
                        <Show when={props.documentSource}>
                          {(source) => (
                            <Dynamic
                              component={source()}
                              disabled={importing()}
                              onFile={addFromSource}
                              onRejected={(
                                name: string,
                                reason: 'not_pdf' | 'unavailable'
                              ) =>
                                toast.failure(
                                  reason === 'not_pdf'
                                    ? t('contracts.onlyPdfNamed', { name })
                                    : t('contracts.documentUnreadableNamed', {
                                        name,
                                      })
                                )
                              }
                            />
                          )}
                        </Show>
                      </span>
                    </div>
                  </Section>

                  <Section
                    title={t('contracts.recipients')}
                    aside={
                      <Show when={signerCount() > 1}>
                        <Tabs
                          aria-label={t('contracts.signingOrder')}
                          size="sm"
                          options={signingOrders()}
                          value={draft.state.signingOrder}
                          onChange={draft.setSigningOrder}
                        />
                      </Show>
                    }
                  >
                    <Show when={hasRecipients()}>
                      <ul class="overflow-hidden rounded-xl border border-edge-muted">
                        <For each={draft.state.recipients}>
                          {(recipient, index) => (
                            <li
                              class="flex min-h-14 flex-wrap items-center gap-x-3 gap-y-1 border-b border-edge-muted/60 py-1.5 pr-2 pl-3 last:border-b-0"
                              style={toneVars(toneOf(recipient.id))}
                            >
                              <span class="flex size-5.5 shrink-0 items-center justify-center rounded-md bg-ink/5 text-xs font-medium tabular-nums text-ink-muted">
                                {recipient.role === 'signer'
                                  ? draft.state.recipients
                                      .slice(0, index() + 1)
                                      .filter((each) => each.role === 'signer')
                                      .length
                                  : t('contracts.copyAbbreviation')}
                              </span>
                              <span class="size-2.5 shrink-0 rounded-[3px] bg-(--tone)" />
                              <Input
                                variant="bare"
                                size="md"
                                class={cn(
                                  'min-w-32 flex-1',
                                  inputOutlineFocusClasses
                                )}
                                aria-label={t('contracts.recipientName')}
                                placeholder={t('contracts.recipientName')}
                                value={recipient.name}
                                onInput={(event) =>
                                  draft.updateRecipient(recipient.id, {
                                    name: event.currentTarget.value,
                                  })
                                }
                              />
                              <span
                                aria-hidden="true"
                                class="h-5 w-px shrink-0 bg-edge-muted"
                              />
                              <Input
                                variant="bare"
                                size="md"
                                type="email"
                                class={cn(
                                  'min-w-40 flex-[1.4]',
                                  inputOutlineFocusClasses
                                )}
                                aria-label={t('contracts.recipientEmail')}
                                placeholder={t(
                                  'contracts.recipientEmailPlaceholder'
                                )}
                                value={recipient.email}
                                onInput={(event) =>
                                  draft.updateRecipient(recipient.id, {
                                    email: event.currentTarget.value,
                                  })
                                }
                              />
                              <Dropdown>
                                <Dropdown.Trigger
                                  as={Button}
                                  variant="ghost"
                                  size="sm"
                                  aria-label={t('contracts.recipientRole')}
                                >
                                  {roleLabel(recipient.role)}
                                  <CaretDownIcon class="size-3" />
                                </Dropdown.Trigger>
                                <Dropdown.Content class="min-w-44">
                                  <Dropdown.Group>
                                    <Dropdown.RadioGroup
                                      value={recipient.role}
                                      onChange={(role) =>
                                        draft.updateRecipient(recipient.id, {
                                          role:
                                            role === 'copy' ? 'copy' : 'signer',
                                        })
                                      }
                                    >
                                      <Dropdown.RadioItem
                                        value="signer"
                                        closeOnSelect
                                      >
                                        {t('contracts.roleSigner')}
                                      </Dropdown.RadioItem>
                                      <Dropdown.RadioItem
                                        value="copy"
                                        closeOnSelect
                                      >
                                        {t('contracts.roleCopy')}
                                      </Dropdown.RadioItem>
                                    </Dropdown.RadioGroup>
                                  </Dropdown.Group>
                                </Dropdown.Content>
                              </Dropdown>
                              <Button
                                variant="ghost"
                                size="icon-sm"
                                aria-label={t('contracts.removeRecipient')}
                                onClick={() =>
                                  draft.removeRecipient(recipient.id)
                                }
                              >
                                <XIcon class="size-3.5" />
                              </Button>
                            </li>
                          )}
                        </For>
                        <Show when={draft.state.includeSelf}>
                          <li
                            class="flex min-h-14 items-center gap-3 pr-2 pl-3"
                            style={toneVars(
                              SIGNER_TONES[
                                signingRecipients().length % SIGNER_TONES.length
                              ]
                            )}
                          >
                            <span class="flex size-5.5 shrink-0 items-center justify-center rounded-md bg-ink/5 text-xs font-medium tabular-nums text-ink-muted">
                              {signerCount()}
                            </span>
                            <span class="size-2.5 shrink-0 rounded-[3px] bg-(--tone)" />
                            <span class="truncate font-medium">
                              {context.viewer().name}
                            </span>
                            <Badge size="xs">{t('contracts.youBadge')}</Badge>
                            <span class="min-w-0 flex-1 truncate text-sm text-ink-extra-muted">
                              {draft.state.signingOrder === 'sequential'
                                ? t('contracts.youSignLast')
                                : t('contracts.youSignInApp')}
                            </span>
                            <Button
                              variant="ghost"
                              size="icon-sm"
                              aria-label={t('contracts.removeYourself')}
                              onClick={() => draft.setIncludeSelf(false)}
                            >
                              <XIcon class="size-3.5" />
                            </Button>
                          </li>
                        </Show>
                      </ul>
                    </Show>
                    <div class="flex flex-wrap items-center gap-2">
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => draft.addRecipient()}
                      >
                        <PlusIcon class="size-3.5" />
                        {t('contracts.addRecipient')}
                      </Button>
                      <Show when={!draft.state.includeSelf}>
                        <Button
                          variant="secondary"
                          size="sm"
                          onClick={() => draft.setIncludeSelf(true)}
                        >
                          <UserIcon class="size-3.5" />
                          {t('contracts.addMyself')}
                        </Button>
                      </Show>
                    </div>
                    <Show when={signerCount() > 1}>
                      <p class="text-sm text-ink-extra-muted">
                        {draft.state.signingOrder === 'sequential'
                          ? t('contracts.sequentialHint')
                          : t('contracts.parallelHint')}
                      </p>
                    </Show>
                  </Section>
                </div>
              </div>

              <aside
                aria-label={t('contracts.packetSettings')}
                class="flex shrink-0 flex-col gap-4 border-t border-edge-muted px-5 py-6 @4xl:w-80 @4xl:border-t-0 @4xl:border-l @4xl:py-12"
              >
                <div class="flex flex-col gap-1">
                  <h3 class="px-3 pb-1 text-xs font-medium text-ink-extra-muted">
                    {t('contracts.packetSettings')}
                  </h3>

                  <Dropdown>
                    <Dropdown.Trigger
                      as={Button}
                      variant="ghost"
                      size="md"
                      fullWidth
                      class="gap-3"
                    >
                      <SettingValue label={t('contracts.settingDatabase')}>
                        <span class="truncate">{databaseLabel()}</span>
                      </SettingValue>
                    </Dropdown.Trigger>
                    <Dropdown.Content class="max-w-80 min-w-56">
                      <Dropdown.Group>
                        <For each={context.databases()}>
                          {(database) => (
                            <Dropdown.CheckboxItem
                              checked={draft.state.databaseIds.includes(
                                database.id
                              )}
                              onChange={() => draft.toggleDatabase(database.id)}
                            >
                              {database.name}
                            </Dropdown.CheckboxItem>
                          )}
                        </For>
                      </Dropdown.Group>
                    </Dropdown.Content>
                  </Dropdown>

                  <label class="flex min-h-8 items-center gap-3 pl-3">
                    <span class="w-24 shrink-0 text-sm text-ink-extra-muted">
                      {t('contracts.columnCompany')}
                    </span>
                    <Input
                      variant="bare"
                      size="md"
                      class={cn(
                        '-ml-3 min-w-0 flex-1',
                        inputOutlineFocusClasses
                      )}
                      placeholder={t('contracts.companyAdd')}
                      autocomplete="off"
                      value={draft.state.company}
                      onInput={(event) =>
                        draft.setCompany(event.currentTarget.value)
                      }
                    />
                  </label>

                  <Dropdown>
                    <Dropdown.Trigger
                      as={Button}
                      variant="ghost"
                      size="md"
                      fullWidth
                      class="gap-3"
                    >
                      <SettingValue label={t('contracts.settingExpires')}>
                        <span class="truncate">
                          {t('contracts.expiresAfterSending', {
                            count: draft.state.expirationDays,
                          })}
                        </span>
                      </SettingValue>
                    </Dropdown.Trigger>
                    <Dropdown.Content class="min-w-40">
                      <Dropdown.Group>
                        <Dropdown.RadioGroup
                          value={String(draft.state.expirationDays)}
                          onChange={(value) =>
                            draft.setExpirationDays(Number(value))
                          }
                        >
                          <For each={EXPIRATION_CHOICES}>
                            {(days) => (
                              <Dropdown.RadioItem
                                value={String(days)}
                                closeOnSelect
                              >
                                {t('contracts.days', { count: days })}
                              </Dropdown.RadioItem>
                            )}
                          </For>
                        </Dropdown.RadioGroup>
                      </Dropdown.Group>
                    </Dropdown.Content>
                  </Dropdown>

                  <Dropdown>
                    <Dropdown.Trigger
                      as={Button}
                      variant="ghost"
                      size="md"
                      fullWidth
                      class="gap-3"
                    >
                      <SettingValue label={t('contracts.settingReminders')}>
                        <span class="truncate">
                          {draft.state.reminderDays === null
                            ? t('contracts.remindersOff')
                            : t('contracts.reminderCadence', {
                                count: draft.state.reminderDays,
                              })}
                        </span>
                      </SettingValue>
                    </Dropdown.Trigger>
                    <Dropdown.Content class="min-w-44">
                      <Dropdown.Group>
                        <Dropdown.RadioGroup
                          value={String(draft.state.reminderDays ?? 'off')}
                          onChange={(value) =>
                            draft.setReminderDays(
                              value === 'off' ? null : Number(value)
                            )
                          }
                        >
                          <For each={REMINDER_CHOICES}>
                            {(days) => (
                              <Dropdown.RadioItem
                                value={String(days)}
                                closeOnSelect
                              >
                                {t('contracts.reminderCadence', {
                                  count: days,
                                })}
                              </Dropdown.RadioItem>
                            )}
                          </For>
                          <Dropdown.RadioItem value="off" closeOnSelect>
                            {t('contracts.remindersOff')}
                          </Dropdown.RadioItem>
                        </Dropdown.RadioGroup>
                      </Dropdown.Group>
                    </Dropdown.Content>
                  </Dropdown>
                </div>

                <p
                  id={noticeId}
                  class="border-t border-edge-muted px-3 pt-4 text-sm text-ink-extra-muted"
                >
                  <Show when={blocker()}>
                    {(reason) => (
                      <span class="text-ink-muted">{reason()} </span>
                    )}
                  </Show>
                  {t('contracts.setUpNotice')}
                </p>
              </aside>
            </div>
          </div>
        </fieldset>
      </form>
    </section>
  );
}
