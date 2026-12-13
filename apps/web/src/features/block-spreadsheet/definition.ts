import { defineBlock, type ExtractLoadType, LoadErrors } from '@core/block';
import { lazy } from '@core/util/lazy';
import { catchToResult, type ResultError } from '@core/util/result';
import {
  fetchDocumentLocation,
  invalidateDocumentLocation,
} from '@queries/storage/document-location';
import { fetchSyncDocumentOpenContext } from '@queries/storage/documentLoad/sync-document-context';
import { openOfficeDocument } from '@queries/storage/office-runtime';
import { DocumentContentState } from '@service-storage/generated/schemas/documentContentState';
import { createSyncServiceSource } from '@service-sync/source';
import { err, ok } from 'neverthrow';
import { SpreadsheetBlockSkeleton } from './components/spreadsheet-block-skeleton';

function mapOfficeOpenFailure(errors: readonly ResultError<string>[]) {
  if (
    errors.some(
      (error) => error.code === 'UNAUTHORIZED' || error.code === 'FORBIDDEN'
    )
  ) {
    return LoadErrors.UNAUTHORIZED;
  }
  if (errors.some((error) => error.code === 'NOT_FOUND')) {
    return LoadErrors.MISSING;
  }
  if (errors.some((error) => error.code === 'CONFLICT')) {
    return LoadErrors.PENDING;
  }
  if (
    errors.some(
      (error) => error.code === 'HTTP_ERROR' && error.message.includes('422')
    )
  ) {
    return LoadErrors.FAILED;
  }
  return undefined;
}

export const definition = defineBlock({
  name: 'spreadsheet',
  description: 'Calculate, organize, and collaborate in a spreadsheet',
  defaultFilename: 'New Spreadsheet',
  accepted: {
    spreadsheet: 'application/x-macro-spreadsheet',
    xlsx: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
    xlsm: 'application/vnd.ms-excel.sheet.macroEnabled.12',
  },
  component: lazy(() => import('./SpreadsheetBlock')),
  loading: SpreadsheetBlockSkeleton,
  liveTrackingEnabled: true,
  syncServiceEnabled: true,
  editPermissionEnabled: true,
  async load(source, intent) {
    if (source.type !== 'sync-service') return LoadErrors.INVALID;
    if (intent === 'preload') return ok({ type: 'preload', origin: source });

    // Check current location first (cached/deduped with fetchSyncDocumentOpenContext).
    // Native spreadsheets and already-upgraded .xlsx/.xlsm are already syncServiceContent/ready
    // so they pay zero extra round-trips. Pending or legacy S3 .xlsx/.xlsm upgrade immediately
    // via openOfficeDocument without waiting 15s in waitForDocumentSyncServiceReady.
    let triedOfficeOpen = false;
    const location = await fetchDocumentLocation({ documentId: source.id });
    if (
      location.isOk() &&
      (location.value.type !== 'syncServiceContent' ||
        location.value.content.state !== DocumentContentState.ready)
    ) {
      triedOfficeOpen = true;
      const opened = await catchToResult(() => openOfficeDocument(source.id));
      if (opened.isOk()) {
        await invalidateDocumentLocation({ documentId: source.id });
      } else {
        const mapped = mapOfficeOpenFailure(opened.error);
        if (mapped) return mapped;
      }
    }

    let context = await fetchSyncDocumentOpenContext(source.id);
    if (
      !triedOfficeOpen &&
      context.isErr() &&
      context.error.some(
        (error) => error.code === 'INVALID' || error.code === 'PENDING'
      )
    ) {
      const opened = await catchToResult(() => openOfficeDocument(source.id));
      if (opened.isOk()) {
        await invalidateDocumentLocation({ documentId: source.id });
        context = await fetchSyncDocumentOpenContext(source.id);
      } else {
        const mapped = mapOfficeOpenFailure(opened.error);
        if (mapped) return mapped;
      }
    }

    if (context.isErr()) return err(context.error);
    const { source: syncSource, doInitialSync } = createSyncServiceSource(
      source.id,
      context.value.token,
      context.value.authorization
    );
    return ok({
      documentMetadata: context.value.documentMetadata,
      userAccessLevel: context.value.userAccessLevel,
      syncSource,
      doInitialSync,
    });
  },
});

export type SpreadsheetData = ExtractLoadType<(typeof definition)['load']>;
