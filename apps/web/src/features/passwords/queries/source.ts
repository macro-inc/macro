import { SERVER_HOSTS } from '@core/constant/servers';
import { fetchWithToken } from '@core/util/fetchWithToken';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { statusError } from '@core/util/safeFetch';
import { sleep } from '@core/util/sleep';
import { Telemetry } from '@macro-inc/observability';
import type { PasswordActivity as ActivityDto } from '@service-storage/generated/schemas/passwordActivity';
import type { PasswordCreateFolderBody } from '@service-storage/generated/schemas/passwordCreateFolderBody';
import { PasswordErrorCode } from '@service-storage/generated/schemas/passwordErrorCode';
import type { PasswordFolder as FolderDto } from '@service-storage/generated/schemas/passwordFolder';
import type { PasswordFolderBody } from '@service-storage/generated/schemas/passwordFolderBody';
import type { PasswordGrant as GrantDto } from '@service-storage/generated/schemas/passwordGrant';
import type { PasswordImportBatch } from '@service-storage/generated/schemas/passwordImportBatch';
import type { PasswordImportBatchResult } from '@service-storage/generated/schemas/passwordImportBatchResult';
import type { PasswordItemMetadata } from '@service-storage/generated/schemas/passwordItemMetadata';
import type { PasswordMatchNames } from '@service-storage/generated/schemas/passwordMatchNames';
import type { PasswordMoveFolderBody } from '@service-storage/generated/schemas/passwordMoveFolderBody';
import type { PasswordPatchItem } from '@service-storage/generated/schemas/passwordPatchItem';
import type { PasswordRevealBody } from '@service-storage/generated/schemas/passwordRevealBody';
import type { PasswordRevealed } from '@service-storage/generated/schemas/passwordRevealed';
import type { PasswordShareBody } from '@service-storage/generated/schemas/passwordShareBody';
import type { PasswordTotpBody } from '@service-storage/generated/schemas/passwordTotpBody';
import type { PasswordTotpCode } from '@service-storage/generated/schemas/passwordTotpCode';
import type { PasswordUsername } from '@service-storage/generated/schemas/passwordUsername';
import type { PasswordVersion as VersionDto } from '@service-storage/generated/schemas/passwordVersion';
import type { PasswordWriteItem } from '@service-storage/generated/schemas/passwordWriteItem';
import { queryOptions } from '@tanstack/solid-query';
import { err, ok, type Result } from 'neverthrow';
import type {
  ImportBatchResult,
  ImportRequestFailure,
  PasswordFailure,
  PasswordResult,
  PasswordSource,
} from '../context/passwords-context';
import type {
  PasswordFolder,
  PasswordGrant,
  PasswordItem,
} from '../core/types';
import { passwordKeys } from './keys';

function metadata(item: PasswordItemMetadata): PasswordItem {
  return {
    ...item,
    url: item.url ?? null,
    folderId: item.folderId ?? null,
    lastUsedAt: item.lastUsedAt ?? null,
    credentialUse: item.credentialUse ?? null,
    cardBrand: item.cardBrand ?? null,
  };
}

/**
 * List and folder reads: an unreachable gateway reads as offline, and a
 * service that answered 503 as unavailable.
 */
const readError = async (response: Response) =>
  gatewayError(response.status) ??
  unavailableError(response.status) ??
  statusError(response.status);

/** A read that finished after the viewer's account or session changed. */
class PasswordScopeChangedError extends Error {
  constructor() {
    super('Passwords viewer changed');
  }
}

function folder(dto: FolderDto): PasswordFolder {
  return { id: dto.id, name: dto.name, parentId: dto.parentId ?? null };
}

/**
 * Busy retries outlast one vault write holding the team lock (about a second
 * under load): the jittered waits add up to between 1.5 and 4.5 seconds.
 */
export const BUSY_RETRIES = 4;
const BUSY_BACKOFF_MS = 200;
/** Jittered exponential wait before busy retry number `retries`. */
export function busyDelay(retries: number): number {
  return BUSY_BACKOFF_MS * 2 ** retries * (0.5 + Math.random());
}

/**
 * The team's first save sets its vault up. If that takes longer than the
 * server waits, the save answers `vault_setting_up` and the server finishes
 * in the background: resend the same request (same operation id) a few times,
 * waiting between 7 and 21 seconds in all.
 */
export const SETTING_UP_RETRIES = 3;
const SETTING_UP_BACKOFF_MS = 2000;
/** Jittered exponential wait before setting-up retry number `retries`. */
export function settingUpDelay(retries: number): number {
  return SETTING_UP_BACKOFF_MS * 2 ** retries * (0.5 + Math.random());
}

function failure(codes: readonly string[]): PasswordFailure {
  if (codes.includes(PasswordErrorCode.folder_missing)) return 'folderMissing';
  if (codes.includes(PasswordErrorCode.vault_not_provisioned))
    return 'notProvisioned';
  if (codes.includes(PasswordErrorCode.vault_setting_up)) return 'settingUp';
  if (
    codes.includes(PasswordErrorCode.vault_setup_failed) ||
    codes.includes(PasswordErrorCode.vault_needs_recovery)
  )
    return 'vaultFailed';
  if (codes.includes('NETWORK_ERROR')) return 'unreachable';
  if (
    codes.includes(PasswordErrorCode.vault_unavailable) ||
    codes.includes(SERVICE_UNAVAILABLE)
  )
    return 'serviceUnavailable';
  return 'failed';
}

/** A gateway that could not reach the service (502, 504): no answer, as offline. */
function gatewayError(status: number) {
  return [502, 504].includes(status)
    ? { code: 'NETWORK_ERROR' as const, message: 'Unreachable' }
    : undefined;
}

/**
 * A 503 the app could read came from the service, not the gateway: the
 * gateway's own 503 carries no CORS headers, so the browser rejects it and
 * the fetch fails as no answer.
 */
const SERVICE_UNAVAILABLE = 'SERVICE_UNAVAILABLE';
function unavailableError(status: number) {
  return status === 503
    ? ({ code: SERVICE_UNAVAILABLE, message: 'Service unavailable' } as const)
    : undefined;
}

/** A thrown list or folder read that got no answer from Macro. */
export function isUnreachable(error: unknown): boolean {
  return thrownResultErrorHasCode(error, 'NETWORK_ERROR');
}

/** A thrown list or folder read the service answered with 503. */
export function isServiceUnavailable(error: unknown): boolean {
  return thrownResultErrorHasCode(error, SERVICE_UNAVAILABLE);
}

/** The viewer changed: the request was dropped and must not be retried. */
const SCOPE_CHANGED = 'SCOPE_CHANGED';

/**
 * Why a batch request failed, and whether to send it again: no answer, a busy
 * vault (after the request's own busy retries) or a server error are worth
 * resending; a rejected request would fail the same way.
 */
function importFailure(codes: readonly string[]): ImportRequestFailure {
  const has = (code: string) => codes.includes(code);
  if (has('NETWORK_ERROR')) return { retryable: true, reason: 'unreachable' };
  if (
    has(PasswordErrorCode.vault_busy) ||
    has(PasswordErrorCode.vault_setting_up)
  )
    return { retryable: true, reason: 'busy' };
  if (
    has('SERVER_ERROR') ||
    has(SERVICE_UNAVAILABLE) ||
    has(PasswordErrorCode.vault_unavailable)
  )
    return { retryable: true, reason: 'server_error' };
  if (has(SCOPE_CHANGED))
    return { retryable: false, reason: 'account_changed' };
  if (
    has(PasswordErrorCode.vault_not_provisioned) ||
    has(PasswordErrorCode.vault_setup_failed) ||
    has(PasswordErrorCode.vault_needs_recovery)
  )
    return { retryable: false, reason: 'not_provisioned' };
  if (has(PasswordErrorCode.invalid_request))
    return { retryable: false, reason: 'invalid' };
  return { retryable: false, reason: 'refused' };
}

/**
 * The viewer the source serves. `signal` aborts when that viewer's account or
 * session changes, so a request waiting on a session refresh is never replayed
 * for the next viewer.
 */
/** The team's items, metadata only; the vault shares this cache entry. */
export function passwordItemsQueryOptions(
  scopeKey: string,
  source: Pick<PasswordSource, 'list'>
) {
  return queryOptions({
    queryKey: passwordKeys.items(scopeKey).queryKey,
    queryFn: () => source.list(),
    reconcile: 'id',
  });
}

export type PasswordSourceScope = {
  isCurrent: () => boolean;
  signal: AbortSignal;
};

export function createPasswordSource(
  teamId: string,
  scope: PasswordSourceScope
): PasswordSource {
  const isCurrent = () => !scope.signal.aborted && scope.isCurrent();
  const root = `${SERVER_HOSTS['document-storage-service']}/passwords/teams/${encodeURIComponent(teamId)}`;
  async function request<T extends object>(
    path: string,
    method: string,
    body?: object
  ): PasswordResult<T> {
    return (await requestCodes<T>(path, method, body)).mapErr(failure);
  }
  /**
   * `request`, keeping the error codes: `NETWORK_ERROR` (no answer, or a
   * gateway's 502 or 504), the vault's code, `SERVICE_UNAVAILABLE` (a 503
   * without one), or `SERVER_ERROR` (other 5xx).
   */
  async function requestCodes<T extends object>(
    path: string,
    method: string,
    body?: object
  ): Promise<Result<T, string[]>> {
    const payload = body ? JSON.stringify(body) : undefined;
    return Telemetry.span('passwords.request', async (span) => {
      let retries = 0;
      let settingUpRetries = 0;
      for (;;) {
        // Never send or finish a request for a viewer that has since changed.
        if (!isCurrent()) return err([SCOPE_CHANGED]);
        span.setAttr('retry.count', retries);
        const response = await fetchWithToken<
          T,
          PasswordErrorCode | typeof SERVICE_UNAVAILABLE
        >(`${root}${path}`, {
          method,
          headers: {
            'Content-Type': 'application/json',
            'X-Macro-Passwords': '1',
          },
          body: payload,
          signal: scope.signal,
          retry: { maxTries: 1 },
          trace: { parentSpan: span },
          errorResponseHandler: async (response) => {
            const gateway = gatewayError(response.status);
            if (gateway) return gateway;
            const fallback =
              unavailableError(response.status) ??
              (response.status >= 500
                ? ({ code: 'SERVER_ERROR', message: 'Server error' } as const)
                : statusError(response.status));
            if (![403, 409, 503].includes(response.status)) return fallback;
            const failure: unknown = await response
              .json()
              .catch(() => undefined);
            if (!failure || typeof failure !== 'object' || !('code' in failure))
              return fallback;
            const code = Object.values(PasswordErrorCode).find(
              (code) => code === failure.code
            );
            return code ? { code, message: code } : fallback;
          },
        });
        // A response for a viewer that has since changed is dropped, busy or not.
        if (!isCurrent()) return err([SCOPE_CHANGED]);
        if (
          response.isErr() &&
          retries < BUSY_RETRIES &&
          response.error.some(
            (error) => error.code === PasswordErrorCode.vault_busy
          )
        ) {
          await sleep(busyDelay(retries++));
          continue;
        }
        if (
          response.isErr() &&
          settingUpRetries < SETTING_UP_RETRIES &&
          response.error.some(
            (error) => error.code === PasswordErrorCode.vault_setting_up
          )
        ) {
          span.setAttr('passwords.setting_up.retries', settingUpRetries + 1);
          await sleep(settingUpDelay(settingUpRetries++));
          continue;
        }
        const codes = response.mapErr((errors) =>
          errors.map((error) => error.code)
        );
        // Fixed codes only, never request values.
        if (codes.isErr())
          span.setAttr('passwords.error_code', codes.error.join(','));
        return codes;
      }
    });
  }
  async function action<T extends object>(
    name: string,
    path: string,
    method: string,
    body?: object
  ): PasswordResult<T> {
    return Telemetry.span(name, async () => request<T>(path, method, body));
  }
  /**
   * A code is only known to belong to the period the request started in if
   * the response arrives in that same period. Across a boundary it may be the
   * previous period's code, so ask once more; never publish a code that could
   * already be expired.
   */
  async function currentCode(id: string) {
    // One action trace across the attempts; only the attempt count is recorded.
    return Telemetry.span('passwords.totp_code', async (span) => {
      for (let attempt = 0; attempt < 2; attempt++) {
        span.setAttr('passwords.totp.attempts', attempt + 1);
        const requestedAt = Date.now();
        const result = await span.run(() =>
          request<PasswordTotpCode>(`/items/${id}/totp/code`, 'POST', {})
        );
        if (result.isErr()) return err(result.error);
        const { code, period } = result.value;
        const periodMs = period * 1000;
        const window = Math.floor(requestedAt / periodMs);
        if (Math.floor(Date.now() / periodMs) !== window) continue;
        return ok({
          code,
          period,
          validUntil: new Date((window + 1) * periodMs).toISOString(),
        });
      }
      span.setAttr('passwords.outcome', 'period_boundary');
      return err('failed' as const);
    });
  }
  return {
    async list() {
      if (!isCurrent()) throw new PasswordScopeChangedError();
      const items = await throwOnErr(() =>
        fetchWithToken<PasswordItemMetadata[], typeof SERVICE_UNAVAILABLE>(
          `${root}/items`,
          {
            signal: scope.signal,
            errorResponseHandler: readError,
          }
        )
      );
      if (!isCurrent()) throw new PasswordScopeChangedError();
      return items.map(metadata);
    },
    async matchNames(names) {
      // Spanned by the caller's `passwords.import.duplicates`; names never reach attributes.
      return (
        await request<PasswordItemMetadata[]>('/items/match', 'POST', {
          names,
        } satisfies PasswordMatchNames)
      ).map((items) => items.map(metadata));
    },
    async folders() {
      if (!isCurrent()) throw new PasswordScopeChangedError();
      const folders = await throwOnErr(() =>
        fetchWithToken<FolderDto[], typeof SERVICE_UNAVAILABLE>(
          `${root}/folders`,
          {
            signal: scope.signal,
            errorResponseHandler: readError,
          }
        )
      );
      if (!isCurrent()) throw new PasswordScopeChangedError();
      return folders.map(folder);
    },
    async save(id, version, draft, operationId) {
      return (
        await action<PasswordItemMetadata>(
          id ? 'passwords.update' : 'passwords.create',
          id ? `/items/${id}` : '/items',
          id ? 'PUT' : 'POST',
          {
            name: draft.name,
            kind: draft.kind,
            url: draft.url || null,
            folderId: draft.folderId,
            favorite: draft.favorite,
            // Sharing is set once at creation; later changes go through Share.
            ...(id ? {} : { private: draft.private }),
            // The server refuses an expiry on anything but a card.
            values:
              draft.kind === 'card'
                ? draft.values
                : { ...draft.values, cardExpiry: null },
            expectedVersion: version ?? null,
            operationId,
          } satisfies PasswordWriteItem
        )
      ).map(metadata);
    },
    async move(item, folderId) {
      return (
        await request<PasswordItemMetadata>(`/items/${item.id}`, 'PATCH', {
          name: item.name,
          kind: item.kind,
          url: item.url,
          folderId,
          favorite: item.favorite,
          expectedVersion: item.version,
        } satisfies PasswordPatchItem)
      ).map(metadata);
    },
    async setFavorite(id, favorite) {
      return (
        await action(
          'passwords.favorite',
          `/items/${id}/favorite`,
          favorite ? 'PUT' : 'DELETE'
        )
      ).map(() => undefined);
    },
    async grants(id) {
      return (await request<GrantDto[]>(`/items/${id}/share`, 'GET')).map(
        (grants) =>
          grants.flatMap((grant): PasswordGrant[] => {
            // Human sharing excludes agent access, which has its own controls.
            if (grant.kind !== 'user' && grant.kind !== 'team') return [];
            return [
              { kind: grant.kind, id: grant.id, permission: grant.permission },
            ];
          })
      );
    },
    clearCredentialUse(id) {
      return Telemetry.span('passwords.credential_use.clear', async (span) => {
        span.setAttr('passwords.item_id', id);
        const result = await requestCodes(
          `/items/${id}/credential-use`,
          'DELETE'
        );
        if (result.isErr()) {
          span.setAttr('passwords.error_code', result.error.join(','));
          span.error('passwords.credential_use.clear failed');
        }
        return result.mapErr(failure).map(() => undefined);
      });
    },
    async remove(id) {
      return (await action('passwords.delete', `/items/${id}`, 'DELETE')).map(
        () => undefined
      );
    },
    username(id) {
      return Telemetry.span('passwords.username', async (span) => {
        const result = await requestCodes<PasswordUsername>(
          `/items/${id}/username`,
          'GET'
        );
        if (result.isErr()) {
          span.setAttr('passwords.error_code', result.error.join(','));
          span.error('passwords.username failed');
        }
        return result.mapErr(failure);
      });
    },
    copyUsername(id) {
      return action<PasswordUsername>(
        'passwords.copy_username',
        `/items/${id}/username/copy`,
        'POST'
      );
    },
    reveal(id, version) {
      return action<PasswordRevealed>(
        'passwords.reveal',
        `/items/${id}/reveal`,
        'POST',
        { version } satisfies PasswordRevealBody
      );
    },
    copy(id) {
      return action<PasswordRevealed>(
        'passwords.copy',
        `/items/${id}/copy`,
        'POST',
        {}
      );
    },
    history(id) {
      return request<VersionDto[]>(`/items/${id}/history`, 'GET');
    },
    activity(id) {
      return request<ActivityDto[]>(`/items/${id}/activity`, 'GET');
    },
    async share(id, grants) {
      return (
        await action('passwords.share', `/items/${id}/share`, 'PUT', {
          grants,
        } satisfies PasswordShareBody)
      ).map(() => undefined);
    },
    async createFolder(name, parentId) {
      return Telemetry.span('passwords.folder.create', async (span) => {
        const result = await request<FolderDto>('/folders', 'POST', {
          name,
          parentId,
        } satisfies PasswordCreateFolderBody);
        if (result.isErr()) {
          span.setAttr('passwords.outcome', result.error);
          // Record only the failure category, never the folder name.
          span.error('passwords.folder.create failed');
        }
        return result.map(folder);
      });
    },
    async renameFolder(id, name) {
      return (
        await action<FolderDto>(
          'passwords.folder.rename',
          `/folders/${id}`,
          'PUT',
          { name } satisfies PasswordFolderBody
        )
      ).map(folder);
    },
    async moveFolder(id, parentId) {
      return (
        await action<FolderDto>(
          'passwords.folder.move',
          `/folders/${id}/parent`,
          'PUT',
          { parentId } satisfies PasswordMoveFolderBody
        )
      ).map(folder);
    },
    async deleteFolder(id) {
      return (
        await action('passwords.folder.delete', `/folders/${id}`, 'DELETE')
      ).map(() => undefined);
    },
    async setTotp(id, key) {
      return (
        await request(`/items/${id}/totp`, 'PUT', {
          key,
        } satisfies PasswordTotpBody)
      ).map(() => undefined);
    },
    async removeTotp(id) {
      return (await request(`/items/${id}/totp`, 'DELETE')).map(
        () => undefined
      );
    },
    totp(id) {
      return currentCode(id);
    },
    async importBatch(importId, batch) {
      // Spanned by the caller's `passwords.import`; values never reach attributes.
      return (
        await requestCodes<PasswordImportBatchResult>(
          `/imports/${encodeURIComponent(importId)}/items`,
          'POST',
          batch satisfies PasswordImportBatch
        )
      )
        .mapErr(importFailure)
        .map(
          (result): ImportBatchResult => ({
            targetFolderId: result.targetFolderId ?? null,
            folders: result.folders,
            items: result.items.map((item) => ({
              sourceKey: item.sourceKey,
              outcome: item.outcome,
              errorCode: item.errorCode ?? undefined,
              itemId: item.itemId ?? undefined,
            })),
          })
        );
    },
    async logo(domain) {
      const response = await fetchWithToken<Uint8Array>(
        `${SERVER_HOSTS['image-proxy-service']}/logos?domain=${encodeURIComponent(domain)}`,
        { retry: { maxTries: 1 }, signal: scope.signal }
      );
      if (response.isErr() || !isCurrent()) return err('failed');
      return ok(
        URL.createObjectURL(new Blob([new Uint8Array(response.value)]))
      );
    },
  };
}
