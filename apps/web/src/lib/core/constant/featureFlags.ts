import { analytics } from '@app/lib/analytics';
import { z } from 'zod';

/**
 * This constant reflects whether the app is running locally: under the Vite
 * dev server with hot reload (`just run_local`, `bun run dev`), or as the
 * bundle `just stack` builds, which sets `VITE_LOCAL_ONLY` so a headless
 * stack gets the same local-only flags, routes and tools.
 *
 * @returns true in bun run dev and `just stack` bundles, false otherwise
 *
 * Distinct from `import.meta.env.DEV` (true under vite serve *and* local-backend
 * static bundles, including test builds) and `DEV_MODE_ENV` (true whenever
 * MODE=development, including dev.macro.com).
 */
export const LOCAL_ONLY =
  !!import.meta.hot || import.meta.env.VITE_LOCAL_ONLY === 'true';

const parseBooleanOverride = (value: unknown): boolean | undefined =>
  value === 'true' ? true : value === 'false' ? false : undefined;

/**
 * Reads a `VITE_<flagName>` env override. Returns `undefined` when unset, so
 * callers can fall through to PostHog rather than forcing the flag off.
 */
export function getFeatureFlagOverride(flagName: string): boolean | undefined {
  return parseBooleanOverride(import.meta.env[`VITE_${flagName}`]);
}

export function resolveFeatureFlag(
  flagName: string,
  defaultValue: boolean
): boolean {
  return getFeatureFlagOverride(flagName) ?? defaultValue;
}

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
  key: string;
  env?: string;
  default?: boolean;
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

/** PostHog-backed flag. Read with `useFeatureFlag` or `isFeatureEnabled`. */
export type RemoteFlag = {
  key: string;
  override: boolean | undefined;
};

export type Flag = EnvFlag | RemoteFlag;

function envOverride(env: string | undefined): boolean | undefined {
  return env === undefined ? undefined : getFeatureFlagOverride(env);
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

// Read once: the env-only flags export `.enabled` when this module loads, so
// a later change could reach only some flags. It applies after a reload.
const loadedOverrides = readStoredFlagOverrides();
const flagEntries: FlagEntry[] = [];

/** Every flag `defineFlag` has defined, in definition order. */
export function listFlags(): readonly FlagEntry[] {
  return flagEntries;
}

/**
 * Define a feature flag. Pass `key` for PostHog, or `env` (and no `key`)
 * for env-only. `env` is the name after `VITE_`, e.g. `'ENABLE_FOO'`.
 *
 * `default` is used when env is unset. A new flag is usually on in dev:
 * `DEV_MODE_ENV` for env-only, `onInDev` (`DEV_MODE_ENV || undefined`) for
 * remote. One that stays off in dev says why in a comment. Omitted, an
 * env-only flag is `false` and a remote flag defers to PostHog.
 *
 * A local override (set in devtools, kept in localStorage) wins over env and
 * `default`, unless the flag is `overridable: false`.
 *
 * Remote: `useFeatureFlag(flag)` or `isFeatureEnabled(flag)`.
 * Env-only: `isFeatureEnabled(flag)` only.
 */
export function defineFlag(config: RemoteFlagConfig): RemoteFlag;
export function defineFlag(config: EnvFlagConfig): EnvFlag;
export function defineFlag(config: RemoteFlagConfig | EnvFlagConfig): Flag {
  const id = config.key !== undefined ? config.key : config.env;
  const overridable = config.overridable ?? true;
  const entry: FlagEntry = {
    id,
    kind: config.key !== undefined ? 'remote' : 'env',
    key: config.key,
    env: config.env,
    default: config.default,
    envOverride: envOverride(config.env),
    localOverride:
      overridable && Object.hasOwn(loadedOverrides, id)
        ? loadedOverrides[id]
        : undefined,
    overridable,
  };
  flagEntries.push(entry);

  const decided = entry.localOverride ?? entry.envOverride ?? entry.default;
  if (config.key !== undefined) return { key: config.key, override: decided };
  return { enabled: decided ?? false };
}

/** Opt into the carousel create menu; otherwise use the detailed launcher. */
export const enableCarouselCreateMenu = defineFlag({
  key: 'enable-carousel-create-menu',
  env: 'ENABLE_CAROUSEL_CREATE_MENU',
});

// Translation stays opt-in, including local development, until its rollout is enabled.
export const enableMessageTranslation = defineFlag({
  key: 'enable-message-translation',
  env: 'ENABLE_MESSAGE_TRANSLATION',
});

/**
 * Imperative snapshot. A local, env or `default` override wins. Otherwise
 * PostHog, or `false` if flags have not loaded or the key is unknown.
 */
export function isFeatureEnabled(flag: Flag): boolean {
  if ('key' in flag) {
    if (flag.override !== undefined) {
      return flag.override;
    }
    return analytics.posthog.isFeatureEnabled(flag.key) ?? false;
  }
  return flag.enabled;
}

/**
 * Imperative snapshot that tells "off" from "not answered yet": `undefined`
 * until PostHog has an answer for the flag. Env/`default` override wins.
 */
export function featureFlagAnswer(flag: RemoteFlag): boolean | undefined {
  if (flag.override !== undefined) return flag.override;
  return analytics.posthog.isFeatureEnabled(flag.key);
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

const onInDev = DEV_MODE_ENV || undefined;

/** Controls appearance editing only; saved icons and colors remain visible. */
export const enableEntityAppearance = defineFlag({
  key: 'enable-entity-appearance',
  env: 'ENABLE_ENTITY_APPEARANCE',
  default: onInDev,
});

/** Browser-style window tabs in the macOS and Linux desktop apps; each tab holds a split layout. */
export const enableDesktopTabs = defineFlag({
  key: 'enable-desktop-tabs',
  env: 'ENABLE_DESKTOP_TABS',
  default: onInDev,
});

/**
 * Agent teammates: team admins invite an AI agent, with its own account and
 * Macro computer, from Settings → Team → Members.
 */
export const enableAgentTeammates = defineFlag({
  key: 'enable-agent-teammates',
  env: 'ENABLE_AGENT_TEAMMATES',
  default: DEV_MODE_ENV || undefined,
});

/**
 * The teammate sidebar's People pane: who an agent teammate knows, read from
 * its computer through the harness for its owner. The harness checks the
 * same key (`crates/platform/config/feature_flags`) and answers 404 when it is off.
 */
export const enableTeammatePeople = defineFlag({
  key: 'enable-teammate-people',
  env: 'ENABLE_TEAMMATE_PEOPLE',
  default: DEV_MODE_ENV || undefined,
});

/**
 * Auto in the agent composer's mode switch: the agent harness picks Chat or
 * Code per prompt. Macro employees only; the backend checks the same key.
 */
export const enableComposerAutoMode = defineFlag({
  key: 'enable-composer-auto-mode',
  env: 'ENABLE_COMPOSER_AUTO_MODE',
  default: onInDev,
});

/**
 * Lets people choose the agent and model new conversations start on, in Agent
 * settings and from the model selector's card. Off, saved defaults are ignored.
 */
export const enableConversationDefaults = defineFlag({
  key: 'enable-conversation-defaults',
  env: 'ENABLE_CONVERSATION_DEFAULTS',
  default: onInDev,
});

/** Shows the Reviews shortcut in Tasks; copied Reviews links remain accessible. */
export const enableTasksReviews = defineFlag({
  key: 'enable-tasks-reviews',
  env: 'ENABLE_TASKS_REVIEWS',
  default: onInDev,
});

/**
 * Sends a new session's first prompt on its create. A harness that predates
 * `promptActionId` and `promptAttachments` ignores them, duplicating the
 * prompt bubble and dropping its files, so deployed environments stay off
 * until that harness is live; local stacks build both together.
 */
export const enableFirstPromptOnCreate = defineFlag({
  key: 'enable-first-prompt-on-create',
  env: 'ENABLE_FIRST_PROMPT_ON_CREATE',
  default: LOCAL_ONLY || undefined,
});

/**
 * Per-agent permissions over the SDK methods an agent's programs call:
 * Settings → Agents → Permissions and the chat cards (approvals, blocked
 * programs, ShowPermissions, ChangePermissions proposals). The harness and
 * DSS read the same key from PostHog per person, so every app, local stacks
 * included, follows PostHog too. VITE_ENABLE_AGENT_PERMISSIONS=true forces
 * it on (the API still answers only people PostHog has on).
 */
export const enableAgentPermissions = defineFlag({
  key: 'enable-agent-permissions',
  env: 'ENABLE_AGENT_PERMISSIONS',
});

/** Gantt is visible in local previews; deployed apps retain the remote rollout. */
export const enableGantt = defineFlag({
  key: 'enable-gantt',
  env: 'ENABLE_GANTT',
  default: LOCAL_ONLY || undefined,
});

/** Tree layout in Tasks: each subtask nests under its parent task. */
export const enableTaskTree = defineFlag({
  key: 'enable-task-tree',
  env: 'ENABLE_TASK_TREE',
  default: onInDev,
});

/** Tasks list and tree: choose, resize and reorder the property columns. */
export const enableTaskColumns = defineFlag({
  key: 'enable-task-columns',
  env: 'ENABLE_TASK_COLUMNS',
  default: onInDev,
});

/**
 * Redesigned Drive workspace (unified My Drive hierarchy, List/Grid/Columns
 * views, inline rename and folder creation, Shared with me provenance, Trash,
 * and undoable moves/deletes). Visible in local previews; deployed apps defer
 * to PostHog. Override with VITE_ENABLE_DRIVE_REDESIGN.
 */
export const enableDriveRedesign = defineFlag({
  key: 'enable-drive-redesign',
  env: 'ENABLE_DRIVE_REDESIGN',
  default: LOCAL_ONLY || undefined,
});

/**
 * Unified project containers in Drive and Projects: projects appear in Drive,
 * can nest inside folders, contain documents and subfolders in a Files tab,
 * and support per-item parent-access inheritance restrictions in the Share
 * modal. Visible in local previews; deployed apps defer to PostHog. Override
 * with VITE_ENABLE_PROJECT_FOLDERS.
 */
export const enableProjectFolders = defineFlag({
  key: 'enable-project-folders',
  env: 'ENABLE_PROJECT_FOLDERS',
  default: LOCAL_ONLY || undefined,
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
// dedicated DSS sync socket; deploy DSS before enabling. Local env override supported.
export const syncViaGateway = defineFlag({
  key: 'sync-via-gateway',
  env: 'SYNC_VIA_GATEWAY',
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
 * PDF. On in development; deployed environments defer to PostHog.
 */
export const enableDocxEditor = defineFlag({
  key: 'enable-docx-editor',
  env: 'ENABLE_DOCX_EDITOR',
  default: DEV_MODE_ENV || undefined,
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
// name searches. Companies and Macro users remain searchable. Off until
// PostHog enables it; override with VITE_DISABLE_CRM_CONTACT_SEARCH.
export const disableCrmContactSearch = defineFlag({
  key: 'disable-crm-contact-search',
  env: 'DISABLE_CRM_CONTACT_SEARCH',
});

// Stores each contact's `GraphqlContact.lists` in the local cache. Off in dev
// too: a server without the field refuses any read that selects it, so this
// waits for the server to ship it. Override with VITE_ENABLE_CONTACT_LISTS.
export const enableContactLists = defineFlag({
  key: 'enable-contact-lists',
  env: 'ENABLE_CONTACT_LISTS',
});

// In a tab without the local cache, reads the people typed text names from the
// whole directory (`GraphqlUser.contactsNamedBy`) instead of the exact-name
// scan of the first 2,000 contacts. Off in dev too: a server without the field
// refuses any read that selects it, so this waits for the server to ship it.
// Override with VITE_ENABLE_NAMED_CONTACT_SEARCH.
export const enableNamedContactSearch = defineFlag({
  key: 'enable-named-contact-search',
  env: 'ENABLE_NAMED_CONTACT_SEARCH',
});

// No dev override: the server requires this same remote flag before accepting writes.
export const enableCrmMemberAccessChanges = defineFlag({
  key: 'enable-crm-member-access-changes',
});

// Stay off until all ingestion and Team email reader binaries support exceptions.
// No dev default or local override: the server independently requires this flag.
export const enableCrmThreadExclusions = defineFlag({
  key: 'enable-crm-thread-exclusions',
});

// Default off in dev and local too; authoring requires the matching server gate.
export const enableCrmSelectiveEmailContribution = defineFlag({
  key: 'enable-crm-selective-email-contribution',
  env: 'ENABLE_CRM_SELECTIVE_EMAIL_CONTRIBUTION',
});

// Internal rollout only. Keep off in dev until every privacy reader and cache
// transition ships; the server also refuses authoring during the staged rollout.
export const enableCrmPrivateRecords = defineFlag({
  key: 'enable-crm-private-records',
});

// No dev override: the server requires this same remote flag before merging.
export const enableCrmMerge = defineFlag({
  key: 'enable-crm-merge',
});

// Off in every environment until all servers preserve phone rows during merges and cleanup.
export const enableCrmPhoneNumbers = defineFlag({
  key: 'enable-crm-phone-numbers',
  env: 'ENABLE_CRM_PHONE_NUMBERS',
});

// Company collections are paused until ready; preserve stored lists while off.
export const enableCrmLists = defineFlag({
  key: 'enable-crm-lists',
  env: 'ENABLE_CRM_LISTS',
  default: false,
});

/** Prefill the editable Source property from contextual task actions. */
export const enableTaskSourceProperty = defineFlag({
  key: 'enable-task-source-property',
  env: 'ENABLE_TASK_SOURCE_PROPERTY',
  default: onInDev,
});

/**
 * Start Date on tasks and projects: the Start and Due pills and their own
 * pickers, the details row, the composers, and the range in list cells and
 * board cards.
 */
export const enableTaskStartDate = defineFlag({
  key: 'enable-task-start-date',
  env: 'ENABLE_TASK_START_DATE',
  default: onInDev,
});

/**
 * Time tracking on tasks: the Time pill and its entries, the running timer,
 * and Time logged wherever task properties show. The backend refuses time
 * writes under the same key.
 */
export const enableTimeTracking = defineFlag({
  key: 'enable-time-tracking',
  env: 'ENABLE_TIME_TRACKING',
  default: onInDev,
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
  env: 'ENABLE_GOOGLE_DRIVE_IMPORT',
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
  env: 'ENABLE_ATTIO_IMPORT',
});

/** Task-composer template selection, authoring, and saved-draft recovery. */
export const enableTaskTemplates = defineFlag({
  key: 'enable-task-templates',
  env: 'ENABLE_TASK_TEMPLATES',
  default: onInDev,
});

export const enableProjectTemplates = defineFlag({
  key: 'enable-project-templates',
  env: 'ENABLE_PROJECT_TEMPLATES',
  default: onInDev,
});

// Mail's search field takes over the list header while searching, lists
// recent searches, and keeps the rows on screen while results load; on phones
// it adds a search page to the Email list.
export const enableEmailWideSearch = defineFlag({
  key: 'enable-email-wide-search',
  env: 'ENABLE_EMAIL_WIDE_SEARCH',
  default: onInDev,
});

// The Focus tab in Mail: signal threads the email focus worker classified as
// worth the owner's attention. The worker reads this same flag for each inbox
// owner and classifies only theirs, so a rollout step changes both together.
export const enableEmailFocus = defineFlag({
  key: 'enable-email-focus',
  env: 'ENABLE_EMAIL_FOCUS',
  default: onInDev,
});

// Draft reply in Mail: a thread's reply row writes an AI reply to its latest
// message as a saved draft, and Settings → Email can have Focus threads
// drafted ahead of time. The email service reads the same flag per person.
export const enableEmailDraftReply = defineFlag({
  key: 'enable-email-draft-reply',
  env: 'ENABLE_EMAIL_DRAFT_REPLY',
  default: onInDev,
});

export const enableHistoryComponent = defineFlag({
  key: 'enable-history-component',
  env: 'ENABLE_HISTORY_COMPONENT',
  default: onInDev,
});

// Continue with Microsoft on sign-up, sign-in and the onboarding work step,
// including the Outlook connect that follows a Microsoft sign-up.
export const enableMicrosoftSignup = defineFlag({
  key: 'enable-microsoft-signup',
  env: 'ENABLE_MICROSOFT_SIGNUP',
  default: onInDev,
});

/**
 * Typed search in the Search view: operators in its field with their
 * suggestions and tips, and the phone's operator pills. Off, the Search view
 * filters from its filter row and phone Search by its category pills.
 */
export const enableSearchOperators = defineFlag({
  key: 'enable-search-operators',
  env: 'ENABLE_SEARCH_OPERATORS',
  default: onInDev,
});

export const enableInboxNotifiedSort = defineFlag({
  key: 'enable-inbox-notified-sort',
  env: 'ENABLE_INBOX_NOTIFIED_SORT',
  default: onInDev,
});

/** Serves calendar reads from the normalized cache. */
export const enableGraphqlCalendar = defineFlag({
  key: 'enable-graphql-calendar',
  env: 'ENABLE_GRAPHQL_CALENDAR',
  default: DEV_MODE_ENV || undefined,
});

/**
 * Fills the cache through one streamed response per pass instead of the paged
 * backfill. Off, or on a host that cannot stream (an
 * older native build), the paged backfill runs as before.
 */
export const enableStreamedCacheSync = defineFlag({
  key: 'enable-streamed-cache-sync',
  env: 'ENABLE_STREAMED_CACHE_SYNC',
  default: onInDev,
});

/**
 * Independent emergency stop. Any true env/PostHog source wins, so a local
 * override could not turn it off: it takes none.
 */
export const disableBrowserTursoCache = defineFlag({
  key: 'disable-browser-turso-cache',
  env: 'DISABLE_BROWSER_TURSO_CACHE',
  overridable: false,
});

// Env is enable-space; PostHog key is disable-space. Invert at the call site.
export const enableAutoUpdateUiOverride = getFeatureFlagOverride(
  'ENABLE_AUTO_UPDATE_UI'
);
export const disableAutoUpdateUi = defineFlag({
  key: 'disable-auto-update-ui',
});

export function isAutoUpdateUiEnabled(): boolean {
  if (enableAutoUpdateUiOverride !== undefined) {
    return enableAutoUpdateUiOverride;
  }
  return !isFeatureEnabled(disableAutoUpdateUi);
}

// Calendar event search UI: the Search view's Calendar type (and calendar
// rows) plus the in-calendar keyword search. PostHog-gated with a dev-mode
// default; override with VITE_ENABLE_CALENDAR_SEARCH_UI.
export const enableCalendarSearchUi = defineFlag({
  key: 'enable-calendar-search-ui',
  env: 'ENABLE_CALENDAR_SEARCH_UI',
  default: onInDev,
});

export function isCalendarSearchUiEnabled(): boolean {
  return isFeatureEnabled(enableCalendarSearchUi);
}

// Team out of office: the calendar side panel's "Team out of office" section
// and the read-only teammate absence chips on the grid. Purely additive: when
// off, the section never mounts and no team out-of-office query is issued.
// PostHog-gated with a dev-mode default; override with
// VITE_ENABLE_CALENDAR_TEAM_OOO.
export const enableCalendarTeamOoo = defineFlag({
  key: 'enable-calendar-team-ooo',
  env: 'ENABLE_CALENDAR_TEAM_OOO',
  default: onInDev,
});

// Tasks on the calendar: the side panel's Tasks section (my open tasks, soonest
// due first) and a flag on each task's due day in the all-day row, month and
// agenda. Purely additive: when off, the section never mounts and no task
// query is issued. Read together with enable-task-start-date.
export const enableCalendarTasks = defineFlag({
  key: 'enable-calendar-tasks',
  env: 'ENABLE_CALENDAR_TASKS',
  default: onInDev,
});

// Read-only team calendar projections; the server separately controls rollout.
export const enableCalendarTeamSharing = defineFlag({
  key: 'enable-calendar-team-sharing',
  env: 'ENABLE_CALENDAR_TEAM_SHARING',
  default: onInDev,
});

// A guest adding guests: the event details "Add guests" action and the
// composer's add-only guest editing. The invite endpoints enforce the
// organizer's policy unflagged, so this only hides the entry points.
// PostHog-gated with a dev-mode default; override with
// VITE_ENABLE_CALENDAR_GUEST_INVITES.
export const enableCalendarGuestInvites = defineFlag({
  key: 'enable-calendar-guest-invites',
  env: 'ENABLE_CALENDAR_GUEST_INVITES',
  default: onInDev,
});

// Forwarding an invitation: event details' and the editor's "Forward
// invitation", offered where a guest cannot add guests, which emails the
// event's .ics from the inbox holding the viewer's copy. On in dev only until
// a real send has passed on dev; there is no PostHog flag yet, so it stays off
// in production. Override with VITE_ENABLE_CALENDAR_INVITATION_FORWARD.
export const enableCalendarInvitationForward = defineFlag({
  key: 'enable-calendar-invitation-forward',
  env: 'ENABLE_CALENDAR_INVITATION_FORWARD',
  default: onInDev,
});

// Adding a channel-shared event to your own calendar: the "Add to calendar"
// action on a shared event's mention card. On in dev only until a real Google
// import has passed on dev; there is no PostHog flag yet, so it stays off in
// production. "Download .ics" beside it is not gated. Override with
// VITE_ENABLE_CALENDAR_ADD_SHARED_EVENT. The agent's AddSharedCalendarEvent
// tool reads the server switch ENABLE_CALENDAR_ADD_SHARED_EVENT instead.
export const enableCalendarAddSharedEvent = defineFlag({
  key: 'enable-calendar-add-shared-event',
  env: 'ENABLE_CALENDAR_ADD_SHARED_EVENT',
  default: onInDev,
});

// A person's default time zone: the Time zone row in Settings › Calendar,
// the prompt when the device's zone differs, filling an unknown zone from the
// device once, and new events, routines and reminders defaulting to it. Off
// keeps every zone on the device's, as before; the server reads a stored zone
// either way, and nothing stores one while this is off. PostHog-gated with a
// dev-mode default; override with VITE_ENABLE_CALENDAR_TIME_ZONE_SETTING.
export const enableCalendarTimeZoneSetting = defineFlag({
  key: 'enable-calendar-time-zone-setting',
  env: 'ENABLE_CALENDAR_TIME_ZONE_SETTING',
  default: onInDev,
});

// Sharing a personal tag with the team: the "Share with team" action on
// personal tags in Settings › Tags, and the prompt that merges into an
// existing team label when the names collide. The backend endpoints ship
// ungated, so flipping this off only hides the entry point. PostHog-gated
// with a dev-mode default; override with VITE_ENABLE_TAG_TEAM_SHARING.
export const enableTagTeamSharing = defineFlag({
  key: 'enable-tag-team-sharing',
  env: 'ENABLE_TAG_TEAM_SHARING',
  default: onInDev,
});

// Redesigned desktop Chat sections and phone section tabs. On in development;
// deployed environments defer to PostHog. Override with VITE_ENABLE_CHAT_SIDEBAR_SECTIONS.
export const enableChatSidebarSections = defineFlag({
  key: 'enable-chat-sidebar-sections',
  env: 'ENABLE_CHAT_SIDEBAR_SECTIONS',
  default: onInDev,
});

// Channel and Chat section Notification Settings (All messages, Messages
// involving me, Nothing, Custom) beside Mute, in place of Only @mentions. On in
// development; deployed environments defer to PostHog. Override with
// VITE_ENABLE_CHANNEL_NOTIFICATION_SETTINGS.
export const enableChannelNotificationSettings = defineFlag({
  key: 'enable-channel-notification-settings',
  env: 'ENABLE_CHANNEL_NOTIFICATION_SETTINGS',
  default: onInDev,
});

// Notification settings for one agent session (Everything, Only when it
// needs me, Custom, Nothing) in its row, title and phone menus. On in
// development; deployed environments defer to PostHog. Override with
// VITE_ENABLE_AGENT_SESSION_NOTIFICATION_SETTINGS.
export const enableAgentSessionNotificationSettings = defineFlag({
  key: 'enable-agent-session-notification-settings',
  env: 'ENABLE_AGENT_SESSION_NOTIFICATION_SETTINGS',
  default: onInDev,
});

// Opt-in vertical resizing for desktop Chat sections. Keep it off in development
// too so sections use their natural height unless PostHog or a local override enables it.
export const enableChatSidebarSectionResize = defineFlag({
  key: 'enable-chat-sidebar-section-resize',
  env: 'ENABLE_CHAT_SIDEBAR_SECTION_RESIZE',
});

// Desktop channel gutter: a bell toggle opening a list of what was unread when
// the channel opened, each entry held until it is marked done.
// On in development; deployed environments defer to PostHog (Macro staff
// first).
export const enableChannelNotificationGutter = defineFlag({
  key: 'enable-channel-notification-gutter',
  env: 'ENABLE_CHANNEL_NOTIFICATION_GUTTER',
  default: onInDev,
});

// Manual and smart channel labels, including their queries and drag/drop UI.
// Off until PostHog enables them; override with VITE_ENABLE_CHANNEL_TAGS.
export const enableChannelTags = defineFlag({
  key: 'enable-channel-tags',
  env: 'ENABLE_CHANNEL_TAGS',
});

// The Chat view's Threads tab: channel threads filtered by conversation.
// On in development; PostHog decides elsewhere. Override with
// VITE_ENABLE_CHANNEL_THREADS_PREVIEW.
export const enableChannelThreadsPreview = defineFlag({
  key: 'enable-channel-threads-preview',
  env: 'ENABLE_CHANNEL_THREADS_PREVIEW',
  default: onInDev,
});

// The "Activity" section in the entity side panel: the entity's recent
// activity timeline from the GraphQL activity log (who did what, when).
// Purely additive — when off, the section never mounts and no activity
// query is issued. PostHog-gated with a dev-mode default; override with
// VITE_ENABLE_ENTITY_ACTIVITY_SECTION.
export const enableEntityActivitySection = defineFlag({
  key: 'enable-entity-activity-section',
  env: 'ENABLE_ENTITY_ACTIVITY_SECTION',
  default: onInDev,
});

// The agent session side panel's live list of what the agent did, read from
// the activity log. Off means the section never mounts and no activity query
// is issued. PostHog-gated with a dev-mode default; override with
// VITE_ENABLE_AGENT_SESSION_ACTIVITY.
export const enableAgentSessionActivity = defineFlag({
  key: 'enable-agent-session-activity',
  env: 'ENABLE_AGENT_SESSION_ACTIVITY',
  default: onInDev,
});

// The Activity view: the user's own activity feed from the GraphQL activity
// log, replacing the retired soup/notification-derived timeline. Gates the
// view (the /activity route redirects to the inbox when off) and its
// sidebar entry. PostHog-gated with a dev-mode default; override with
// VITE_ENABLE_ACTIVITY_FEED.
export const enableActivityFeed = defineFlag({
  key: 'enable-activity-feed',
  env: 'ENABLE_ACTIVITY_FEED',
  default: onInDev,
});

/**
 * Notifications a person, agent or script writes with
 * `macro.notifications.send`: their "Agent pings" setting. The notification
 * service refuses to send while the same flag is off for the sender. On only
 * on a local stack, where that service is on for everyone; a deployment asks
 * PostHog on both sides. Override with VITE_ENABLE_AGENT_NOTIFICATIONS.
 */
export const enableAgentNotifications = defineFlag({
  key: 'enable-agent-notifications',
  env: 'ENABLE_AGENT_NOTIFICATIONS',
  default: LOCAL_ONLY || undefined,
});

// Keep navigation numbers off in every environment while unread counts are
// being investigated. Unread dots continue to use the subscription.
export const enableNavigationUnreadCounts = defineFlag({
  env: 'ENABLE_NAVIGATION_UNREAD_COUNTS',
  default: false,
});

// Agents home: pending updates from coding agents shown as a stack under the
// new-chat composer, and the Open PRs section in the Agents sidebar.
// Override with VITE_ENABLE_AGENT_UPDATES.
export const enableAgentUpdates = defineFlag({
  key: 'enable-agent-updates',
  env: 'ENABLE_AGENT_UPDATES',
  default: onInDev,
});

/** Enables Universal Input in Command K and mobile Search. */
export const enableUniversalInput = defineFlag({
  key: 'enable-universal-input',
  env: 'ENABLE_UNIVERSAL_INPUT',
  default: DEV_MODE_ENV || import.meta.env.DEV || undefined,
});

// Private conversations with agent personas. On in dev; there is no PostHog
// flag. Override with VITE_ENABLE_AGENT_DMS.
export const ENABLE_AGENT_DMS = defineFlag({
  env: 'ENABLE_AGENT_DMS',
  default: DEV_MODE_ENV,
}).enabled;

// The built-in @cursor mention, using the mentioning user's own Cursor account.
// Account setup is checked after the mention; this flag controls discovery.
// Override with VITE_ENABLE_CURSOR_AGENTS.
export const enableCursorAgents = defineFlag({
  key: 'enable-cursor-agents',
  env: 'ENABLE_CURSOR_AGENTS',
  default: onInDev,
});

// Codex composer choices. Override with VITE_ENABLE_CODEX_AGENTS.
export const enableCodexAgents = defineFlag({
  key: 'enable-codex-agents',
  env: 'ENABLE_CODEX_AGENTS',
});

// Macro's built-in routine templates (Sort my inbox, Morning brief, ...): the
// desktop preview, Discover library, and New routine's Templates section.
// Shared templates follow enable-routine-sharing.
export const enableRoutineStarterTemplates = defineFlag({
  key: 'enable-routine-starter-templates',
  env: 'ENABLE_ROUTINE_STARTER_TEMPLATES',
  default: onInDev,
});

// Routines AI picks for the user from the catalog: sidebar cards, the
// Routines page and onboarding's last step. The scheduler checks the same
// PostHog flag before it reads mail or generates, so with it off there are
// none to show.
export const enableRoutineSuggestions = defineFlag({
  key: 'enable-routine-suggestions',
  env: 'ENABLE_ROUTINE_SUGGESTIONS',
  default: onInDev,
});

// New routine drafts in the background: the dialog shows the draft's progress,
// it keeps going after the dialog closes, and a toast says when it is ready.
// Off, the dialog waits on the blocking draft request as before. The
// background routes must be deployed before this turns on.
export const enableRoutineBackgroundDrafts = defineFlag({
  key: 'enable-routine-background-drafts',
  env: 'ENABLE_ROUTINE_BACKGROUND_DRAFTS',
  default: onInDev,
});

// Suggestions: the For you feed of proactive suggestions. The backend gates every
// suggestions route on the same PostHog flag.
export const enableSuggestions = defineFlag({
  key: 'enable-suggestions',
  env: 'ENABLE_SUGGESTIONS',
  default: onInDev,
});

// Templates are not ready for general use. Follow PostHog even in development
// so the UI and the server's per-user rollout agree.
export const enableRoutineSharing = defineFlag({
  key: 'enable-routine-sharing',
  env: 'ENABLE_ROUTINE_SHARING',
});

// Event triggers (Macro and GitHub events). The server checks the same key per
// routine owner, on save and before each run, so follow PostHog even in
// development.
export const enableEventRoutines = defineFlag({
  key: 'enable-event-routines',
  env: 'ENABLE_EVENT_ROUTINES',
});

// The "Email labeled" routine trigger. The server checks the same key per
// routine owner, on save and before each run, and turns it on in development
// while PostHog has no such flag; so does this default.
export const enableEmailLabeledTrigger = defineFlag({
  key: 'enable-email-labeled-trigger',
  env: 'ENABLE_EMAIL_LABELED_TRIGGER',
  default: onInDev,
});

// The "Task is due" and "Task starts" routine triggers. The server checks the
// same key per routine owner, on save and before each run, and turns it on in
// development while PostHog has no such flag; so does this default.
export const enableTaskDateTriggers = defineFlag({
  key: 'enable-task-date-triggers',
  env: 'ENABLE_TASK_DATE_TRIGGERS',
  default: onInDev,
});

// The Recent view: the touched-by-me feed (everything the viewer mutated,
// newest own-touch first). Gates the view (the route redirects to the inbox
// when off) and its sidebar entry. PostHog-gated with a dev-mode default;
// override with VITE_ENABLE_RECENT_VIEW.
export const enableRecentView = defineFlag({
  key: 'enable-recent-view',
  env: 'ENABLE_RECENT_VIEW',
  default: onInDev,
});

/**
 * The in-browser PowerPoint editor (`block-pptx`). Off shows uploaded
 * `.pptx` files as before: download only. On in dev; deployed environments
 * follow PostHog.
 */
export const enablePptxEditor = defineFlag({
  key: 'enable-pptx-editor',
  env: 'ENABLE_PPTX_EDITOR',
  default: onInDev,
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
  env: 'OFFICE_CRDT_PPTX_TEXT',
});

/**
 * New PowerPoint presentations from the create menus (Launcher, a project's
 * New menu, and the mobile create sheet). Needs the editor too. Off by
 * default everywhere, dev included, until the blank-deck flow is ready to
 * show: PostHog decides; `VITE_ENABLE_PPTX_CREATE=true` turns it on locally.
 */
export const enablePptxCreate = defineFlag({
  key: 'enable-pptx-create',
  env: 'ENABLE_PPTX_CREATE',
});

/**
 * The in-browser Photoshop editor (`block-psd`). Off shows uploaded `.psd`
 * and `.psb` files for download only, and hides creating them. On in dev;
 * deployed environments follow PostHog.
 */
export const enablePsdEditor = defineFlag({
  key: 'enable-psd-editor',
  env: 'ENABLE_PSD_EDITOR',
  default: onInDev,
});

/**
 * The in-browser Figma file viewer (`block-fig`). Off shows uploaded `.fig`
 * files as before: download only. On in dev; deployed environments follow
 * PostHog.
 */
export const enableFigViewer = defineFlag({
  key: 'enable-fig-viewer',
  env: 'ENABLE_FIG_VIEWER',
  default: onInDev,
});

/**
 * Artifacts (`block-artifact`): HTML pages agents publish as Macro items,
 * shown in Macro's frame. Off shows an artifact as unavailable. The backend
 * reads the same key before creating or saving one. On in dev; deployed
 * environments follow PostHog.
 */
export const enableArtifacts = defineFlag({
  key: 'enable-artifacts',
  env: 'ENABLE_ARTIFACTS',
  default: onInDev,
});

/**
 * The in-browser Illustrator editor (`block-ai`) and creating `.ai`
 * documents. Off shows uploaded `.ai` files as before: download only. On in
 * dev; deployed environments follow PostHog.
 */
export const enableAiEditor = defineFlag({
  key: 'enable-ai-editor',
  env: 'ENABLE_AI_EDITOR',
  default: onInDev,
});

/**
 * Slides (`block-canvas`): New deck in the create menus, a canvas's Slides
 * view, and importing Claude decks. Off keeps a canvas on its board, as
 * before, and refuses deck imports; Claude design canvases still import. On
 * in dev; deployed environments follow PostHog.
 */
export const enableSlides = defineFlag({
  key: 'enable-slides',
  env: 'ENABLE_SLIDES',
  default: onInDev,
});

/**
 * Automatic in-app feature tours on desktop views (`features/tours`). Follows
 * PostHog everywhere, including the local dev server; set
 * VITE_ENABLE_IN_APP_TOURS=true to turn tours on locally.
 */
export const enableInAppTours = defineFlag({
  key: 'enable-in-app-tours',
  env: 'ENABLE_IN_APP_TOURS',
});

/**
 * Personal WhatsApp linked devices: the External tab, pairing, adding chats
 * to Macro and sharing them by mention in channels. The only rollout gate;
 * the backend always serves the routes. Follows PostHog everywhere; override
 * locally with VITE_ENABLE_WHATSAPP_LINKED=true.
 */
export const enableWhatsappLinked = defineFlag({
  key: 'enable-whatsapp-linked',
  env: 'ENABLE_WHATSAPP_LINKED',
});

/**
 * Asks iOS app users for an App Store rating after a successful action
 * (`lib/core/mobile/appReview.ts`). Off in dev too, until PostHog turns it
 * on: Apple shows the prompt at most three times a year, so an ask spent on
 * a development build is one a real moment can't use. Override locally with
 * VITE_ENABLE_IOS_APP_REVIEW_PROMPT=true.
 */
export const enableIosAppReviewPrompt = defineFlag({
  key: 'enable-ios-app-review-prompt',
  env: 'ENABLE_IOS_APP_REVIEW_PROMPT',
});

/**
 * Passwords v1: the `/passwords` route and its rail and dock entries (which
 * also need a team). The backend evaluates the same key. On only for local
 * stacks; hosted dev and production follow the remote PostHog flag. Override
 * locally with VITE_ENABLE_PASSWORDS=true.
 */
export const enablePasswords = defineFlag({
  key: 'enable-passwords-v1',
  env: 'ENABLE_PASSWORDS',
  default: LOCAL_ONLY || undefined,
});

/**
 * The reviewed Asana import (`ImportFromAsana`), still being rolled out. Off
 * everywhere, dev included, until PostHog turns it on: the backend gates the
 * same key (`ImportSource::rollout_flag`). While it is off the Tasks import
 * card keeps handing Asana to the agent.
 */
export const enableAsanaImport = defineFlag({
  key: 'enable-asana-import',
  env: 'ENABLE_ASANA_IMPORT',
});

/**
 * The ClickUp import: its row in the tasks import dialog. The backend refuses
 * ImportFromClickup with the same key off. Off everywhere, dev included,
 * until a real ClickUp workspace has been imported; follows PostHog. Override
 * locally with VITE_ENABLE_CLICKUP_IMPORT=true.
 */
export const enableClickupImport = defineFlag({
  key: 'enable-clickup-import',
  env: 'ENABLE_CLICKUP_IMPORT',
});

/**
 * A task or project date without a time, held at 00:00 UTC, is that calendar
 * day for every viewer: the app reads it as that day, writes whole days that
 * way, and sends its time zone so lists compare them by the viewer's day. Off
 * keeps today's instants.
 */
export const enableWholeDayDates = defineFlag({
  key: 'enable-whole-day-dates',
  env: 'ENABLE_WHOLE_DAY_DATES',
  default: onInDev,
});

/**
 * The third-party integrations outage notice, on Agents and at the top of
 * Settings → Integrations, while our main connector provider (Pipedream) is
 * down. Off by default everywhere, dev
 * included, so PostHog alone turns it on and off without a deploy. Override
 * locally with VITE_PIPEDREAM_OUTAGE_BANNER=true.
 */
export const pipedreamOutageBanner = defineFlag({
  key: 'pipedream-outage-banner',
  env: 'PIPEDREAM_OUTAGE_BANNER',
});

/**
 * ConnectV2: a user's third-party apps come from the connector service and
 * Macro's own integrations only (no Pipedream catalog, no native overlays).
 * The server applies it to what a user has and what the catalog lists; the
 * web reads it only through `useConnectV2Enabled` in lib/queries/connectors
 * to lay out Settings → Integrations. Off by default; PostHog turns it on.
 * Override locally with VITE_CONNECT_V2=true.
 */
export const connectV2 = defineFlag({
  key: 'connect-v2',
  env: 'CONNECT_V2',
});

/**
 * Devtools for Macro staff: flag overrides, logs, the cache, engines, native
 * calls and captures. Read it through `useDevtoolsAllowed`: when PostHog
 * turns the flag on, the user also needs the admin panel permission. Dev mode
 * and VITE_ENABLE_DEVTOOLS=true (for a preview build) turn devtools on for
 * every user of that build.
 *
 * Not overridable: a local override would open devtools without the
 * permission, or turn it off with no devtools left to turn it back on.
 */
export const enableDevtools = defineFlag({
  key: 'enable-devtools',
  env: 'ENABLE_DEVTOOLS',
  default: onInDev,
  overridable: false,
});
