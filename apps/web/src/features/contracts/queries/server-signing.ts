import { fireAndForget } from '@core/util/fireAndForget';
import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { queryReadyGate } from '@queries/gate';
import type {
  ContractsFetchError,
  contractSigningClient,
} from '@service-storage/contracts';
import {
  type QueryClient,
  queryOptions,
  useQuery,
} from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import type {
  ContractsError,
  SigningData,
  SigningSession,
} from '../context/contracts-context';
import { findRecipient } from '../core/packet';
import { contractsKeys } from './keys';
import { drawPacketPdf } from './packet-pdf';
import { signingSessionSchema } from './packet-schema';
import {
  createPdfCache,
  type Fetched,
  type PdfTools,
  readAs,
  refusalOf,
  toContractsError,
} from './server-shared';
import { traced } from './traced';

/** Times a signing link is asked for again when the network fails. */
const NETWORK_RETRIES = 4;
/** Times it is asked for again when the service answers with a failure. */
const FAILURE_RETRIES = 2;

/** The routes the holder of a signing link uses. */
export type ContractSigningClient = typeof contractSigningClient;

export type ServerSigningDeps = PdfTools & {
  client: ContractSigningClient;
  queryClient: QueryClient;
};

/** What a signing link opens, as its query keeps it. */
type OpenedLink = Exclude<SigningSession, { t: 'loading' | 'failed' }>;

const UNAVAILABLE: OpenedLink = { t: 'unavailable' };
const POSSIBLY_SIGNED: OpenedLink = { t: 'possibly_signed' };
const LOADING: SigningSession = { t: 'loading' };
const FAILED: SigningSession = { t: 'failed' };

/**
 * Whether to ask what a link opens again after a failure. A lost
 * connection usually comes back; a failure the service answered with rarely
 * changes, so it is asked for fewer times. Each try waits longer.
 */
function retryOpening(failureCount: number, error: unknown): boolean {
  const lostConnection = thrownResultErrorHasCode(error, 'NETWORK_ERROR');
  return failureCount < (lostConnection ? NETWORK_RETRIES : FAILURE_RETRIES);
}

/** Whether the service said the link opens nothing. */
function linkRefused(errors: ContractsFetchError[]): boolean {
  const code = refusalOf(errors)?.code;
  return code === 'link_unavailable' || code === 'not_found';
}

/** The session body as the page shows it. */
function toOpenedLink(body: unknown): OpenedLink {
  const read = signingSessionSchema.safeParse(body);
  // An answer this version cannot read opens nothing here.
  if (!read.success) return UNAVAILABLE;

  const { mode, packet, recipientId } = read.data;
  const recipient = findRecipient(packet, recipientId);
  if (!recipient) return UNAVAILABLE;

  return match(mode)
    .returnType<OpenedLink>()
    .with('sign', () => ({ t: 'ready', packet, recipient }))
    .with('view', () => ({ t: 'completed', packet, recipient }))
    .exhaustive(() => UNAVAILABLE);
}

/**
 * What the link opens. A link the service refuses is an answer, not a
 * failure: it is kept as `unavailable`. Only a request that could not be
 * answered fails; it is tried again a few times, then left to the reader.
 */
async function loadOpenedLink(
  client: ContractSigningClient,
  link: string
): Promise<Fetched<OpenedLink>> {
  const session = await client.session(link);
  if (session.isOk()) return ok(toOpenedLink(session.value));
  if (linkRefused(session.error)) return ok(UNAVAILABLE);
  return err(session.error);
}

function signingSessionQueryOptions(
  client: ContractSigningClient,
  pageId: string,
  link: string
) {
  return queryOptions({
    queryKey: contractsKeys.signingSession(pageId).queryKey,
    queryFn: () => throwOnErr(() => loadOpenedLink(client, link)),
    // A blip is waited out rather than shown as a dead link; an outage
    // ends in a state the reader can retry from.
    retry: retryOpening,
    // Nothing reads the session again under a signer who is filling it in.
    staleTime: Number.POSITIVE_INFINITY,
    gcTime: 0,
  });
}

/**
 * One signing link, opened against the contracts service. `link` is the
 * secret the link ends in: it is sent in a header on every request and is
 * never part of a URL, a query key, or a span.
 *
 * Create it under a Solid owner; the session is forgotten on cleanup.
 */
export function createServerSigning(
  deps: ServerSigningDeps,
  link: string
): SigningData {
  const { client, queryClient } = deps;
  const pageId = crypto.randomUUID();
  const queryKey = contractsKeys.signingSession(pageId).queryKey;
  const query = useQuery(
    () => signingSessionQueryOptions(client, pageId, link),
    () => queryClient
  );
  onCleanup(() => queryClient.removeQueries({ queryKey, exact: true }));

  const pdfs = createPdfCache(
    (documentId) => client.getDocument(link, { documentId }),
    deps.openPdf
  );
  onCleanup(pdfs.clear);

  // An attempt to sign that was never answered may have been recorded all
  // the same, and a link stops working once it has signed.
  let signUnanswered = false;

  /** A step the service refused because the link stopped working. */
  function refused(errors: ContractsFetchError[]): ContractsError {
    if (refusalOf(errors)?.code === 'link_unavailable') {
      queryClient.setQueryData<OpenedLink>(
        queryKey,
        signUnanswered ? POSSIBLY_SIGNED : UNAVAILABLE
      );
    }
    return toContractsError(errors);
  }

  return {
    session: () => {
      if (queryReadyGate(query)) return query.data;
      // Asking again after a failure is loading again.
      return query.isLoadingError && !query.isFetching ? FAILED : LOADING;
    },
    reload: () => fireAndForget(query.refetch(), 'contracts.signing-session'),
    openDocument: (documentId) =>
      traced('contracts.document.open', { 'document.id': documentId }, () =>
        pdfs.open(documentId)
      ),
    // The service records the browser and address it saw for itself.
    recordView: () =>
      traced('contracts.signing.view', {}, () =>
        client
          .recordView(link)
          .mapErr(refused)
          .map(() => undefined)
      ),
    acceptDisclosure: () =>
      traced('contracts.signing.accept_disclosure', {}, () =>
        client
          .acceptDisclosure(link)
          .mapErr(refused)
          .map(() => undefined)
      ),
    sign: (input) =>
      traced(
        'contracts.signing.sign',
        { 'signing.value_count': Object.keys(input.values).length },
        () =>
          client
            .sign(link, input)
            .andThen((body) => readAs(signingSessionSchema, body))
            .mapErr((errors) => {
              // No word from the service, or one that cannot be read: the
              // signature may or may not have been recorded.
              if (!refusalOf(errors)) signUnanswered = true;
              return refused(errors);
            })
            .map((session) => session.packet)
      ),
    decline: (reason) =>
      traced('contracts.signing.decline', {}, () =>
        client
          .decline(link, { reason })
          .mapErr(refused)
          .map(() => undefined)
      ),
    executedPdf: (request) =>
      traced(
        'contracts.packet.export_pdf',
        {
          'packet.id': request.packet.id,
          'packet.document_count': request.packet.documents.length,
        },
        () => drawPacketPdf(pdfs.open, deps.buildExecutedPdf, request)
      ),
  };
}
