import { modeForKind } from '@app/features/agents-view/core/agent-kind';
import { agentsRouteId } from '@app/features/agents-view/core/route';
import { createAgentRosterSource } from '@app/features/agents-view/queries/agent-roster-source';
import { createComposerModels } from '@app/features/agents-view/queries/composer-models';
import { buildAgentPrompt } from '@app/features/agents-view/queries/composer-prompt';
import { createConversationDefaults } from '@app/features/agents-view/queries/conversation-defaults';
import { startPendingSession } from '@app/features/block-agent/context/pending-session';
import { createDocumentWithTags } from '@app/features/block-md/queries/create-document-with-tags';
import { createDocumentComposerTags } from '@app/features/block-md/util/documentComposerProperties';
import { createTaskWithProperties } from '@app/features/block-md/util/taskComposerProperties';
import { useDefaultTimeZone } from '@app/features/calendar-time-zone/calendar-time-zone';
import { calendarViewContent } from '@app/features/calendar-view/calendar-navigation';
import { createEmailComposeContext } from '@app/features/email-compose/compose-adapter';
import type {
  DraftClientHandles,
  DraftSaveResult,
} from '@app/features/email-compose/context/compose-capabilities';
import { plainTextToHtml } from '@app/features/email-compose/core/plain-text-to-html';
import { prepareEmailBody } from '@app/features/email-compose/primitives/prepare-email-body';
import { parsePropertyDraft } from '@app/features/property/utils/parse-property-draft';
import { t } from '@app/lib/i18n';
import type {
  ReferredFrom,
  SplitContent,
} from '@components/app/split-layout/layoutManager';
import type { PromptSubmitSurface } from '@core/agent-session/prompt-telemetry';
import {
  isChannelRef,
  resolveSelection,
  selectionChannel,
} from '@core/component/AI/constant/model-channels';
import { useChatInputContext } from '@core/component/AI/context';
import type { ItemMention } from '@core/component/LexicalMarkdown/plugins';
import { toast } from '@core/component/Toast/Toast';
import { useSettingsState } from '@core/constant/SettingsState';
import { useChannelDirectory } from '@core/context/channels';
import { useQuickAccess } from '@core/context/quickAccess';
import { useAddInboxFlow } from '@core/email-link';
import { recipientEntityMapper } from '@core/user/combinedRecipient';
import { encodeBase64UrlUtf8 } from '@core/util/base64';
import {
  assertQueryAccount,
  captureQueryAccount,
} from '@queries/auth/account-scope';
import { useVisibleCalendarsQuery } from '@queries/calendar/calendars';
import { useCreateCalendarEventMutation } from '@queries/calendar/mutations';
import {
  isMessageDestinationChannel,
  toChannelListItem,
} from '@queries/channel/directory-core';
import {
  useGetOrCreateDirectMessageMutation,
  useGetOrCreatePrivateChannelMutation,
} from '@queries/channel/get-or-create-dm';
import {
  useCombinedRecipientSource,
  useEmailRecipientSource,
} from '@queries/contacts/recipient-source';
import { useUpsertToHistoryMutation } from '@queries/history/history';
import { useSendMessageMutation } from '@queries/messages/mutations';
import type { LexicalEditor } from 'lexical';
import { type Accessor, createMemo, createSignal } from 'solid-js';
import { match } from 'ts-pattern';
import { v7 as uuidv7 } from 'uuid';
import { MACRO_PERSONA_ID, type RosterAgent } from '../agents-view/core/roster';
import { singleLineTitle } from '../calendar/components/composer/event-form-model';
import {
  exportCalendarDescription,
  sanitizeCalendarDescription,
} from '../calendar/utils/calendar-description';
import { authoredMentions } from '../channel/Input/message-payload';
import { createGlobalSearchOpener } from '../next-soup/open-search';
import { getViewPreset } from '../next-soup/sidebar/soup-filter-presets';
import { createTagOptions } from '../next-soup/soup-view/filters-bar/tag-filter-state';
import type { InputCapabilities } from './context/capabilities';
import type { InputFields, Intent, Submission } from './core/input';
import { type Recipient, resolveRecipients } from './core/recipients';
import {
  type SearchDraftText,
  searchDraftText,
  searchNeedsWord,
} from './core/search';
import { draftEventProblem, draftEventSchedule } from './event-schedule';
import { useInputPeople } from './queries/input-people';
import { createTaskFieldSource } from './queries/task-field-source';

/** Production adapters reuse each destination's mutation and permission boundary. */
export function createInputActions(
  fields: Accessor<InputFields>,
  userId: string,
  host: {
    navigate: (content: SplitContent) => void;
    intent: Accessor<Intent | undefined>;
    onNoteTagsChange?: (value: string) => void;
    submitSurface?: PromptSubmitSurface;
    referredFrom?: ReferredFrom;
    /** The person's calendar zone; the account's setting when omitted. */
    eventTimeZone?: Accessor<string>;
  }
) {
  const { openSettings } = useSettingsState();
  const openSearch = createGlobalSearchOpener(
    host.referredFrom ?? 'kommand-menu'
  );
  const chat = useChatInputContext();
  const roster = createAgentRosterSource();
  const conversationDefaults = createConversationDefaults();
  /** The saved chat default, while it can start; a draft with no pick uses it. */
  const chatDefault = () => {
    const saved = conversationDefaults.defaults().chat;
    const agent = roster
      .roster()
      .find((option) => option.id === saved?.agentId);
    if (!saved || !agent || agent.unavailableReason) return;
    return { agent, model: saved.model };
  };
  const selectedAgent = () =>
    fields().botId
      ? roster.roster().find((agent) => agent.id === fields().botId)
      : (chatDefault()?.agent ??
        roster.roster().find((agent) => agent.id === MACRO_PERSONA_ID));
  const catalog = createComposerModels(selectedAgent);
  const email = createEmailComposeContext();
  const startGoogleConnection = useAddInboxFlow();
  const [connectingGoogle, setConnectingGoogle] = createSignal(false);
  const calendarsQuery = useVisibleCalendarsQuery();
  const createEvent = useCreateCalendarEventMutation();
  // A drafted event keeps time in the person's own zone, as the composer's
  // new events do.
  const eventTimeZone = host.eventTimeZone ?? useDefaultTimeZone();
  const dm = useGetOrCreateDirectMessageMutation();
  const group = useGetOrCreatePrivateChannelMutation();
  const sendMessage = useSendMessageMutation();
  const history = useUpsertToHistoryMutation();
  const directory = useChannelDirectory();
  const messageChannels = createMemo(() =>
    directory
      .channels()
      .filter(isMessageDestinationChannel)
      .map((channel) =>
        recipientEntityMapper('channel')(toChannelListItem(channel))
      )
  );
  const destinations = createMemo(() =>
    messageChannels().map(
      (channel): Recipient => ({
        id: channel.id,
        label: channel.data.name ?? 'Channel',
        kind: 'channel',
      })
    )
  );
  const people = useInputPeople(fields, host.intent, destinations);
  const person = people.lookup;
  const searchableChannels = useQuickAccess().useList('channel', 'dm');
  const tagOptions = createTagOptions();
  const searchChannels = (): Recipient[] =>
    searchableChannels.items().map((channel) => ({
      id: channel.id,
      label: channel.data.name,
      kind: 'channel',
    }));
  const taskFields = createTaskFieldSource(
    userId,
    fields,
    () => host.intent() === 'task'
  );
  const noteTags = createDocumentComposerTags(
    {},
    {
      values: () => parsePropertyDraft(fields().noteTags),
      onChange: (values) => host.onNoteTagsChange?.(JSON.stringify(values)),
    }
  );
  const calendars = () =>
    calendarsQuery.isSuccess
      ? calendarsQuery.data.filter((c) => c.isWritable)
      : [];
  const selectedCalendar = (f: InputFields) =>
    calendars().find((c) => c.id === f.calendarId) ??
    (!f.calendarId
      ? (calendars().find((c) => c.isPrimary) ?? calendars()[0])
      : undefined);
  const selectedInbox = (f: InputFields) =>
    email.accounts
      .inboxes()
      .find((a) => a.id === (f.inboxId || email.accounts.primaryId())) ??
    (!f.inboxId ? email.accounts.inboxes()[0] : undefined);
  const search = (f: InputFields): SearchDraftText =>
    searchDraftText(f, {
      people: person,
      channels: searchChannels(),
      inboxes: email.accounts.inboxes(),
      names: {
        userId,
        tag: (id) => tagOptions.optionsById().get(id)?.label,
        channel: (id) =>
          searchChannels().find((channel) => channel.id === id)?.label,
        inbox: (id) =>
          email.accounts.inboxes().find((inbox) => inbox.id === id)
            ?.email_address,
      },
    });
  const connectGoogle = async () => {
    if (connectingGoogle()) return;
    setConnectingGoogle(true);
    try {
      await startGoogleConnection({
        scopes: 'gmail_and_calendar',
        emailAddress: selectedInbox(fields())?.email_address,
      });
    } catch {
      toast.failure('Could not connect Google. Please try again.');
    } finally {
      setConnectingGoogle(false);
    }
  };
  const recipients = (f: Pick<InputFields, 'recipients'>, message = false) =>
    resolveRecipients(
      f.recipients,
      message ? people.destinations : person,
      !message,
      !message
    );
  /** The default's model choice, unless a complete catalog no longer offers it. */
  const defaultChoice = () => {
    const model = fields().botId ? undefined : chatDefault()?.model;
    if (!model) return;
    const resolved = resolveSelection(model, catalog.models());
    const retired =
      catalog.available() &&
      !catalog.models().some((option) => option.id === resolved);
    return retired ? undefined : model;
  };
  /** What the draft starts on: its own pick, else the default; a channel as picked. */
  const choice = () => fields().model || defaultChoice() || undefined;
  // The session starts on a channel's newest model.
  const model = () =>
    resolveSelection(choice(), catalog.models()) ??
    catalog.currentModel() ??
    '';
  /** The channel the sent model came from, only when it resolved to one. */
  const sentChannel = () =>
    resolveSelection(choice(), catalog.models())
      ? selectionChannel(choice())
      : undefined;
  const attachmentCount = () => chat.attachments.attached().length;
  const validateEmailDraft: InputCapabilities['validateEmailDraft'] = (
    input
  ) => {
    if (input.intent !== 'email') return 'Choose Email';
    if (attachmentCount())
      return 'Attached context is supported for AI. Remove it or choose AI.';
    if (!selectedInbox(input.fields))
      return 'Connect or choose an email account';
    const unresolved = [
      ...recipients(input.fields).unresolved,
      ...resolveRecipients(input.fields.cc, person, true, true).unresolved,
      ...resolveRecipients(input.fields.bcc, person, true, true).unresolved,
    ];
    if (unresolved.length)
      return `Choose a specific recipient for ${unresolved.join(', ')}`;
  };
  // The event draft speaks the interface language, so it checks its own title
  // and times rather than leaving them to the shared English checks.
  const validateCalendar = (fields: InputFields) => {
    const problem = draftEventProblem(fields, eventTimeZone());
    if (problem) return problem;
    if (!selectedCalendar(fields)) return t('calendar.draftChooseCalendar');
    if (resolveRecipients(fields.guests, person, true).unresolved.length)
      return t('calendar.draftGuestAddress');
  };
  const validateMessage = (fields: InputFields) => {
    const resolved = recipients(fields, true);
    if (resolved.unresolved.length)
      return `Choose a specific recipient for ${resolved.unresolved.join(', ')}`;
    if (!resolved.recipients.length) return 'Choose at least one recipient';
    if (
      resolved.recipients.some((p) => p.kind === 'channel') &&
      resolved.recipients.length !== 1
    )
      return 'Choose one channel, or a group of people';
  };
  const validate: InputCapabilities['validate'] = (input) => {
    if (input.intent === 'search') {
      const draft = search(input.fields);
      if (draft.unresolved.length)
        return `Choose a specific person or channel for ${draft.unresolved.join(', ')}`;
      if (searchNeedsWord(draft.text, draft.bindings))
        return 'Add search text to search by sender or speaker.';
    }
    if (input.intent === 'task') {
      const unresolved = taskFields.values(input.fields).unresolved;
      if (unresolved.length)
        return `Choose a value for ${unresolved.join(', ')}`;
    }
    if (attachmentCount() && input.intent !== 'ai')
      return 'Attached context is supported for AI. Remove it or choose AI.';
    if (input.intent === 'calendar') return validateCalendar(input.fields);
    if (input.intent === 'email') {
      const problem = validateEmailDraft(input);
      if (problem) return problem;
      if (
        ![input.fields.recipients, input.fields.cc, input.fields.bcc].some(
          (value) =>
            resolveRecipients(value, person, true, true).recipients.length
        )
      )
        return 'Choose a recipient';
    }
    if (input.intent === 'message') return validateMessage(input.fields);
    // A draft with no agent picked starts on the saved chat default, so it
    // waits for the default (and the agent it names) instead of Macro.
    if (
      input.intent === 'ai' &&
      !input.fields.botId &&
      conversationDefaults.enabled() &&
      (!conversationDefaults.settled() ||
        (conversationDefaults.defaults().chat !== undefined &&
          roster.loading()))
    )
      return 'Loading models';
    if (input.intent === 'ai' && selectedAgent()?.unavailableReason)
      return selectedAgent()?.unavailableReason;
    // A channel runs on its newest model in the agent's list. Without the
    // list, the session would start on the agent's saved default instead.
    // A default's channel the loaded list no longer has falls back instead.
    const picked = input.fields.model || undefined;
    const fromDefault =
      picked || input.fields.botId ? undefined : chatDefault()?.model;
    const unresolved = (selection: string | undefined) =>
      isChannelRef(selection) && !resolveSelection(selection, catalog.models());
    if (
      input.intent === 'ai' &&
      (unresolved(picked) || (!catalog.available() && unresolved(fromDefault)))
    )
      return catalog.pending() ? 'Loading models' : 'Could not load models';
  };
  const emailDrafts = new Map<string, SubmissionDraft>();
  // Each submission saves into one draft and keeps it until the submission
  // succeeds. A new draft is saved under a handle the client mints, which the
  // service maps to one row, so a save retried after a lost response lands on
  // the same draft. A draft stays in its inbox: choosing another inbox after
  // a failed send deletes the saved draft and starts a new one there.
  const submissionDraft = async (
    input: Submission,
    inboxId: string
  ): Promise<SubmissionDraft> => {
    const known = emailDrafts.get(input.id);
    if (known?.inboxId === inboxId) return known;
    if (known?.kind === 'saved')
      await email.drafts.deleteDraft({
        draftId: known.draftId,
        threadId: known.threadId,
        inboxId: known.inboxId,
      });
    const minted: SubmissionDraft = {
      kind: 'minted',
      inboxId,
      handles: { draftId: uuidv7() },
    };
    emailDrafts.set(input.id, minted);
    return minted;
  };
  let emailEditor: LexicalEditor | undefined;
  let calendarEditor: LexicalEditor | undefined;
  let messageMentions: (() => ItemMention[]) | undefined;
  const emailMessage = (input: Submission) => {
    const body = prepareEmailBody(emailEditor);
    return {
      subject: input.fields.subject,
      to: recipients(input.fields).recipients.map((p) => ({
        email: p.email!,
        name: p.label,
      })),
      cc: resolveRecipients(input.fields.cc, person, true, true).recipients.map(
        (p) => ({ email: p.email!, name: p.label })
      ),
      bcc: resolveRecipients(
        input.fields.bcc,
        person,
        true,
        true
      ).recipients.map((p) => ({ email: p.email!, name: p.label })),
      body_text: body?.bodyText ?? input.fields.body,
      body_html:
        body?.bodyHtml ??
        encodeBase64UrlUtf8(plainTextToHtml(input.fields.body)),
      body_macro: input.fields.body,
    };
  };
  const saveEmailDraft: InputCapabilities['saveEmailDraft'] = async (input) => {
    const problem = validateEmailDraft(input);
    if (problem) throw new Error(problem);
    const account = captureQueryAccount(userId);
    assertQueryAccount(account);
    const inboxId = selectedInbox(input.fields)!.id;
    const draft = await submissionDraft(input, inboxId);
    assertQueryAccount(account);
    const saved = await email.drafts.saveDraft({
      ...draftSave(draft, emailMessage(input)),
      inboxId,
    });
    assertQueryAccount(account);
    emailDrafts.delete(input.id);
    return {
      message: 'Email draft saved',
      open: saved.threadId
        ? () => host.navigate({ type: 'email', id: saved.threadId! })
        : undefined,
    };
  };
  const openDocument = (id: string) => () => host.navigate({ type: 'md', id });
  const submit: InputCapabilities['submit'] = async (input) => {
    const problem = validate(input);
    if (problem) throw new Error(problem);
    const account = captureQueryAccount(userId);
    assertQueryAccount(account);
    const f = input.fields;
    return await match(input.intent)
      .with('ai', async () => {
        const prompt = await buildAgentPrompt({
          content: input.text,
          attachments: chat.attachments.attached(),
        });
        assertQueryAccount(account);
        const agent = selectedAgent();
        const id = startPendingSession({
          prompt,
          botId: agent?.botId,
          modelOverride: model() || undefined,
          modelChannel: sentChannel(),
          modelFallback: catalog.pending(),
          userId: userId,
          submitSurface: host.submitSurface ?? 'other',
        });
        chat.attachments.setAttached([]);
        const content: Parameters<typeof host.navigate>[0] = {
          type: 'component',
          id: agentsRouteId({
            mode: modeForKind(agent?.kind ?? 'agent'),
            conversation: { type: 'agent_session', id },
          }),
        };
        return {
          message: 'Started conversation',
          open: () => host.navigate(content),
        };
      })
      .with('search', async () => {
        // Search opens on the same text the draft's field shows.
        const draft = search(f);
        const preset = getViewPreset('search');
        const opened = {
          query: draft.text.trim(),
          bindings: draft.bindings,
          filters: preset?.filters ?? {},
          clientFilters: preset?.clientFilters ?? {},
        };
        return {
          message: 'Search opened',
          open: () => openSearch(opened),
          takesKeyboard: true,
        };
      })
      .with('note', async () => {
        const created = await createDocumentWithTags(
          f.title,
          f.body,
          Object.entries(parsePropertyDraft(f.noteTags)),
          noteTags.createDefinitions(),
          (p) => history.mutate(p)
        );
        if (!created) throw new Error('Could not create the note');
        return {
          message: 'Note created',
          open: openDocument(created.documentId),
        };
      })
      .with('task', async () => {
        // Snapshot resolved identities before yielding; a new inference request
        // must not replace the submitted assignees with default values.
        const properties = taskFields.values(f).values;
        const definitions = await taskFields.createDefinitions();
        assertQueryAccount(account);
        const created = await createTaskWithProperties(
          f.title,
          f.body,
          Object.entries(properties),
          definitions,
          (p) => history.mutate(p)
        );
        if (!created) throw new Error('Could not create the task');
        return {
          message: 'Task created',
          open: openDocument(created.documentId),
        };
      })
      .with('email', async () => {
        const inboxId = selectedInbox(f)!.id;
        const message = emailMessage(input);
        const prior = await submissionDraft(input, inboxId);
        assertQueryAccount(account);
        // A send carries the whole message, so a retry after a failed send
        // sends the draft it saved without saving it again.
        const draft =
          prior.kind === 'saved'
            ? prior
            : savedDraft(
                prior,
                await email.drafts.saveDraft({
                  ...draftSave(prior, message),
                  inboxId,
                })
              );
        assertQueryAccount(account);
        emailDrafts.set(input.id, draft);
        const sent = await email.delivery.sendMessage({
          inboxId,
          message: {
            ...message,
            db_id: draft.draftId,
            thread_db_id: draft.threadId,
          },
        });
        emailDrafts.delete(input.id);
        return {
          message: 'Email sent',
          open: sent.threadId
            ? () => host.navigate({ type: 'email', id: sent.threadId! })
            : undefined,
        };
      })
      .with('calendar', async () => {
        const calendar = selectedCalendar(f)!;
        const schedule = draftEventSchedule(f, eventTimeZone())!;
        const event = await createEvent.mutateAsync({
          title: singleLineTitle(f.title),
          description: calendarEditor
            ? exportCalendarDescription(calendarEditor)
            : sanitizeCalendarDescription(f.body),
          calendarId: calendar.id,
          emailLinkId: calendar.emailLinkId,
          calendar,
          idempotencyKey: input.id,
          ...schedule,
          location: f.location || undefined,
          attendees: resolveRecipients(f.guests, person, true).recipients.map(
            (p) => ({ email: p.email! })
          ),
          onRefused: (error) =>
            toast.failure(t('calendar.createEventFailed'), {
              subtext: error.message,
            }),
        });
        return {
          message: t('calendar.eventCreated'),
          open: event
            ? () => host.navigate(calendarViewContent({ eventId: event.id }))
            : undefined,
        };
      })
      .with('message', async () => {
        const mentions = authoredMentions(messageMentions?.() ?? []);
        const targets = recipients(f, true).recipients;
        const first = targets[0];
        const channelId =
          first.kind === 'channel'
            ? first.id
            : targets.length === 1
              ? (await dm.mutateAsync({ recipient_id: first.id })).channel_id
              : (
                  await group.mutateAsync({
                    recipients: targets.map((p) => p.id),
                  })
                ).channel_id;
        assertQueryAccount(account);
        await sendMessage.mutateAsync({
          parent: { type: 'channel', id: channelId },
          senderId: userId,
          optimisticId: input.id,
          message: {
            content: f.body,
            mentions,
          },
        });
        return {
          message: 'Message sent',
          open: () => host.navigate({ type: 'channel', id: channelId }),
        };
      })
      .exhaustive();
  };
  return {
    noteTags,
    searchChannels,
    captureMessageMentions: (read: (() => ItemMention[]) | undefined) => {
      messageMentions = read;
    },
    messageChannels,
    createRecipientSource: useEmailRecipientSource,
    createMessageSource: useCombinedRecipientSource,
    captureCalendarEditor: (editor: LexicalEditor | undefined) => {
      calendarEditor = editor;
    },
    captureEmailEditor: (editor: LexicalEditor | undefined) => {
      emailEditor = editor;
    },
    taskDefinitions: taskFields.definitions,
    taskValues: taskFields.values,
    submit,
    saveEmailDraft,
    validate,
    validateEmailDraft,
    person,
    recipients,
    calendars,
    selectedCalendar,
    eventTimeZone,
    selectedInbox,
    inboxes: email.accounts.inboxes,
    search,
    connectGoogle,
    connectingGoogle: () =>
      connectingGoogle() ||
      email.accounts.loading() ||
      calendarsQuery.isPending,
    roster: roster.roster,
    rosterLoading: roster.loading,
    aiAgent: selectedAgent,
    aiModel: choice,
    connectAgent: (agent: RosterAgent) => {
      if (agent.harness === 'cursor') openSettings('Harness');
    },
    createAgent: () =>
      host.navigate({
        type: 'component',
        id: 'agents',
        params: {
          agentPage: 'agents',
          agentPageRequest: crypto.randomUUID(),
        },
      }),
    attachmentCount,
    clearAttachments: () => chat.attachments.setAttached([]),
  };
}
export type InputActions = ReturnType<typeof createInputActions>;

/**
 * The draft a universal input email submission saves into, in one inbox: the
 * handle the client minted until a save returns the server's ids.
 */
type SubmissionDraft = { inboxId: string } & (
  | { kind: 'minted'; handles: DraftClientHandles }
  | SavedDraft
);

type SavedDraft = { kind: 'saved'; draftId: string; threadId: string };

/**
 * A save of a submission's draft: by the server's ids once a save returned
 * them, before that by the minted handle. The handle goes in
 * `clientHandles`, because `draft.db_id` holds only server ids.
 */
function draftSave<T extends object>(draft: SubmissionDraft, message: T) {
  return match(draft)
    .with({ kind: 'saved' }, ({ draftId, threadId }) => ({
      draft: { ...message, db_id: draftId, thread_db_id: threadId },
      clientHandles: undefined,
    }))
    .with({ kind: 'minted' }, ({ handles }) => ({
      draft: message,
      clientHandles: handles,
    }))
    .exhaustive();
}

/** The draft a submission keeps once a save returned the server's ids. */
function savedDraft(
  prior: SubmissionDraft,
  saved: DraftSaveResult
): SubmissionDraft & SavedDraft {
  if (!saved.draftId || !saved.threadId)
    throw new Error('The email draft was saved without an id');
  return {
    kind: 'saved',
    inboxId: prior.inboxId,
    draftId: saved.draftId,
    threadId: saved.threadId,
  };
}
