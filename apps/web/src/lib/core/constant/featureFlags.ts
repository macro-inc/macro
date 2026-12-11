import type { FlagKey } from '@app/lib/feature-flags/declared';
import { featureFlagSource } from '@app/lib/feature-flags/source';
import { z } from 'zod';

/**
 * This constant reflects whether the app is running locally: under the Vite
 * dev server with hot reload (`just run_local`, `bun run dev`), or as the
 * bundle `just stack` builds, which sets `VITE_LOCAL_ONLY` so a headless
 * stack gets the same local-only routes and tools.
 *
 * @returns true in bun run dev and `just stack` bundles, false otherwise
 *
 * Distinct from `import.meta.env.DEV` (true under vite serve *and* local-backend
 * static bundles, including test builds) and `DEV_MODE_ENV` (true whenever
 * MODE=development, including dev.macro.com).
 */
export const LOCAL_ONLY =
  !!import.meta.hot || import.meta.env.VITE_LOCAL_ONLY === 'true';

/**
 * This constant reflects whether the app is running in development mode with dev backend environment
 *
 * @returns true in dev.macro.com and bun run dev, false otherwise
 */
export const DEV_MODE_ENV = import.meta.env.MODE === 'development';

type EnvFlagConfig = {
  key?: never;
  env: string;
  default?: boolean;
  /** As on a remote flag. */
  overridable?: boolean;
};

type RemoteFlagConfig = {
  /**
   * The PostHog key, declared in the repository's `feature-flags.json` (with
   * a description, the local default and an optional hosted-dev value). Any
   * other string is a type error.
   */
  key: FlagKey;
  /**
   * `false` makes the flag ignore local overrides. For a flag that a local
   * override must not open or lock, such as the one that gates devtools.
   */
  overridable?: boolean;
};

/** Compile-time / env-only flag. Read with `isFeatureEnabled`. */
export type EnvFlag = {
  enabled: boolean;
};

/**
 * A flag read from the feature-flag source (PostHog, or flagPig on a local
 * stack). Read with `useFeatureFlag`, `ShowFeatureFlag` or `isFeatureEnabled`.
 */
export type RemoteFlag = {
  key: FlagKey;
  /** The devtools local override this page loaded with; wins over the source. */
  override?: boolean;
};

export type Flag = EnvFlag | RemoteFlag;

function envOverride(env: string): boolean | undefined {
  const value = import.meta.env[`VITE_${env}`];
  if (value === 'true') return true;
  if (value === 'false') return false;
  return undefined;
}

/** The localStorage key of the local flag overrides, which devtools writes. */
export const FLAG_OVERRIDES_STORAGE_KEY = 'macro:devtools:flag-overrides';

const flagOverridesSchema = z.record(z.string(), z.boolean());

/**
 * Reads the local flag overrides from localStorage: a JSON map of flag id to
 * boolean. Empty when there is none, when the value is malformed, and where
 * there is no storage (a worker, or a browser that blocks it).
 */
export function readStoredFlagOverrides(): Record<string, boolean> {
  try {
    const stored = globalThis.localStorage?.getItem(FLAG_OVERRIDES_STORAGE_KEY);
    if (!stored) return {};
    const parsed = flagOverridesSchema.safeParse(JSON.parse(stored));
    return parsed.success ? parsed.data : {};
  } catch {
    return {};
  }
}

/** One defined flag and what decides it, as devtools lists it. */
export type FlagEntry = {
  /** `key` for a remote flag, `env` for an env-only flag. */
  id: string;
  kind: 'remote' | 'env';
  key?: string;
  env?: string;
  default: boolean | undefined;
  /** The `VITE_<env>` value of this build. */
  envOverride: boolean | undefined;
  /** The local override this page loaded with. */
  localOverride: boolean | undefined;
  /** False when the flag ignores local overrides. */
  overridable: boolean;
};

/** A flag `defineFlag` defined, whose key is a declared one. */
export type DefinedFlag = FlagEntry & { key?: FlagKey };

// Read once: the env-only flags export `.enabled` when this module loads, so
// a later change could reach only some flags. It applies after a reload.
const loadedOverrides = readStoredFlagOverrides();
const flagEntries: DefinedFlag[] = [];

function loadedOverride(id: string, overridable: boolean): boolean | undefined {
  if (!overridable || !Object.hasOwn(loadedOverrides, id)) return undefined;
  return loadedOverrides[id];
}

/** Every flag `defineFlag` has defined, in definition order. */
export function listFlags(): readonly DefinedFlag[] {
  return flagEntries;
}

/**
 * Define a feature flag. Pass `key` for a remote flag, whose value only the
 * feature-flag source decides, or `env` (and no `key`) for an env-only flag.
 * `env` is the name after `VITE_`, e.g. `'ENABLE_FOO'`; `default` is used when
 * it is unset (omitted: `false`).
 *
 * A local override (set in devtools, kept in localStorage) wins over the
 * source, env and `default`, unless the flag is `overridable: false`.
 *
 * Remote: `useFeatureFlag(flag)` or `isFeatureEnabled(flag)`.
 * Env-only: `isFeatureEnabled(flag)` only.
 */
export function defineFlag(config: RemoteFlagConfig): RemoteFlag;
export function defineFlag(config: EnvFlagConfig): EnvFlag;
export function defineFlag(config: RemoteFlagConfig | EnvFlagConfig): Flag {
  const overridable = config.overridable ?? true;

  // A remote flag is decided by the source unless devtools overrides it.
  if (config.key !== undefined) {
    const localOverride = loadedOverride(config.key, overridable);
    flagEntries.push({
      id: config.key,
      kind: 'remote',
      key: config.key,
      default: undefined,
      envOverride: undefined,
      localOverride,
      overridable,
    });
    return { key: config.key, override: localOverride };
  }

  // An env-only flag by the override, then its env value, then its default.
  const entry: DefinedFlag = {
    id: config.env,
    kind: 'env',
    env: config.env,
    default: config.default,
    envOverride: envOverride(config.env),
    localOverride: loadedOverride(config.env, overridable),
    overridable,
  };
  flagEntries.push(entry);
  const decided = entry.localOverride ?? entry.envOverride ?? entry.default;
  return { enabled: decided ?? false };
}

/** Opt into the carousel create menu; otherwise use the detailed launcher. */
export const enableCarouselCreateMenu = defineFlag({
  key: 'enable-carousel-create-menu',
});

// Translation stays opt-in, including local development, until its rollout is enabled.
export const enableMessageTranslation = defineFlag({
  key: 'enable-message-translation',
});

/**
 * Imperative read: a devtools local override, else the source's answer, or
 * `false` until it has one or when it does not know the key. Reactive inside
 * a reactive scope.
 */
export function isFeatureEnabled(flag: Flag): boolean {
  if ('key' in flag) {
    return featureFlagAnswer(flag) ?? false;
  }
  return flag.enabled;
}

/**
 * Imperative read that tells "off" from "not answered yet": `undefined` until
 * the source has an answer for the flag.
 */
export function featureFlagAnswer(flag: RemoteFlag): boolean | undefined {
  return flag.override ?? featureFlagSource().read(flag.key);
}

/**
 * Shows the SQL behind database answers and tool results. Off everywhere;
 * turn on locally with VITE_SHOW_DATABASE_SQL=true.
 */
export const showDatabaseSql = defineFlag({
  env: 'SHOW_DATABASE_SQL',
  default: false,
});

/**
 * This constant reflects whether the app is running in production mode with prod backend environment
 *
 * @returns true in macro.com, false otherwise
 */
export const PROD_MODE_ENV = import.meta.env.MODE === 'production';

/** Controls appearance editing only; saved icons and colors remain visible. */
export const enableEntityAppearance = defineFlag({
  key: 'enable-entity-appearance',
});

/**
 * Agent teammates: team admins invite an AI agent, with its own account and
 * Macro computer, from Settings → Team → Members.
 */
export const enableAgentTeammates = defineFlag({
  key: 'enable-agent-teammates',
});

/**
 * The teammate sidebar's People pane: who an agent teammate knows, read from
 * its computer through the harness for its owner. The harness checks the
 * same key (`crates/platform/config/feature_flags`) and answers 404 when it is off.
 */
export const enableTeammatePeople = defineFlag({
  key: 'enable-teammate-people',
});

/**
 * Auto in the agent composer's mode switch: the agent harness picks Chat or
 * Code per prompt. Macro employees only; the backend checks the same key.
 */
export const enableComposerAutoMode = defineFlag({
  key: 'enable-composer-auto-mode',
});

/**
 * Lets people choose the agent and model new conversations start on, in Agent
 * settings and from the model selector's card. Off, saved defaults are ignored.
 */
export const enableConversationDefaults = defineFlag({
  key: 'enable-conversation-defaults',
});

/** Shows the Reviews shortcut in Tasks; copied Reviews links remain accessible. */
export const enableTasksReviews = defineFlag({
  key: 'enable-tasks-reviews',
});

/**
 * Sends a new session's first prompt on its create. A harness that predates
 * `promptActionId` and `promptAttachments` ignores them, duplicating the
 * prompt bubble and dropping its files, so deployed environments stay off
 * until that harness is live; local stacks build both together.
 */
export const enableFirstPromptOnCreate = defineFlag({
  key: 'enable-first-prompt-on-create',
});

/**
 * Per-agent permissions over the SDK methods an agent's programs call:
 * Settings → Agents → Permissions and the chat cards (approvals, blocked
 * programs, ShowPermissions, ChangePermissions proposals). The harness and
 * DSS read the same key per person.
 */
export const enableAgentPermissions = defineFlag({
  key: 'enable-agent-permissions',
});

/** Gantt is visible in local previews; deployed apps retain the remote rollout. */
export const enableGantt = defineFlag({
  key: 'enable-gantt',
});

/** Tree layout in Tasks: each subtask nests under its parent task. */
export const enableTaskTree = defineFlag({
  key: 'enable-task-tree',
});

/** Tasks list and tree: choose, resize and reorder the property columns. */
export const enableTaskColumns = defineFlag({
  key: 'enable-task-columns',
});

/**
 * Redesigned Drive workspace (unified My Drive hierarchy, List/Grid/Columns
 * views, inline rename and folder creation, Shared with me provenance, Trash,
 * and undoable moves/deletes).
 */
export const enableDriveRedesign = defineFlag({
  key: 'enable-drive-redesign',
});

/**
 * Unified project containers in Drive and Projects: projects appear in Drive,
 * can nest inside folders, contain documents and subfolders in a Files tab,
 * and support per-item parent-access inheritance restrictions in the Share
 * modal.
 */
export const enableProjectFolders = defineFlag({
  key: 'enable-project-folders',
});

export const ENABLE_PDF_MODIFICATION_DATA_AUTOSAVE = defineFlag({
  env: 'ENABLE_PDF_MODIFICATION_DATA_AUTOSAVE',
  default: true,
}).enabled;

export const ENABLE_PDF_LOCATION_AUTOSAVE = defineFlag({
  env: 'ENABLE_PDF_LOCATION_AUTOSAVE',
  default: true,
}).enabled;

export const ENABLE_PDF_TABS = defineFlag({
  env: 'ENABLE_PDF_TABS',
  default: true,
}).enabled;

export const ENABLE_PDF_MARKUP = defineFlag({
  env: 'ENABLE_PDF_MARKUP',
  default: true,
}).enabled;

// NOTE: disabling scripting: event listener needs to be properly unmounted first
// this is the offending line in our pdfjs repo, which has been fixed in the upstream
// https://github.com/macro-inc/pdf.js/blob/d22768d78ebaaf038707d3d926992a7aeb88e730/web/pdf_scripting_manager.js?plain=1#L59
export const ENABLE_SCRIPTING = defineFlag({
  env: 'ENABLE_SCRIPTING',
  default: false,
}).enabled;

// Historical key retained at the deployed PostHog boundary. This selects the
// dedicated DSS sync socket; deploy DSS before enabling.
export const syncViaGateway = defineFlag({
  key: 'sync-via-gateway',
});

export const ENABLE_PDF_MULTISPLIT = defineFlag({
  env: 'ENABLE_PDF_MULTISPLIT',
  default: true,
}).enabled;

export const ENABLE_PROJECT_SHARING = defineFlag({
  env: 'ENABLE_PROJECT_SHARING',
  default: true,
}).enabled;

export const ENABLE_CANVAS_IMAGES = defineFlag({
  env: 'ENABLE_CANVAS_IMAGES',
  default: true,
}).enabled;

export const ENABLE_CANVAS_FILES = defineFlag({
  env: 'ENABLE_CANVAS_FILES',
  default: true,
}).enabled;

export const ENABLE_CANVAS_TEXT = defineFlag({
  env: 'ENABLE_CANVAS_TEXT',
  default: true,
}).enabled;

export const ENABLE_LIVE_INDICATORS = defineFlag({
  env: 'ENABLE_LIVE_INDICATORS',
  default: true,
}).enabled;

export const ENABLE_PROFILE_PICTURES = defineFlag({
  env: 'ENABLE_PROFILE_PICTURES',
  default: true,
}).enabled;

export const ENABLE_VIDEO_BLOCK = defineFlag({
  env: 'ENABLE_VIDEO_BLOCK',
  default: true,
}).enabled;

export const ENABLE_DOCX_TO_PDF = defineFlag({
  env: 'ENABLE_DOCX_TO_PDF',
  default: true,
}).enabled;

/**
 * Open DOCX files in the collaborative DOCX editor instead of the converted
 * PDF.
 */
export const enableDocxEditor = defineFlag({
  key: 'enable-docx-editor',
});

export const ENABLE_MARKDOWN_LIVE_COLLABORATION = defineFlag({
  env: 'ENABLE_MARKDOWN_LIVE_COLLABORATION',
  default: true,
}).enabled;

export const ENABLE_EMAIL = defineFlag({
  env: 'ENABLE_EMAIL',
  default: true,
}).enabled;

export const ENABLE_BLOCK_IN_BLOCK = defineFlag({
  env: 'ENABLE_BLOCK_IN_BLOCK',
  default: true,
}).enabled;

export const ENABLE_SEARCH_SERVICE = defineFlag({
  env: 'ENABLE_SEARCH_SERVICE',
  default: true,
}).enabled;

export const ENABLE_MARKDOWN_DIFF = defineFlag({
  env: 'ENABLE_MARKDOWN_DIFF',
  default: true,
}).enabled;

export const ENABLE_BEARER_TOKEN_AUTH = defineFlag({
  env: 'ENABLE_BEARER_TOKEN_AUTH',
  default: false,
}).enabled;

export const ENABLE_MARKDOWN_SEARCH_TEXT = defineFlag({
  env: 'ENABLE_MARKDOWN_SEARCH_TEXT',
  default: DEV_MODE_ENV,
}).enabled;

// TODO - comments are not stable in markdown multiplayer, they will need more work.
export const ENABLE_MARKDOWN_COMMENTS = defineFlag({
  env: 'ENABLE_MARKDOWN_COMMENTS',
  default: true,
}).enabled;

export const ENABLE_REFERENCES_MODAL = defineFlag({
  env: 'ENABLE_REFERENCES_MODAL',
  default: true,
}).enabled;

export const ENABLE_MENTION_TRACKING = defineFlag({
  env: 'ENABLE_MENTION_TRACKING',
  default: true,
}).enabled;

export const ENABLE_CHAT_CHANNEL_ATTACHMENT = defineFlag({
  env: 'ENABLE_CHAT_CHANNEL_ATTACHMENT',
  default: true,
}).enabled;

export const ENABLE_SVG_PREVIEW = defineFlag({
  env: 'ENABLE_SVG_PREVIEW',
  default: true,
}).enabled;

export const ENABLE_TTFT = defineFlag({
  env: 'ENABLE_TTFT',
  default: DEV_MODE_ENV,
}).enabled;

export const ENABLE_INBOX_RESYNC = defineFlag({
  env: 'ENABLE_INBOX_RESYNC',
  default: false,
}).enabled;

export const ENABLE_INBOX_SYNC_STATUS = defineFlag({
  env: 'ENABLE_INBOX_SYNC_STATUS',
  default: true,
}).enabled;

export const ENABLE_EMAIL_SHARING = defineFlag({
  env: 'ENABLE_EMAIL_SHARING',
  default: true,
}).enabled;

export const ENABLE_DOCUMENT_MENTION_NOTIFICATIONS = defineFlag({
  env: 'ENABLE_DOCUMENT_MENTION_NOTIFICATIONS',
  default: DEV_MODE_ENV,
}).enabled;

export const ENABLE_STATIC_DOCUMENT_CARDS = defineFlag({
  env: 'ENABLE_STATIC_DOCUMENT_CARDS',
  default: false,
}).enabled;

export const ENABLE_MARKDOWN_AI_GENERATE = defineFlag({
  env: 'ENABLE_MARKDOWN_AI_GENERATE',
  default: false,
}).enabled;

export const ENABLE_UNIFIED_LIST_AI_INPUT = defineFlag({
  env: 'ENABLE_UNIFIED_LIST_AI_INPUT',
  default: true,
}).enabled;

export const ENABLE_EMAIL_SCHEDULED_SEND = defineFlag({
  env: 'ENABLE_EMAIL_SCHEDULED_SEND',
  default: true,
}).enabled;

export const ENABLE_FEATURED_SEARCH_RESULTS = defineFlag({
  env: 'ENABLE_FEATURED_SEARCH_RESULTS',
  default: true,
}).enabled;

export const ENABLE_PROXY_EMAIL_IMAGES = defineFlag({
  env: 'ENABLE_PROXY_EMAIL_IMAGES',
  default: true,
}).enabled;

export const ENABLE_CLIENT_EMAIL_SIGNAL_FILTER = defineFlag({
  env: 'ENABLE_CLIENT_EMAIL_SIGNAL_FILTER',
  default: false,
}).enabled;

export const ENABLE_PR_DISCUSSION_INPUT = defineFlag({
  env: 'ENABLE_PR_DISCUSSION_INPUT',
  default: false,
}).enabled;

export const USE_MACRO_PR_SUMMARY_BLOCK = defineFlag({
  env: 'USE_MACRO_PR_SUMMARY_BLOCK',
  default: true,
}).enabled;

export const ENABLE_CALLKIT = defineFlag({
  env: 'ENABLE_CALLKIT',
  default: true,
}).enabled;

export const ENABLE_MARKDOWN_SIDE_PANEL = defineFlag({
  env: 'ENABLE_MARKDOWN_SIDE_PANEL',
  default: true,
}).enabled;

export const ENABLE_REFOCUS_HIGHLIGHT = defineFlag({
  env: 'ENABLE_REFOCUS_HIGHLIGHT',
  default: true,
}).enabled;

export const ENABLE_CREATE_PROPERTY = defineFlag({
  env: 'ENABLE_CREATE_PROPERTY',
  default: true,
}).enabled;

export const UNIFIED_CHANNEL_INPUT = defineFlag({
  env: 'UNIFIED_CHANNEL_INPUT',
  default: false,
}).enabled;

export const ENABLE_GRAPHQL_BACKFILL = defineFlag({
  env: 'ENABLE_GRAPHQL_BACKFILL',
  default: true,
}).enabled;

export const ENABLE_CALLS = true;

// Emergency stop for CRM contact results in @ mentions and Command K/mobile
// name searches. Companies and Macro users remain searchable.
export const disableCrmContactSearch = defineFlag({
  key: 'disable-crm-contact-search',
});

// Stores each contact's `GraphqlContact.lists` in the local cache. A server
// without the field refuses any read that selects it, so this waits for the
// server to ship it.
export const enableContactLists = defineFlag({
  key: 'enable-contact-lists',
});

// In a tab without the local cache, reads the people typed text names from the
// whole directory (`GraphqlUser.contactsNamedBy`) instead of the exact-name
// scan of the first 2,000 contacts. Off in dev too: a server without the field
// refuses any read that selects it, so this waits for the server to ship it.
export const enableNamedContactSearch = defineFlag({
  key: 'enable-named-contact-search',
});

// No dev override: the server requires this same remote flag before accepting writes.
export const enableCrmMemberAccessChanges = defineFlag({
  key: 'enable-crm-member-access-changes',
});

// Stay off until all ingestion and Team email reader binaries support exceptions.
// The server independently requires this flag.
export const enableCrmThreadExclusions = defineFlag({
  key: 'enable-crm-thread-exclusions',
});

// Authoring requires the matching server gate.
export const enableCrmSelectiveEmailContribution = defineFlag({
  key: 'enable-crm-selective-email-contribution',
});

// Opting in secondary and shared inboxes also requires the matching server
// gate (`multi_inbox_available`).
export const enableCrmMultiInbox = defineFlag({
  key: 'enable-crm-multi-inbox',
});

// Internal rollout only. Lets a member make CRM companies and people they added
// private, or Team again. Keep off in dev until making a record private retires
// teammates' caches in batches.
export const enableCrmPrivateRecords = defineFlag({
  key: 'enable-crm-private-records',
});

// Internal rollout only. Delete for CRM companies and people on their pages, in
// row menus and for a selection, and an agent's deletion review card. The agent
// harness checks the same flag.
export const enableCrmRecordDeletion = defineFlag({
  key: 'enable-crm-record-deletion',
});

// No dev override: the server requires this same remote flag before merging.
export const enableCrmMerge = defineFlag({
  key: 'enable-crm-merge',
});

// On for everyone, dev and prod, since 2026-12-11; the server requires this same remote flag before phone writes.
export const enableCrmPhoneNumbers = defineFlag({
  key: 'enable-crm-phone-numbers',
});

// Company collections are paused until ready; preserve stored lists while off.
export const enableCrmLists = defineFlag({
  key: 'enable-crm-lists',
});

/** Prefill the editable Source property from contextual task actions. */
export const enableTaskSourceProperty = defineFlag({
  key: 'enable-task-source-property',
});

/**
 * Start Date on tasks and projects: the Start and Due pills and their own
 * pickers, the details row, the composers, and the range in list cells and
 * board cards.
 */
export const enableTaskStartDate = defineFlag({
  key: 'enable-task-start-date',
});

/**
 * Time tracking on tasks: the Time pill and its entries, the running timer,
 * and Time logged wherever task properties show. The backend refuses time
 * writes under the same key.
 */
export const enableTimeTracking = defineFlag({
  key: 'enable-time-tracking',
});

/**
 * Google Drive's reviewed import (`ImportFromGoogleDrive`): its Drive row in
 * the files import dialog runs the Drive importer instead of the agent-led
 * import. Off everywhere, dev included, until it has been proven on a real
 * Drive; PostHog decides, and the backend refuses `ImportFromGoogleDrive` and
 * reports Drive's agent-led import under the same key.
 */
export const enableGoogleDriveImport = defineFlag({
  key: 'enable-google-drive-import',
});

/**
 * The Attio CRM import: its row in the CRM import dialog and its import
 * action. Off everywhere, dev included, until the REST reader is proved
 * against a real Attio workspace; PostHog decides. The rollout gates the
 * catalog row here and the importer, which refuses `ImportFromAttio` under the
 * same key; the connectors endpoint's `importAvailable` reports only whether
 * the user's connection can be imported from, whatever the flag.
 */
export const enableAttioImport = defineFlag({
  key: 'enable-attio-import',
});

/** Task-composer template selection, authoring, and saved-draft recovery. */
export const enableTaskTemplates = defineFlag({
  key: 'enable-task-templates',
});

export const enableProjectTemplates = defineFlag({
  key: 'enable-project-templates',
});

// Mail's search field takes over the list header while searching, lists
// recent searches, and keeps the rows on screen while results load; on phones
// it adds a search page to the Email list.
export const enableEmailWideSearch = defineFlag({
  key: 'enable-email-wide-search',
});

// The Focus tab in Mail: signal threads the email focus worker classified as
// worth the owner's attention. The worker reads this same flag for each inbox
// owner and classifies only theirs, so a rollout step changes both together.
export const enableEmailFocus = defineFlag({
  key: 'enable-email-focus',
});

// Draft reply in Mail: a thread's reply row writes an AI reply to its latest
// message as a saved draft, and Settings → Email can have Focus threads
// drafted ahead of time. The email service reads the same flag per person.
export const enableEmailDraftReply = defineFlag({
  key: 'enable-email-draft-reply',
});

// Label management in Mail: create, rename and delete an inbox's labels and
// apply them to an email. It writes to the person's Gmail or Outlook account,
// so hosted dev follows PostHog (no `dev` value) until a real provider round
// trip passes. The email service reads the same flag before a Gmail rename.
export const enableEmailLabelManagement = defineFlag({
  key: 'enable-email-label-management',
});

export const enableHistoryComponent = defineFlag({
  key: 'enable-history-component',
});

// Continue with Microsoft on sign-up, sign-in and the onboarding work step,
// including the Outlook connect that follows a Microsoft sign-up.
export const enableMicrosoftSignup = defineFlag({
  key: 'enable-microsoft-signup',
});

/**
 * Typed search in the Search view: operators in its field with their
 * suggestions and tips, and the phone's operator pills. Off, the Search view
 * filters from its filter row and phone Search by its category pills.
 */
export const enableSearchOperators = defineFlag({
  key: 'enable-search-operators',
});

export const enableInboxNotifiedSort = defineFlag({
  key: 'enable-inbox-notified-sort',
});

/** Serves calendar reads from the normalized cache. */
export const enableGraphqlCalendar = defineFlag({
  key: 'enable-graphql-calendar',
});

/**
 * Fills the cache through one streamed response per pass instead of the paged
 * backfill. Off, or on a host that cannot stream (an
 * older native build), the paged backfill runs as before.
 */
export const enableStreamedCacheSync = defineFlag({
  key: 'enable-streamed-cache-sync',
});

/**
 * Independent emergency stop. Any true env/PostHog source wins, so a local
 * override could not turn it off: it takes none.
 */
export const disableBrowserTursoCache = defineFlag({
  key: 'disable-browser-turso-cache',
  overridable: false,
});

// Invert at the call site: on hides the auto-update UI.
export const disableAutoUpdateUi = defineFlag({
  key: 'disable-auto-update-ui',
});

// Calendar event search UI: the Search view's Calendar type (and calendar
// rows) plus the in-calendar keyword search.
export const enableCalendarSearchUi = defineFlag({
  key: 'enable-calendar-search-ui',
});

export function isCalendarSearchUiEnabled(): boolean {
  return isFeatureEnabled(enableCalendarSearchUi);
}

// Team out of office: the calendar side panel's "Team out of office" section
// and the read-only teammate absence chips on the grid. Purely additive: when
// off, the section never mounts and no team out-of-office query is issued.
export const enableCalendarTeamOoo = defineFlag({
  key: 'enable-calendar-team-ooo',
});

// Tasks on the calendar: the side panel's Tasks section (my open tasks, soonest
// due first) and a flag on each task's due day in the all-day row, month and
// agenda. Purely additive: when off, the section never mounts and no task
// query is issued. Read together with enable-task-start-date.
export const enableCalendarTasks = defineFlag({
  key: 'enable-calendar-tasks',
});

// Read-only team calendar projections; the server separately controls rollout.
export const enableCalendarTeamSharing = defineFlag({
  key: 'enable-calendar-team-sharing',
});

// A guest adding guests: the event details "Add guests" action and the
// composer's add-only guest editing. The invite endpoints enforce the
// organizer's policy unflagged, so this only hides the entry points.
export const enableCalendarGuestInvites = defineFlag({
  key: 'enable-calendar-guest-invites',
});

// Forwarding an invitation: event details' and the editor's "Forward
// invitation", offered where a guest cannot add guests, which emails the
// event's .ics from the inbox holding the viewer's copy.
export const enableCalendarInvitationForward = defineFlag({
  key: 'enable-calendar-invitation-forward',
});

// Adding a channel-shared event to your own calendar: the "Add to calendar"
// action on a shared event's mention card. "Download .ics" beside it is not
// gated. The agent's AddSharedCalendarEvent tool reads the same flag.
export const enableCalendarAddSharedEvent = defineFlag({
  key: 'enable-calendar-add-shared-event',
});

// A person's default time zone: the Time zone row in Settings › Calendar,
// the prompt when the device's zone differs, filling an unknown zone from the
// device once, and new events, routines and reminders defaulting to it. Off
// keeps every zone on the device's, as before; the server reads a stored zone
// either way, and nothing stores one while this is off.
export const enableCalendarTimeZoneSetting = defineFlag({
  key: 'enable-calendar-time-zone-setting',
});

// Sharing a personal tag with the team: the "Share with team" action on
// personal tags in Settings › Tags, and the prompt that merges into an
// existing team label when the names collide. The backend endpoints ship
// ungated, so flipping this off only hides the entry point.
export const enableTagTeamSharing = defineFlag({
  key: 'enable-tag-team-sharing',
});

// Redesigned desktop Chat sections and phone section tabs.
export const enableChatSidebarSections = defineFlag({
  key: 'enable-chat-sidebar-sections',
});

// Channel and Chat section Notification Settings (All messages, Messages
// involving me, Nothing, Custom) beside Mute, in place of Only @mentions.
export const enableChannelNotificationSettings = defineFlag({
  key: 'enable-channel-notification-settings',
});

// Notification settings for one agent session (Everything, Only when it
// needs me, Custom, Nothing) in its row, title and phone menus.
export const enableAgentSessionNotificationSettings = defineFlag({
  key: 'enable-agent-session-notification-settings',
});

// Opt-in vertical resizing for desktop Chat sections. Keep it off in development
// too so sections use their natural height unless PostHog or a local override enables it.
export const enableChatSidebarSectionResize = defineFlag({
  key: 'enable-chat-sidebar-section-resize',
});

// Desktop channel gutter: a bell toggle opening a list of what was unread when
// the channel opened, each entry held until it is marked done. Macro staff
// first.
export const enableChannelNotificationGutter = defineFlag({
  key: 'enable-channel-notification-gutter',
});

// Manual and smart channel labels, including their queries and drag/drop UI.
export const enableChannelTags = defineFlag({
  key: 'enable-channel-tags',
});

// The Chat view's Threads tab: channel threads filtered by conversation.
export const enableChannelThreadsPreview = defineFlag({
  key: 'enable-channel-threads-preview',
});

// The "Activity" section in the entity side panel: the entity's recent
// activity timeline from the GraphQL activity log (who did what, when).
// Purely additive — when off, the section never mounts and no activity
// query is issued.
export const enableEntityActivitySection = defineFlag({
  key: 'enable-entity-activity-section',
});

// The Activity view: the user's own activity feed from the GraphQL activity
// log, replacing the retired soup/notification-derived timeline. Gates the
// view (the /activity route redirects to the inbox when off) and its
// sidebar entry.
export const enableActivityFeed = defineFlag({
  key: 'enable-activity-feed',
});

/**
 * Notifications a person, agent or script writes with
 * `macro.notifications.send`: their "Agent pings" setting. The notification
 * service refuses to send while the same flag is off for the sender.
 */
export const enableAgentNotifications = defineFlag({
  key: 'enable-agent-notifications',
});

// Keep navigation numbers off in every environment while unread counts are
// being investigated. Unread dots continue to use the subscription.
export const enableNavigationUnreadCounts = defineFlag({
  env: 'ENABLE_NAVIGATION_UNREAD_COUNTS',
  default: false,
});

// Agents home: pending updates from coding agents shown as a stack under the
// new-chat composer, and the Open PRs section in the Agents sidebar.
export const enableAgentUpdates = defineFlag({
  key: 'enable-agent-updates',
});

/** Enables Universal Input in Command K and mobile Search. */
export const enableUniversalInput = defineFlag({
  key: 'enable-universal-input',
});

// Private conversations with agent personas. On in dev; there is no PostHog
// flag. Override with VITE_ENABLE_AGENT_DMS.
export const ENABLE_AGENT_DMS = defineFlag({
  env: 'ENABLE_AGENT_DMS',
  default: DEV_MODE_ENV,
}).enabled;

// The built-in @cursor mention, using the mentioning user's own Cursor account.
// Account setup is checked after the mention; this flag controls discovery.
export const enableCursorAgents = defineFlag({
  key: 'enable-cursor-agents',
});

// Codex composer choices.
export const enableCodexAgents = defineFlag({
  key: 'enable-codex-agents',
});

// Macro's built-in routine templates (Sort my inbox, Morning brief, ...): the
// desktop preview, Discover library, and New routine's Templates section.
export const enableRoutineStarterTemplates = defineFlag({
  key: 'enable-routine-starter-templates',
});

// Routines AI picks for the user from the catalog: sidebar cards, the
// Routines page and onboarding's last step. The scheduler checks the same
// PostHog flag before it reads mail or generates, so with it off there are
// none to show.
export const enableRoutineSuggestions = defineFlag({
  key: 'enable-routine-suggestions',
});

// New routine drafts in the background: the dialog shows the draft's progress,
// it keeps going after the dialog closes, and a toast says when it is ready.
// Off, the dialog waits on the blocking draft request as before. The
// background routes must be deployed before this turns on.
export const enableRoutineBackgroundDrafts = defineFlag({
  key: 'enable-routine-background-drafts',
});

// Suggestions: the For you feed of proactive suggestions. The backend gates every
// suggestions route on the same PostHog flag.
export const enableSuggestions = defineFlag({
  key: 'enable-suggestions',
});

// Event triggers (Macro and GitHub events). The server checks the same key per
// routine owner, on save and before each run, so follow PostHog even in
// development.
export const enableEventRoutines = defineFlag({
  key: 'enable-event-routines',
});

// The "Email labeled" routine trigger. The server checks the same key per
// routine owner, on save and before each run.
export const enableEmailLabeledTrigger = defineFlag({
  key: 'enable-email-labeled-trigger',
});

// The "Task is due" and "Task starts" routine triggers. The server checks the
// same key per routine owner, on save and before each run.
export const enableTaskDateTriggers = defineFlag({
  key: 'enable-task-date-triggers',
});

// The Recent view: the touched-by-me feed (everything the viewer mutated,
// newest own-touch first). Gates the view (the route redirects to the inbox
// when off) and its sidebar entry.
export const enableRecentView = defineFlag({
  key: 'enable-recent-view',
});

/**
 * The in-browser PowerPoint editor (`block-pptx`). Off shows uploaded
 * `.pptx` files as before: download only.
 */
export const enablePptxEditor = defineFlag({
  key: 'enable-pptx-editor',
});

/**
 * New shared presentations share slide text as rich text (collaborative
 * format 2), so people typing in one text box merge character by character.
 * Every version of the app since this flag reads format 2; nothing writes
 * it while this is off. Off everywhere, dev included, until the reading
 * versions are deployed and older tabs have aged out (format-1-only tabs
 * refuse format-2 presentations rather than misread them).
 */
export const officeCrdtPptxText = defineFlag({
  key: 'office-crdt-pptx-text',
});

/**
 * New PowerPoint presentations from the create menus (Launcher, a project's
 * New menu, and the mobile create sheet). Needs the editor too. Off by
 * default everywhere, dev included, until the blank-deck flow is ready to
 * show.
 */
export const enablePptxCreate = defineFlag({
  key: 'enable-pptx-create',
});

/**
 * The in-browser Photoshop editor (`block-psd`). Off shows uploaded `.psd`
 * and `.psb` files for download only, and hides creating them. On in dev;
 * deployed environments follow PostHog.
 */
export const enablePsdEditor = defineFlag({
  key: 'enable-psd-editor',
});

/**
 * The in-browser Figma file viewer (`block-fig`). Off shows uploaded `.fig`
 * files as before: download only.
 */
export const enableFigViewer = defineFlag({
  key: 'enable-fig-viewer',
});

/**
 * Artifacts (`block-artifact`): HTML pages agents publish as Macro items,
 * shown in Macro's frame. Off shows an artifact as unavailable. The backend
 * reads the same key before creating or saving one. On in dev; deployed
 * environments follow PostHog.
 */
export const enableArtifacts = defineFlag({
  key: 'enable-artifacts',
});

/**
 * The in-browser Illustrator editor (`block-ai`) and creating `.ai`
 * documents. Off shows uploaded `.ai` files as before: download only. On in
 * dev; deployed environments follow PostHog.
 */
export const enableAiEditor = defineFlag({
  key: 'enable-ai-editor',
});

/**
 * Slides (`block-canvas`): New deck in the create menus, a canvas's Slides
 * view, and importing Claude decks. Off keeps a canvas on its board, as
 * before, and refuses deck imports; Claude design canvases still import.
 */
export const enableSlides = defineFlag({
  key: 'enable-slides',
});

/**
 * Automatic in-app feature tours on desktop views (`features/tours`).
 */
export const enableInAppTours = defineFlag({
  key: 'enable-in-app-tours',
});

/**
 * Personal WhatsApp linked devices: the External tab, pairing, adding chats
 * to Macro and sharing them by mention in channels. The only rollout gate;
 * the backend always serves the routes.
 */
export const enableWhatsappLinked = defineFlag({
  key: 'enable-whatsapp-linked',
});

/**
 * Asks iOS app users for an App Store rating after a successful action
 * (`lib/core/mobile/appReview.ts`). Off in dev too, until PostHog turns it
 * on: Apple shows the prompt at most three times a year, so an ask spent on
 * a development build is one a real moment can't use.
 */
export const enableIosAppReviewPrompt = defineFlag({
  key: 'enable-ios-app-review-prompt',
});

/**
 * Passwords v1: the `/passwords` route and its rail and dock entries (which
 * also need a team). The backend evaluates the same key.
 */
export const enablePasswords = defineFlag({
  key: 'enable-passwords-v1',
});

/**
 * The reviewed Asana import (`ImportFromAsana`), still being rolled out. Off
 * everywhere, dev included, until PostHog turns it on: the backend gates the
 * same key (`ImportSource::rollout_flag`). While it is off the Tasks import
 * card keeps handing Asana to the agent.
 */
export const enableAsanaImport = defineFlag({
  key: 'enable-asana-import',
});

/**
 * The ClickUp import: its row in the tasks import dialog. The backend refuses
 * ImportFromClickup with the same key off. Off everywhere, dev included,
 * until a real ClickUp workspace has been imported.
 */
export const enableClickupImport = defineFlag({
  key: 'enable-clickup-import',
});

/**
 * A task or project date without a time, held at 00:00 UTC, is that calendar
 * day for every viewer: the app reads it as that day, writes whole days that
 * way, and sends its time zone so lists compare them by the viewer's day. Off
 * keeps today's instants.
 */
export const enableWholeDayDates = defineFlag({
  key: 'enable-whole-day-dates',
});

/**
 * Devtools for Macro staff: flag overrides, logs, the cache, engines, native
 * calls and captures. Read it through `useDevtoolsAllowed`: when PostHog
 * turns the flag on, the user also needs the admin panel permission.
 *
 * Not overridable: a local override would open devtools without the
 * permission, or turn it off with no devtools left to turn it back on.
 */
export const enableDevtools = defineFlag({
  key: 'enable-devtools',
  overridable: false,
});
