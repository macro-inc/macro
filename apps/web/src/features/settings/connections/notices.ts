import { t } from '@app/lib/i18n';
import type { CatalogApp, Connector } from '@queries/connectors';
import type {
  CatalogNoticeKind,
  ConnectorNoticeKind,
} from '@service-cognition/generated/schemas';
import { match } from 'ts-pattern';

/** What the catalog tells the user about a connection or a catalog app. */
export type NoticeKind = ConnectorNoticeKind | CatalogNoticeKind;

/**
 * A notice on a row: its kind, and the catalog's text for it when it has one
 * (otherwise the kind's default text). It never names a source.
 */
export type RowNotice<Kind extends NoticeKind = NoticeKind> = {
  kind: Kind;
  message?: string;
};

/** A connection's notices: an outage, a nudge to reconnect, a forced reconnect. */
export type ConnectionNotice = RowNotice<ConnectorNoticeKind>;

/** The notices the server sent for a connection, none when it sent none. */
export function connectionNotices(connector: Connector): ConnectionNotice[] {
  return (connector.notices ?? []).map((notice) => ({
    kind: notice.kind,
    message: notice.message ?? undefined,
  }));
}

/**
 * A catalog app's notices: the server's, or for an app that can't be
 * connected and came without one, the default for that.
 */
export function catalogNotices(
  entry: Pick<CatalogApp, 'availability' | 'notices'>
): RowNotice[] {
  const notices = (entry.notices ?? []).map((notice) => ({
    kind: notice.kind,
    message: notice.message ?? undefined,
  }));
  if (notices.length > 0) return notices;
  return entry.availability === 'unavailable' ? [{ kind: 'unavailable' }] : [];
}

/** The connection no longer works until it is connected again. */
export function mustReconnect(notices: readonly RowNotice[]): boolean {
  return notices.some((notice) => notice.kind === 'mustReconnect');
}

/** Connecting again is what the notices ask for (a nudge or a must). */
export function reconnectAsked(notices: readonly RowNotice[]): boolean {
  return notices.some(
    (notice) =>
      notice.kind === 'mustReconnect' || notice.kind === 'upgradeAvailable'
  );
}

/** What a notice says about `app`: the catalog's text, else the default. */
export function noticeText(notice: RowNotice, app: string): string {
  if (notice.message?.trim()) return notice.message;
  return match(notice.kind)
    .with('outage', () => t('settingsIntegrations.noticeOutage', { app }))
    .with('upgradeAvailable', () =>
      t('settingsIntegrations.noticeUpgradeAvailable', { app })
    )
    .with('mustReconnect', () =>
      t('settingsIntegrations.noticeMustReconnect', { app })
    )
    .with('unavailable', () =>
      t('settingsIntegrations.noticeUnavailable', { app })
    )
    .exhaustive();
}

/**
 * Why a catalog app can't be connected, as its status word; `undefined` when
 * it can be. An app down for an outage is "Temporarily unavailable", any
 * other "Unavailable".
 */
export function catalogStatusLabel(
  entry: Pick<CatalogApp, 'availability' | 'notices'>
): string | undefined {
  if (entry.availability === 'available') return undefined;
  const outage = (entry.notices ?? []).some(
    (notice) => notice.kind === 'outage'
  );
  return outage
    ? t('settingsIntegrations.statusTemporarilyUnavailable')
    : t('settingsIntegrations.statusUnavailable');
}
