/** The `/contracts` routes of `crates/contracts`, mounted by the document storage service. */
import { SERVER_HOSTS } from '@core/constant/servers';
import {
  type FetchWithTokenErrorCode,
  type FetchWithTokenInit,
  fetchWithToken,
} from '@core/util/fetchWithToken';
import type { ObjectLike, ResultError } from '@core/util/result';
import {
  type SafeFetchInit,
  safeFetch,
  statusError,
} from '@core/util/safeFetch';
import { ResultAsync } from 'neverthrow';
import { errorBody } from './databases';
import type { ContractDatabase } from './generated/schemas/contractDatabase';
import type { ContractListedPacket } from './generated/schemas/contractListedPacket';
import type { ContractNewPacket } from './generated/schemas/contractNewPacket';
import type { ContractPacket } from './generated/schemas/contractPacket';
import type { ContractPacketChanges } from './generated/schemas/contractPacketChanges';
import type { ContractPacketDocument } from './generated/schemas/contractPacketDocument';
import type { ContractPacketPage } from './generated/schemas/contractPacketPage';
import type { ContractPdfBytes } from './generated/schemas/contractPdfBytes';
import type { ContractSigningInput } from './generated/schemas/contractSigningInput';
import type { ContractSigningSession } from './generated/schemas/contractSigningSession';
import type { ContractsAuditCheck } from './generated/schemas/contractsAuditCheck';
import { ContractsErrorCode } from './generated/schemas/contractsErrorCode';
import type { ContractsErrorResponse } from './generated/schemas/contractsErrorResponse';
import type { ContractsFieldsBody } from './generated/schemas/contractsFieldsBody';
import type { ContractsMergeBody } from './generated/schemas/contractsMergeBody';
import type { ContractsNewDatabase } from './generated/schemas/contractsNewDatabase';
import type { ContractsReasonBody } from './generated/schemas/contractsReasonBody';
import type { ContractsReplaceBody } from './generated/schemas/contractsReplaceBody';
import type { ContractsSigningLink } from './generated/schemas/contractsSigningLink';
import type { ContractWorkspace } from './generated/schemas/contractWorkspace';
import type { ImportContractDocumentParams } from './generated/schemas/importContractDocumentParams';

/**
 * A `/contracts` failure. A refusal the contracts service explains carries
 * its body; a network failure, an unexplained status, or a code this version
 * does not know carries none.
 */
export type ContractsFetchError = ResultError<FetchWithTokenErrorCode> & {
  refusal: ContractsErrorResponse | null;
};

/** A PDF response as the fetch helpers decode it: raw bytes. */
type ResponseBytes = Uint8Array<ArrayBuffer>;

/** The header a signing link's secret travels in, so it stays out of URLs. */
const SIGNING_LINK_HEADER = 'x-macro-signing-link';
/** The header an uploaded document's name travels in, percent-encoded. */
const DOCUMENT_NAME_HEADER = 'x-macro-document-name';
const PDF_CONTENT_TYPE = 'application/pdf';

/**
 * What a status means when the response explains nothing: a limiter or a
 * proxy in front of the service answered instead of it.
 */
const UNEXPLAINED_STATUS_CODES: Partial<Record<number, ContractsErrorCode>> = {
  // The gateway refuses a body over its limit before the service reads it.
  413: ContractsErrorCode.too_large,
  // The rate limiter in front of the signing routes answers without a body.
  429: ContractsErrorCode.rate_limited,
};

const documentStorageHost = SERVER_HOSTS['document-storage-service'];

const CONTRACTS_ERROR_CODES: readonly ContractsErrorCode[] =
  Object.values(ContractsErrorCode);

function isContractsErrorCode(code: unknown): code is ContractsErrorCode {
  return CONTRACTS_ERROR_CODES.some((known) => known === code);
}

function isStringArray(value: unknown): value is string[] {
  return (
    Array.isArray(value) && value.every((each) => typeof each === 'string')
  );
}

/** The contracts service's own refusal body, when the response carries one. */
function contractsRefusalOf(body: unknown): ContractsErrorResponse | null {
  if (!body || typeof body !== 'object') return null;
  if (!('code' in body) || !isContractsErrorCode(body.code)) return null;
  if (!('message' in body) || typeof body.message !== 'string') return null;
  const fieldIds =
    'fieldIds' in body && isStringArray(body.fieldIds) ? body.fieldIds : [];
  return { code: body.code, message: body.message, fieldIds };
}

/** A failed response as an error that keeps the service's refusal. */
async function refusedResponse(
  response: Response
): Promise<ContractsFetchError> {
  const { body, message } = await errorBody(response);
  const explained = contractsRefusalOf(body);
  const assumed = UNEXPLAINED_STATUS_CODES[response.status];
  const refusal: ContractsErrorResponse | null =
    explained === null && assumed !== undefined
      ? { code: assumed, message }
      : explained;
  return { ...statusError(response.status), message, refusal };
}

/** Errors from the fetch helpers, each with the refusal it carries or none. */
function withRefusals(
  errors: ResultError<FetchWithTokenErrorCode>[]
): ContractsFetchError[] {
  return errors.map((error) => ({
    ...error,
    refusal: 'refusal' in error ? contractsRefusalOf(error.refusal) : null,
  }));
}

/** One sender request, as the signed-in Macro user. */
function senderFetch<Data extends ObjectLike | ResponseBytes | null>(
  path: string,
  init: Omit<FetchWithTokenInit, 'errorResponseHandler'> = {}
): ResultAsync<Data, ContractsFetchError[]> {
  return new ResultAsync(
    fetchWithToken<Data>(`${documentStorageHost}/contracts${path}`, {
      ...init,
      errorResponseHandler: refusedResponse,
    })
  ).mapErr(withRefusals);
}

/**
 * One request from the holder of a signing link. No Macro session is sent:
 * the link's secret, in its header and never in the URL, is the credential.
 */
function signingFetch<Data extends ObjectLike | ResponseBytes | null>(
  link: string,
  path: string,
  init: SafeFetchInit = {}
): ResultAsync<Data, ContractsFetchError[]> {
  return new ResultAsync(
    safeFetch<Data>(
      `${documentStorageHost}/contracts/signing${path}`,
      { ...init, headers: { ...init.headers, [SIGNING_LINK_HEADER]: link } },
      refusedResponse
    )
  ).mapErr(withRefusals);
}

const json = (body: ObjectLike) => ({ body: JSON.stringify(body) });

/** A document's bytes as the API describes a PDF body. */
const asPdf = (bytes: ResponseBytes): ContractPdfBytes =>
  new Blob([bytes], { type: PDF_CONTENT_TYPE });

const id = encodeURIComponent;

/** The sender's routes: packets, their documents, and their databases. */
export const contractsClient = {
  /**
   * The sender's databases and the first page of their packets, with the
   * moment (`asOf`) to ask for changes from.
   */
  workspace() {
    return senderFetch<ContractWorkspace>('/workspace');
  },

  /** The page of packets after `before`, a page's `next`. Newest first. */
  listPackets({ before }: { before: string }) {
    return senderFetch<ContractPacketPage>(`/packets?before=${id(before)}`);
  },

  /**
   * The sender's packets changed after `since`, an earlier answer's `asOf`:
   * oldest change first, at most a hundred. A full answer means more follow
   * from its own `asOf`. Packets removed since are not reported.
   */
  listChanges({ since }: { since: string }) {
    return senderFetch<ContractPacketChanges>(
      `/packets/changes?since=${id(since)}`
    );
  },

  createPacket(request: ContractNewPacket) {
    return senderFetch<ContractPacket>('/packets', {
      method: 'POST',
      ...json(request),
    });
  },

  /** One packet with every signature image present. */
  getPacket({ packetId }: { packetId: string }) {
    return senderFetch<ContractListedPacket>(`/packets/${id(packetId)}`);
  },

  /** Remove a packet that was never sent. */
  deleteDraft({ packetId }: { packetId: string }) {
    return senderFetch<null>(`/packets/${id(packetId)}`, { method: 'DELETE' });
  },

  saveFields({
    packetId,
    ...body
  }: { packetId: string } & ContractsFieldsBody) {
    return senderFetch<ContractPacket>(`/packets/${id(packetId)}/fields`, {
      method: 'PUT',
      ...json(body),
    });
  },

  send({ packetId }: { packetId: string }) {
    return senderFetch<ContractPacket>(`/packets/${id(packetId)}/send`, {
      method: 'POST',
    });
  },

  remind({ packetId }: { packetId: string }) {
    return senderFetch<ContractPacket>(`/packets/${id(packetId)}/remind`, {
      method: 'POST',
    });
  },

  markSignedOffline({ packetId }: { packetId: string }) {
    return senderFetch<ContractPacket>(
      `/packets/${id(packetId)}/signed-offline`,
      { method: 'POST' }
    );
  },

  voidPacket({
    packetId,
    ...body
  }: { packetId: string } & ContractsReasonBody) {
    return senderFetch<ContractPacket>(`/packets/${id(packetId)}/void`, {
      method: 'POST',
      ...json(body),
    });
  },

  /** Fold `sourceId` into `packetId`. Answers the kept packet. */
  merge({ packetId, ...body }: { packetId: string } & ContractsMergeBody) {
    return senderFetch<ContractPacket>(`/packets/${id(packetId)}/merge`, {
      method: 'POST',
      ...json(body),
    });
  },

  replaceDocument({
    packetId,
    documentId,
    ...body
  }: { packetId: string; documentId: string } & ContractsReplaceBody) {
    return senderFetch<ContractPacket>(
      `/packets/${id(packetId)}/documents/${id(documentId)}/replace`,
      { method: 'POST', ...json(body) }
    );
  },

  /** A fresh signing secret for a signer whose turn it is. */
  createSigningLink({
    packetId,
    recipientId,
  }: {
    packetId: string;
    recipientId: string;
  }) {
    return senderFetch<ContractsSigningLink>(
      `/packets/${id(packetId)}/recipients/${id(recipientId)}/signing-link`,
      { method: 'POST' }
    );
  },

  /** Whether every entry of the packet's audit log follows from the last. */
  checkAuditLog({ packetId }: { packetId: string }) {
    return senderFetch<ContractsAuditCheck>(
      `/packets/${id(packetId)}/audit-check`
    );
  },

  createDatabase(request: ContractsNewDatabase) {
    return senderFetch<ContractDatabase>('/databases', {
      method: 'POST',
      ...json(request),
    });
  },

  /**
   * Store a PDF no packet holds yet. `name` is the document's name without
   * an extension. The server computes the digest.
   */
  importDocument(
    pdf: ContractPdfBytes,
    { name, ...upload }: { name: string } & ImportContractDocumentParams
  ) {
    const params = new URLSearchParams({
      pageCount: String(upload.pageCount),
    });
    if (upload.source) params.set('source', upload.source);
    if (upload.convertedFrom) params.set('convertedFrom', upload.convertedFrom);

    return senderFetch<ContractPacketDocument>(
      `/documents?${params.toString()}`,
      {
        method: 'POST',
        headers: {
          'Content-Type': PDF_CONTENT_TYPE,
          // A header holds ASCII only; the name can be in any script.
          [DOCUMENT_NAME_HEADER]: encodeURIComponent(name),
        },
        body: pdf,
      }
    );
  },

  /** The bytes of one of the sender's stored PDFs. */
  getDocument({ documentId }: { documentId: string }) {
    return senderFetch<ResponseBytes>(`/documents/${id(documentId)}`).map(
      asPdf
    );
  },

  /** Forget a stored PDF that no packet ended up using. */
  discardDocument({ documentId }: { documentId: string }) {
    return senderFetch<null>(`/documents/${id(documentId)}`, {
      method: 'DELETE',
    });
  },
};

/**
 * The routes the holder of a signing link uses. `link` is the secret the
 * link ends in.
 */
export const contractSigningClient = {
  /** What the link opens: the packet to sign, or a completed one to read. */
  session(link: string) {
    return signingFetch<ContractSigningSession>(link, '/session');
  },

  getDocument(link: string, { documentId }: { documentId: string }) {
    return signingFetch<ResponseBytes>(
      link,
      `/documents/${id(documentId)}`
    ).map(asPdf);
  },

  /** Record that the signer opened the packet. The server notes from where. */
  recordView(link: string) {
    return signingFetch<null>(link, '/view', { method: 'POST' });
  },

  acceptDisclosure(link: string) {
    return signingFetch<null>(link, '/disclosure', { method: 'POST' });
  },

  /** Sign. Answers the session again, as the signer may still see it. */
  sign(link: string, input: ContractSigningInput) {
    return signingFetch<ContractSigningSession>(link, '/sign', {
      method: 'POST',
      ...json(input),
    });
  },

  decline(link: string, body: ContractsReasonBody) {
    return signingFetch<null>(link, '/decline', {
      method: 'POST',
      ...json(body),
    });
  },
};
