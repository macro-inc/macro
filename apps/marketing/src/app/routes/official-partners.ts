export type OfficialPartnerStatus = 'applied' | 'accepted' | 'suspended';

export type OfficialPartner = {
  name: string;
  organization: string;
  status: OfficialPartnerStatus;
};

const STORAGE_KEY = 'macro:partner-portal:v1';
const COOKIE = 'macro_official_partners';
const STATUSES = new Set<OfficialPartnerStatus>([
  'applied',
  'accepted',
  'suspended',
]);

function isStatus(value: unknown): value is OfficialPartnerStatus {
  return (
    typeof value === 'string' && STATUSES.has(value as OfficialPartnerStatus)
  );
}

function isOfficialPartner(value: unknown): value is OfficialPartner {
  if (!value || typeof value !== 'object') return false;
  const row = value as OfficialPartner;
  return (
    typeof row.name === 'string' &&
    typeof row.organization === 'string' &&
    isStatus(row.status)
  );
}

function rowsFrom(value: unknown): OfficialPartner[] | null {
  if (!Array.isArray(value) || !value.every(isOfficialPartner)) return null;
  return value.map((partner) => ({
    name: partner.name,
    organization: partner.organization,
    status: partner.status,
  }));
}

function readStoredPartners(): OfficialPartner[] | null {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed: unknown = JSON.parse(raw);
    if (!parsed || typeof parsed !== 'object' || !('partners' in parsed)) {
      return null;
    }
    return rowsFrom((parsed as { partners: unknown }).partners);
  } catch {
    return null;
  }
}

function readCookiePartners(): OfficialPartner[] | null {
  const prefix = `${COOKIE}=`;
  const entry = document.cookie
    .split('; ')
    .find((part) => part.startsWith(prefix));
  if (!entry) return null;
  try {
    const parsed: unknown = JSON.parse(
      decodeURIComponent(entry.slice(prefix.length))
    );
    return rowsFrom(parsed);
  } catch {
    return null;
  }
}

/**
 * Partners from this browser. localStorage is the app on this origin; the
 * cookie is the same list written for the marketing site on another port.
 */
export function readOfficialPartners(): OfficialPartner[] | null {
  return readStoredPartners() ?? readCookiePartners();
}
