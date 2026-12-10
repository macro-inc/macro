/**
 * Minimum team role required for a CRM capability. Team members are
 * view-only at the platform level (the backend maps member → View access
 * on companies), so the configurable range is admin (default) vs owner.
 */
export type CrmPermissionRole = 'admin' | 'owner';

export type CrmPermissions = {
  /** Who can change the deal stage set in CRM settings. */
  editStages: CrmPermissionRole;
  /** Who can move deals out of a closed stage. */
  moveClosedDeals: CrmPermissionRole;
  /** Who can delete (hide) CRM records. */
  deleteRecords: CrmPermissionRole;
};

export type TeamCrmSavedView = {
  id: string;
  name: string;
  /** Serialized CRM view state (see crm/saved-views). */
  config: unknown;
  createdBy?: string;
  createdAt?: string;
};

export const DEFAULT_CRM_CURRENCY = 'USD';

export const CRM_CURRENCIES = [
  'USD',
  'EUR',
  'GBP',
  'CAD',
  'AUD',
  'JPY',
  'CHF',
  'CNY',
  'INR',
  'BRL',
  'MXN',
  'SGD',
  'HKD',
  'NZD',
  'SEK',
  'NOK',
  'DKK',
  'ZAR',
  'AED',
  'KRW',
  'PLN',
  'CZK',
  'ILS',
  'SAR',
  'TRY',
  'THB',
  'IDR',
  'MYR',
  'PHP',
  'TWD',
  'VND',
] as const;

export type TeamCrmConfig = {
  permissions?: CrmPermissions;
  teamViews?: TeamCrmSavedView[];
  /** Team view applied by default when a member opens the Customers view. */
  defaultTeamViewId?: string;
  /** Whether email sync keeps personal addresses (gmail.com etc.) out. */
  excludePersonalEmails?: boolean;
  /** Currency code new deals start with unless a row specifies another. */
  defaultCurrency?: string;
};

/**
 * Field-wise partial update of the shared config. Omitted fields keep
 * their current values; `null` clears `defaultTeamViewId`; `teamViews`
 * replaces the whole list. Pass a function for `teamViews` to derive the
 * new list from a fresh server read at execution time. Mutations are serialized
 * (shared scope), so queued updates include the previous committed write even
 * when its response could not enter the cache. A failed read prevents the PUT.
 */
export type TeamCrmConfigPatch = {
  permissions?: Partial<CrmPermissions>;
  teamViews?:
    | TeamCrmSavedView[]
    | ((current: TeamCrmSavedView[]) => TeamCrmSavedView[]);
  defaultTeamViewId?: string | null;
  excludePersonalEmails?: boolean;
  defaultCurrency?: string;
};

export const DEFAULT_CRM_PERMISSIONS: CrmPermissions = {
  editStages: 'admin',
  moveClosedDeals: 'admin',
  deleteRecords: 'admin',
};

export type CrmTeamRole = 'owner' | 'admin' | 'member';

export function roleSatisfies(
  role: CrmTeamRole | undefined,
  required: CrmPermissionRole
): boolean {
  if (role === 'owner') return true;
  return role === 'admin' && required === 'admin';
}
