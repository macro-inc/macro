import type { AiUsageSnapshot } from '../../../src/lib/service-clients/service-auth/ai-billing-types';
import type { Link } from '../../../src/lib/service-clients/service-email/generated/schemas/link';
import type { ListLabelsResponse } from '../../../src/lib/service-clients/service-email/generated/schemas/listLabelsResponse';
import type { ListChannelNotificationSettingsResponse } from '../../../src/lib/service-clients/service-notification/generated/schemas/listChannelNotificationSettingsResponse';
import type { ListSectionNotificationSettingsResponse } from '../../../src/lib/service-clients/service-notification/generated/schemas/listSectionNotificationSettingsResponse';
import type { CalendarOccurrenceResponse } from '../../../src/lib/service-clients/service-storage/generated/schemas/calendarOccurrenceResponse';
import { accounts, EMAIL, identity, USER_ID } from './mail';

const link: Link = {
  id: accounts[0].id,
  macro_id: USER_ID,
  email_address: EMAIL,
  fusionauth_user_id: 'fixture-user',
  is_primary: true,
  is_own: true,
  provider: 'GMAIL',
  is_sync_active: true,
  sync_status: 'UP_TO_DATE',
  needs_reauth: false,
  needs_calendar_permission: false,
  calendar_disabled: false,
  has_calendar_data: false,
  photo_url: null,
  settings: { signature: null },
  created_at: '2025-01-01T00:00:00Z',
  updated_at: '2025-01-01T00:00:00Z',
};
// A free account with nothing used, so billing surfaces stay quiet.
const aiBilling: AiUsageSnapshot = {
  tier: 'free',
  unlimited: false,
  payer: USER_ID,
  can_manage_billing: false,
  seats: 1,
  period_start: '2025-01-01T00:00:00Z',
  period_end: '2025-02-01T00:00:00Z',
  included_cents: 0,
  used_cents: 0,
  credits_consumed_cents: 0,
  credit_balance_cents: 0,
  overage_enabled: false,
  overage_limit_cents: 0,
  overage_charged_cents: 0,
  overage_suspended: false,
  uncovered_cents: 0,
  remaining_cents: 0,
};
// No channel or section has notification settings, so every channel uses the defaults.
const CHANNEL_NOTIFICATION_SETTINGS: ListChannelNotificationSettingsResponse = {
  channels: [],
};
const SECTION_NOTIFICATION_SETTINGS: ListSectionNotificationSettingsResponse = {
  sections: [],
};
// The fixture inbox has no labels of its own, so Mail rows show none.
const EMAIL_LABELS: ListLabelsResponse = { labels: [] };
// The fixture user has no calendar events. The app reads occurrences over
// REST when the calendar cache cannot answer in time, or to check first sync.
const CALENDAR_OCCURRENCES: CalendarOccurrenceResponse = {
  hasMore: false,
  items: [],
  syncStatus: 'ready',
};
const name = { id: USER_ID, first_name: 'Offline', last_name: 'Fixture' };

/** Empty, unrelated app-chrome resources. Unlisted requests remain errors. */
export const bootstrapResponses = new Map<
  string,
  { body: unknown; status?: number }
>([
  ['GET /auth/user/legacy_user_permissions', { body: identity }],
  ['GET /auth/user/me', { body: { user_id: USER_ID, permissions: [] } }],
  ['GET /auth/user/language', { body: { language: null } }],
  ['GET /auth/system-status', { body: { status: 'operational' } }],
  ['GET /auth/ai-billing/summary', { body: aiBilling }],
  ['GET /auth/user/name', { body: name }],
  ['POST /auth/user/get_names_with_email', { body: { names: [name] } }],
  ['POST /auth/user/profile_pictures', { body: { pictures: [] } }],
  ['GET /auth/team', { body: {}, status: 404 }],
  ['GET /auth/team/user/invites', { body: { invites: [] } }],
  ['GET /auth/cursor-api-key', { body: { registered: false } }],
  ['GET /auth/link/email/providers', { body: { gmail: true, outlook: false } }],
  [
    'GET /auth/link/github/status',
    { body: { reauthentication_required: false } },
  ],
  ['GET /email/email/links', { body: { links: [link] } }],
  ['POST /email/email/links/health-check', { body: {} }],
  ['GET /email/email/labels', { body: EMAIL_LABELS }],
  ['GET /calendar/calendars', { body: { calendars: [] } }],
  // The fixture user has saved no calendar time zone; the app saves the
  // device's.
  ['GET /calendar/time-zone', { body: { askToUpdate: false } }],
  ['PUT /calendar/time-zone', { body: { askToUpdate: false } }],
  ['GET /dss/calendar-events', { body: CALENDAR_OCCURRENCES }],
  // The fixture user has saved no booking settings.
  ['GET /calendar/scheduling/settings', { body: {}, status: 404 }],
  // A stored zone, so the app has none to fill in, and no prompt to change it.
  [
    'GET /calendar/time-zone',
    {
      body: {
        askToUpdate: false,
        timeZone: { timeZone: 'UTC', source: 'setting' },
      },
    },
  ],
  ['GET /contacts/contacts', { body: { contacts: [] } }],
  ['GET /dss/bots', { body: [] }],
  ['GET /dss/agents', { body: [] }],
  ['GET /dss/harnesses', { body: [] }],
  ['GET /dss/harnesses/directory', { body: [] }],
  ['GET /dss/forms/accessible', { body: [] }],
  ['GET /dss/databases', { body: [] }],
  ['POST /dss/databases/starter', { body: {}, status: 403 }],
  ['GET /dss/documents/system_skills', { body: { skills: [] } }],
  ['GET /dss/properties/definitions', { body: [] }],
  ['GET /dss/properties/tags', { body: [] }],
  ['GET /dss/call/active', { body: { calls: [] } }],
  ['GET /dss/call/meetings/active', { body: { meetings: [] } }],
  ['GET /dss/instructions', { body: {}, status: 404 }],
  ['GET /dss/crm/settings', { body: {}, status: 403 }],
  // The fixture user has no team, so the CRM access proof names none.
  ['GET /dss/crm/member-access', { body: { allowed: false, team_id: null } }],
  ['GET /dss/crm/contacts', { body: { contacts: [] } }],
  [
    'POST /agent-harness/agent-models/load',
    { body: { models: [], status: 'unsupported' } },
  ],
  [
    'POST /agent-harness/agent-capabilities/discover',
    { body: { configOptions: [] } },
  ],
  ['POST /agent-harness/agent-sessions/warm', { body: {} }],
  ['GET /cognition/connectors', { body: [] }],
  ['GET /cognition/onboarding/prompts', { body: { dismissed: [] } }],
  ['GET /cognition/import/state', { body: { runs: [], entities: [] } }],
  [
    'GET /scheduled-action/suggestions',
    {
      body: {
        counts: { done: 0, failed: 0, open: 0, running: 0 },
        suggestions: [],
      },
    },
  ],
  ['POST /scheduled-action/suggestions/seen', { body: {} }],
  ['GET /scheduled-action/scheduled-actions', { body: [] }],
  ['GET /scheduled-action/scheduled-actions/catalog', { body: [] }],
  ['GET /scheduled-action/scheduled-actions/draft-jobs', { body: [] }],
  [
    'GET /scheduled-action/scheduled-actions/suggestions',
    { body: { status: 'none', suggestions: [] } },
  ],
  [
    'GET /notification/user_notifications/preferences',
    { body: { disabled_types: [] } },
  ],
  ['GET /notification/unsubscribe', { body: [] }],
  [
    'GET /notification/notification_settings/channels',
    { body: CHANNEL_NOTIFICATION_SETTINGS },
  ],
  [
    'GET /notification/notification_settings/agent_sessions',
    { body: { sessions: [] } },
  ],
  [
    'GET /notification/notification_settings/sections',
    { body: SECTION_NOTIFICATION_SETTINGS },
  ],
  ['POST /dss/items/soup', { body: { items: [], next_cursor: null } }],
  ['POST /dss/items/soup/ast', { body: { items: [], next_cursor: null } }],
]);
