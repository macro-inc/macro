import {
  PdfCoParseSchema as CoParseSchema,
  PdfModificationDataOnServerSchema,
  PdfSegmentSchema as TSegmentSchema,
} from '@coparse/document-processing-types';
import {
  fetchErrorsSvc,
  nonNullShape,
  type ServiceClient,
  Svc,
  withFetchErrors,
} from '@core/service';
import { z } from 'zod';
import * as schemas from './generated/zod';
import { ITEM_TYPES } from './itemType';

const _ChatMessageSchema = z.object({
  content: z.string().describe('Content of the message'),
  id: z.number().describe('The chat message id'),
  role: z.string().describe('Whether the chat is from the user or system'),
});

const _ChatResponseSchema = z.object({});

const ProcessingResultTypeSchema = z.enum(['PREPROCESS', 'SPLIT_TEXTS']);

/** Available document processing result variants. */
export type ProcessingResultType = z.infer<typeof ProcessingResultTypeSchema>;

const DocxDocumentPartLocation = z.object({
  sha: z.string(),
  url: z.string(),
});

const GetWriterPartsResponse = z.object({
  presignedUrls: z.array(DocxDocumentPartLocation),
});

const AnnotationsSvc = new Svc('Annotations Service')
  .use('fetchErrors', fetchErrorsSvc)
  .fn('getAnchors', {
    description: schemas.GetDocumentAnchorsParams.description!,
    args: {
      documentId: schemas.GetDocumentAnchorsParams.shape.document_id,
    },
    result: schemas.GetDocumentAnchorsResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('createAnchor', {
    description: schemas.CreateAnchorParams.description!,
    args: {
      documentId: schemas.CreateAnchorParams.shape.document_id,
      body: schemas.CreateAnchorBody,
    },
    result: schemas.CreateAnchorResponse,
    throws: withFetchErrors(),
  })
  .fn('deleteAnchor', {
    description: schemas.DeleteAnchorBody.description!,
    args: { body: schemas.DeleteAnchorBody },
    result: schemas.DeleteAnchorResponse,
    throws: withFetchErrors(),
    modifies: true,
  })
  .fn('editAnchor', {
    description: schemas.EditAnchorBody.description!,
    args: { body: schemas.EditAnchorBody },
    result: schemas.EditAnchorResponse,
    throws: withFetchErrors(),
    modifies: true,
  });

const ProjectsSvc = new Svc('Projects Service')
  .use('fetchErrors', fetchErrorsSvc)
  .fn('create', {
    description: 'Create a new project',
    args: {
      name: z.string(),
      projectParentId: z.string(),
      sharePermission: z.null(),
    },
    result: schemas.CreateProjectHandlerResponse.shape.data.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('getProject', {
    description: 'Get a project',
    args: schemas.GetProjectHandlerParams.shape,
    result: schemas.GetProjectHandlerResponse.shape.data.shape,
    throws: withFetchErrors(),
  })
  .fn('getContent', {
    description: 'Get project content',
    args: { id: z.string() },
    result: schemas.GetProjectContentHandlerResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('getPermissions', {
    description:
      schemas.GetProjectPermissionsV2Params.description ??
      'Get project permissions',
    args: schemas.GetProjectPermissionsV2Params.shape,
    result: schemas.GetProjectPermissionsV2Response.shape,
    throws: withFetchErrors(),
  })
  .fn('getUserAccessLevel', {
    description:
      schemas.GetProjectUserAccessLevelParams.description ??
      'Get project user access level',
    args: schemas.GetProjectUserAccessLevelParams.shape,
    result: schemas.GetProjectUserAccessLevelResponse,
    throws: withFetchErrors(),
  })
  .fn('getPreview', {
    description: 'Get project preview',
    args: schemas.GetBatchProjectPreviewBody.shape,
    result: schemas.GetBatchProjectPreviewResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('createUploadZipRequest', {
    description: 'Create a request id for uploading a zip file',
    args: schemas.UploadExtractFolderHandlerBody.shape,
    result: schemas.UploadExtractFolderHandlerResponse.shape.data.shape,
    throws: withFetchErrors(),
  })
  .fn('getUploadExtractStatus', {
    description: 'Get where a folder upload stands',
    args: {
      requestId: schemas.GetUploadExtractStatusHandlerParams.shape.request_id,
    },
    result: schemas.GetUploadExtractStatusHandlerResponse.shape.data.shape,
    throws: withFetchErrors(),
  });

const ViewsSvc = new Svc('Views Service')
  .use('fetchErrors', fetchErrorsSvc)
  .fn('getSavedViews', {
    description: 'Get the list of saved views',
    result: schemas.GetViewsHandlerResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('createSavedView', {
    description: 'Create a saved view',
    args: schemas.CreateViewHandlerBody.shape,
    modifies: true,
    result: schemas.CreateViewHandlerResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('excludeDefaultView', {
    description: 'exclude a default view',
    args: schemas.ExcludeDefaultViewHandlerBody.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('patchView', {
    description: 'patch a view',
    args: {
      ...schemas.PatchViewHandlerParams.shape,
      ...schemas.PatchViewHandlerBody.shape,
    },
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('deleteView', {
    description: 'patch a view',
    args: {
      savedViewId: z.string(),
    },
    modifies: true,
    throws: withFetchErrors(),
  });

const PermissionsTokensSvc = new Svc('Permissions Tokens Service')
  .use('fetchErrors', fetchErrorsSvc)
  .fn('createPermissionToken', {
    description: 'creates a permission token for a document',
    args: schemas.GetDocumentPermissionsTokenParams.shape,
    result: schemas.GetDocumentPermissionsTokenResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('validatePermissionToken', {
    description: 'gets a permission token for a document',
    args: schemas.ValidateDocumentPermissionsTokenBody.shape,
    result: schemas.ValidateDocumentPermissionsTokenResponse.shape,
    throws: withFetchErrors(),
  });

const CollabSurfacesSvc = new Svc('Collab Surfaces Service')
  .use('fetchErrors', fetchErrorsSvc)
  .fn('ensure', {
    description:
      'idempotently ensures a collab surface exists (load-or-create) attached to a parent entity, with its sync-service session initialized',
    args: schemas.EnsureCollabSurfaceBody.extend(
      schemas.EnsureCollabSurfaceParams.shape
    ).shape,
    result: schemas.EnsureCollabSurfaceResponse.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('get', {
    description: 'fetches a collab surface',
    args: schemas.GetCollabSurfaceParams.shape,
    result: schemas.GetCollabSurfaceResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('createToken', {
    description: 'mints a sync-service connection token for a collab surface',
    args: schemas.CreateCollabSurfaceTokenParams.shape,
    result: schemas.CreateCollabSurfaceTokenResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('delete', {
    description: 'soft-deletes a collab surface',
    args: schemas.DeleteCollabSurfaceParams.shape,
    modifies: true,
    throws: withFetchErrors(),
  });

export type GetDocumentPermissionsTokenResponse = z.infer<
  typeof schemas.GetDocumentPermissionsTokenResponse
>;
export type ValidateDocumentPermissionsTokenResponse = z.infer<
  typeof schemas.ValidateDocumentPermissionsTokenResponse
>;
export type CollabSurfaceResponse = z.infer<
  typeof schemas.GetCollabSurfaceResponse
>;
export type CollabSurfaceTokenResponse = z.infer<
  typeof schemas.CreateCollabSurfaceTokenResponse
>;

export const StorageService = new Svc('Document++ Storage Service API')
  .err('INVALID_RESPONSE', { description: 'Invalid response from server' })
  .err('INVALID_DATA', { description: 'Invalid data provided' })
  .err('INVALID_DOCUMENT', {
    description: 'The document is missing necessary information',
    fatal: true,
  })
  .err('INVALID_FILETYPE', {
    description: 'The document accessed is not the correct type',
    fatal: true,
  })
  .use('fetchErrors', fetchErrorsSvc)
  .fn('ping', {
    description: 'Ping the DSS server',
    result: {
      success: z.boolean().describe('Indicates if the ping was successful'),
    },
    throws: withFetchErrors(),
  })
  .fn('getUsersHistory', {
    description: schemas.GetHistoryHandlerResponse.description!,
    result: {
      data: schemas.GetHistoryHandlerResponse.shape.data,
    },
    throws: withFetchErrors(),
  })
  .fn('upsertItemToUserHistory', {
    description: schemas.UpsertHistoryHandlerResponse.description!,
    args: {
      itemId: schemas.UpsertHistoryHandlerParams.shape.item_id,
      itemType: z.enum(ITEM_TYPES),
    },
    result: schemas.UpsertHistoryHandlerResponse.shape.data.shape,
    modifies: true,
    access: { exclude: ['ai'] },
    throws: withFetchErrors(),
  })
  .fn('removeItemFromUserHistory', {
    description: schemas.DeleteHistoryHandlerResponse.description!,
    args: {
      itemId: schemas.DeleteHistoryHandlerParams.shape.item_id,
      itemType: z.enum(ITEM_TYPES),
    },
    result: schemas.DeleteHistoryHandlerResponse.shape.data.shape,
    modifies: true,
    access: { exclude: ['ai'] },
    throws: withFetchErrors(),
  })
  .fn('editDocument', {
    description: schemas.EditDocumentParams.description!,
    args: {
      documentId: schemas.EditDocumentParams.shape.document_id,
      ...schemas.EditDocumentBody.shape,
    },
    result: schemas.EditDocumentResponse.shape.data.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('getUserDocuments', {
    description: schemas.GetUserDocumentsHandlerResponse.description!,
    args: schemas.GetUserDocumentsHandlerQueryParams.shape,
    result:
      schemas.GetUserDocumentsHandlerResponse.shape.data.unwrap().options[1]
        .shape,
    throws: withFetchErrors(),
  })
  .fn('initializeUserDocuments', {
    description: schemas.InitializeUserDocumentsResponse.description ?? '',
    args: {},
    result: schemas.InitializeUserDocumentsResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('deleteDocument', {
    description: schemas.DeleteDocumentResponse.description!,
    args: {
      documentId: schemas.DeleteDocumentParams.shape.document_id,
    },
    result: schemas.DeleteDocumentResponse.shape,
    modifies: true,
    access: { exclude: ['ai'] },
    throws: withFetchErrors(),
  })
  .fn('getPins', {
    description: schemas.GetPinsHandlerResponse.description!,
    // The pins handler takes no query params: it always returns all pins.
    args: {},
    result: schemas.GetPinsHandlerResponse.shape.data.unwrap().options[1].shape,
    throws: withFetchErrors(),
  })
  .fn('pinItem', {
    description: schemas.AddPinHandlerResponse.description!,
    args: {
      id: z.string().describe('ID of the item to pin'),
      ...schemas.AddPinHandlerBody.shape,
    },
    result: schemas.AddPinHandlerResponse.shape.data.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('removePin', {
    description: schemas.RemovePinHandlerResponse.description!,
    args: {
      id: z.string().describe('ID of the item to unpin'),
      ...schemas.RemovePinHandlerBody.shape,
    },
    result: schemas.RemovePinHandlerResponse.shape.data.shape,
    modifies: true,
    access: { exclude: ['ai'] },
    throws: withFetchErrors(),
  })
  .fn('reorderPins', {
    description: schemas.ReorderPinsHandlerResponse.description!,
    args: {
      pins: schemas.ReorderPinsHandlerBody,
    },
    result: schemas.ReorderPinsHandlerResponse.shape.data.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('getDocumentMetadata', {
    description: schemas.GetDocumentVersionResponse.description!,
    args: {
      documentId: schemas.GetDocumentVersionParams.shape.document_id,
      documentVersionId:
        schemas.GetDocumentVersionParams.shape.document_version_id.optional(),
    },
    result: schemas.GetDocumentVersionResponse.shape.data.shape,
    throws: withFetchErrors(),
  })
  .fn('getDocumentGithubPullRequests', {
    description: 'Get GitHub pull requests associated with a task document',
    args: {
      documentId: schemas.GetDocumentGithubPullRequestsParams.shape.document_id,
    },
    result: schemas.GetDocumentGithubPullRequestsResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('createDocument', {
    description: schemas.CreateDocumentResponse.description!,
    args: schemas.CreateDocumentBody.shape,
    result: {
      metadata:
        schemas.CreateDocumentResponse.shape.data._def.left.shape
          .documentMetadata,
      presignedUrl:
        schemas.CreateDocumentResponse.shape.data._def.left.shape.presignedUrl,
      contentType:
        schemas.CreateDocumentResponse.shape.data._def.right.shape.contentType,
      fileType:
        schemas.CreateDocumentResponse.shape.data._def.right.shape.fileType,
    },
    modifies: true,
    throws: withFetchErrors('INVALID_RESPONSE'),
  })
  .fn('createPresentation', {
    description: schemas.CreatePresentationBody.description!,
    args: schemas.CreatePresentationBody.shape,
    result: schemas.CreatePresentationResponse.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('createSpreadsheetDocument', {
    description: 'Create a native spreadsheet with content in sync-service.',
    args: {
      documentName: z.string(),
      projectId: z.string().optional(),
      sha: z.string(),
    },
    result: {
      metadata:
        schemas.CreateDocumentResponse.shape.data._def.left.shape
          .documentMetadata,
    },
    modifies: true,
    throws: withFetchErrors('INVALID_RESPONSE'),
  })
  .fn('copyDocument', {
    description: schemas.CopyDocumentResponse.description!,
    args: {
      documentId: schemas.CopyDocumentParams.shape.document_id,
      ...schemas.CopyDocumentQueryParams.shape,
      ...schemas.CopyDocumentBody.shape,
    },
    result: schemas.CopyDocumentResponse.shape.data.shape.documentMetadata,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('uploadModificationData', {
    description: 'Upload modification data',
    result: {
      success: z.boolean().describe('Indicates if the upload was successful'),
    },
    args: {} /** TODO: This seems variable... do we have a schema? */,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('getDocumentProcessingResult', {
    description: schemas.GetDocumentProcessingResultParams.description!,
    args: {
      documentId: schemas.GetDocumentProcessingResultParams.shape.document_id,
      type: ProcessingResultTypeSchema,
    },
    result: {
      preprocess: CoParseSchema.optional(),
      splitTexts: TSegmentSchema.array().optional(),
    },
    throws: withFetchErrors('INVALID_RESPONSE'),
  })
  .fn('getJobProcessingResult', {
    description: schemas.JobProcessingResultHandlerResponse.description!,
    args: {
      documentId: schemas.JobProcessingResultHandlerParams.shape.document_id,
      jobId: schemas.JobProcessingResultHandlerParams.shape.job_id,
      type: ProcessingResultTypeSchema,
    },
    result: {
      preprocess: CoParseSchema.optional(),
      splitTexts: TSegmentSchema.array().optional(),
    },
    throws: withFetchErrors('INVALID_RESPONSE'),
  })
  .fn('listDocuments', {
    description: schemas.GetDocumentListHandlerResponse.description!,
    result: {
      documents: schemas.GetDocumentListHandlerResponse.shape.data,
    },
    throws: withFetchErrors(),
  })
  .fn('pdfSave', {
    description: schemas.SaveDocumentHandlerResponse.description!,
    args: {
      documentId: schemas.SaveDocumentHandlerParams.shape.document_id,
      modificationData: PdfModificationDataOnServerSchema,
      sha: z.string(),
    },
    result:
      schemas.SaveDocumentHandlerResponse.shape.data.shape.documentMetadata
        .shape,
    modifies: true,
    throws: withFetchErrors('INVALID_RESPONSE', 'INVALID_DATA'),
  })
  .fn('simpleSave', {
    description: schemas.SimpleSaveResponse.description!,
    args: {
      documentId: schemas.SimpleSaveParams.shape.document_id,
      file: z.instanceof(Blob),
    },
    result: schemas.SimpleSaveResponse.shape.data.shape.documentMetadata.shape,
    modifies: true,
    throws: withFetchErrors('INVALID_RESPONSE', 'INVALID_DATA'),
  })
  .fn('simpleSaveText', {
    description: schemas.SimpleSaveResponse.description!,
    args: {
      documentId: schemas.SimpleSaveParams.shape.document_id,
      text: z.string(),
      mimeType: z
        .string()
        .optional()
        .describe(
          'The mime type of the text, like "text/plain" or "text/markdown"'
        ),
    },
    result: schemas.SimpleSaveResponse.shape.data.shape.documentMetadata.shape,
    modifies: true,
    throws: withFetchErrors('INVALID_RESPONSE', 'INVALID_DATA'),
  })
  .fn('getDocxFile', {
    description: 'Gets the metadata and part information for a docx file',
    args: {
      documentId: schemas.GetDocumentVersionParams.shape.document_id,
      documentVersionId:
        schemas.GetDocumentVersionParams.shape.document_version_id.optional(),
      withoutParts: z
        .boolean()
        .optional()
        .describe('When true, parts in the result will be an empty array'),
    },
    result: {
      parts: GetWriterPartsResponse.shape.presignedUrls,
      metadata: z.object({
        ...schemas.GetDocumentVersionResponse.shape.data.shape.documentMetadata
          .shape,
        documentBom: nonNullShape(
          schemas.GetDocumentVersionResponse.shape.data.shape.documentMetadata
            .shape.documentBom
        ),
      }),
      userAccessLevel:
        schemas.GetDocumentVersionResponse.shape.data.shape.userAccessLevel.describe(
          'The level of access the user currently has for this document'
        ),
      canEdit: z
        .boolean()
        .describe('Whether the current user can edit the document'),
    },
    throws: withFetchErrors('INVALID_DOCUMENT', 'INVALID_FILETYPE'),
  })
  .fn('getBinaryDocument', {
    description:
      'Gets the access level, blob URL, and metadata for a binary document',
    args: {
      documentId: schemas.GetDocumentVersionParams.shape.document_id,
    },
    result: schemas.GetDocumentVersionResponse.shape.data.extend({
      blobUrl: z.string().describe('The presigned url of the binary blob'),
    }).shape,
    throws: withFetchErrors('INVALID_DOCUMENT'),
  })
  .fn('getTextDocument', {
    description:
      'Gets the access level, text, and metadata for a non-binary (text) document',
    args: {
      documentId: schemas.GetDocumentVersionParams.shape.document_id,
    },
    result: {
      text: z.string().describe('The text of the document'),
      documentMetadata:
        schemas.GetDocumentVersionResponse.shape.data.shape.documentMetadata,
      userAccessLevel:
        schemas.GetDocumentVersionResponse.shape.data.shape.userAccessLevel.describe(
          'The level of access the user currently has for this document'
        ),
    },
    throws: withFetchErrors('INVALID_DOCUMENT'),
  })
  .fn('getWriterPartUrls', {
    description:
      'Get the presigned URLs for the parts of a docx writer document',
    args: {
      uuid: z.string().describe(`Document UUID`),
      versionId: z.string().describe(`Document Version ID`),
    },
    result: GetWriterPartsResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('getDocumentLocation', {
    description: 'Get the presigned URL(s) for the document. aka location',
    args: {
      documentId:
        schemas.GetLocationHandlerParams.shape.document_id.describe(
          `Document UUID`
        ),
      versionId: schemas.GetLocationHandlerQueryParams.shape.document_version_id
        .optional()
        .describe(`A specific document version id to get the location for.`),
    },
    result: z.object({ data: z.any() }).shape,
    throws: withFetchErrors(),
  })
  .fn('getDocumentPermissions', {
    description: 'Get the document share permissions',
    args: schemas.GetDocumentPermissionsV2Params.shape,
    result:
      schemas.GetDocumentPermissionsV2Response.shape.documentPermissions.shape,
    throws: withFetchErrors(),
  })
  .fn('getDocumentViewers', {
    description: 'Get the list of users who have viewed a given document',
    args: schemas.GetDocumentViewsHandlerParams.shape,
    result: schemas.GetDocumentViewsHandlerResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('getBatchDocumentPreviews', {
    description: 'Get a list of previews for a list of document',
    args: schemas.GetBatchPreviewHandlerBody.shape,
    result: schemas.GetBatchPreviewHandlerResponse.shape,
    throws: withFetchErrors(),
  })
  .fn('upsertDocumentViewLocation', {
    description: 'Set the view location for a document',
    args: {
      documentId:
        schemas.UpsertUserDocumentViewLocationParams.shape.document_id,
      location: schemas.UpsertUserDocumentViewLocationBody.shape.location,
    },
    result: schemas.UpsertUserDocumentViewLocationResponse.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('deleteDocumentViewLocation', {
    description: 'Delete the view location for a document',
    args: {
      documentId:
        schemas.DeleteUserDocumentViewLocationParams.shape.document_id,
    },
    result: schemas.DeleteUserDocumentViewLocationResponse.shape,
    modifies: true,
    throws: withFetchErrors(),
  })
  .fn('getDeletedItems', {
    description: 'Get the list of deleted items',
    args: schemas.RecentlyDeletedQueryParams.shape,
    result: schemas.RecentlyDeletedResponse.shape.data.shape,
    throws: withFetchErrors(),
  })
  .fn('exportDocument', {
    description: 'Export a document',
    args: {
      documentId: schemas.ExportDocumentParams.shape.document_id,
    },
    result: schemas.ExportDocumentResponse.shape,
    throws: withFetchErrors(),
  })
  .use('annotations', AnnotationsSvc)
  .use('projects', ProjectsSvc)
  .use('permissionsTokens', PermissionsTokensSvc)
  .use('collabSurfaces', CollabSurfacesSvc)
  .use('views', ViewsSvc);

export type StorageService = typeof StorageService;
export type StorageServiceClient = ServiceClient<StorageService>;
