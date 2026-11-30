import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { queryReadyGate } from '@queries/gate';
import type {
  ContractsFetchError,
  contractSigningClient,
  contractsClient,
} from '@service-storage/contracts';
import type { ContractPacket } from '@service-storage/generated/schemas/contractPacket';
import {
  type QueryClient,
  queryOptions,
  useQuery,
} from '@tanstack/solid-query';
import {
  err,
  errAsync,
  ok,
  okAsync,
  type Result,
  ResultAsync,
} from 'neverthrow';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import { match } from 'ts-pattern';
import type { z } from 'zod';
import type {
  ContractsData,
  ContractsError,
  DocumentError,
  DocumentOrigin,
  PdfDocument,
  SigningData,
  SigningSession,
  Viewer,
} from '../context/contracts-context';
import type { ContractDatabase } from '../core/database';
import type { DraftInput } from '../core/lifecycle';
import {
  type AdoptedSignature,
  DEFAULT_EXPIRATION_DAYS,
  DEFAULT_REMINDER_DAYS,
  findRecipient,
  type Packet,
  type PacketDocument,
  type Recipient,
} from '../core/packet';
import type { ExecutedPdfInput } from './executed-pdf';
import { contractsKeys } from './keys';
import { drawPacketPdf } from './packet-pdf';
import {
  auditCheckSchema,
  contractDatabaseSchema,
  listedPacketSchema,
  packetChangesSchema,
  packetDocumentSchema,
  packetPageSchema,
  signingLinkSchema,
  signingSessionSchema,
  wirePacketSchema,
  workspaceSchema,
} from './packet-schema';
import { traced } from './traced';

/** How often the workspace asks what changed, so a signer's progress shows. */
const REFRESH_INTERVAL_MS = 30_000;
/** Pages of packets read as the workspace opens: two thousand packets. */
const MAX_INITIAL_PAGES = 40;
/** The most packets one answer of the change feed holds. */
const CHANGES_PAGE_SIZE = 100;
const CLOCK_INTERVAL_MS = 30_000;
const PDF_MAGIC = '%PDF-';
const NONE: readonly never[] = [];

/** The sender's `/contracts` routes; see `@service-storage/contracts`. */
export type ContractsClient = typeof contractsClient;
/** The routes the holder of a signing link uses. */
export type ContractSigningClient = typeof contractSigningClient;

type PdfTools = {
  openPdf(bytes: ArrayBuffer): Promise<PdfDocument>;
  /** Draw a packet's pages and certificate into one PDF. */
  buildExecutedPdf(input: ExecutedPdfInput): Promise<Blob>;
};

export type ServerContractsDeps = PdfTools & {
  client: ContractsClient;
  queryClient: QueryClient;
  clock(): string;
  /** The link a recipient opens for a signing secret. */
  signingUrl(token: string): string;
};

export type ServerSigningDeps = PdfTools & {
  client: ContractSigningClient;
  queryClient: QueryClient;
};

/** What the workspace query keeps: every database and every packet. */
type Workspace = {
  databases: ContractDatabase[];
  packets: Packet[];
  /**
   * The moment the packets are current as of, to ask for changes from.
   * Without one, the next read is of everything.
   */
  asOf?: string;
};

type Fetched<T> = Result<T, ContractsFetchError[]>;

/** The service's refusal, when it explained the failure. */
function refusalOf(errors: ContractsFetchError[]) {
  return errors.find((error) => error.refusal)?.refusal ?? undefined;
}

/**
 * A failed request in the feature's words. A network failure, a server
 * fault, and a code this version does not know are all `storage_failed`.
 */
function toContractsError(errors: ContractsFetchError[]): ContractsError {
  const refusal = refusalOf(errors);
  if (!refusal) return { kind: 'storage_failed' };

  return (
    match(refusal.code)
      .returnType<ContractsError>()
      .with(
        'not_draft',
        'not_in_flight',
        'cannot_send',
        'cannot_merge',
        'no_database',
        'not_your_turn',
        'disclosure_required',
        'signature_field_lost',
        'signature_missing',
        'signature_too_large',
        'fields_misplaced',
        'unknown_recipient',
        'not_found',
        'rate_limited',
        'invalid',
        (kind) => ({ kind })
      )
      .with('fields_incomplete', () => ({
        kind: 'fields_incomplete',
        fieldIds: refusal.fieldIds ?? [],
      }))
      // A link that opens nothing is, to its holder, a packet that is not there.
      .with('link_unavailable', () => ({ kind: 'not_found' }))
      // These two are about a file, which no packet change sends.
      .with('not_pdf', 'too_large', 'internal', () => ({
        kind: 'storage_failed',
      }))
      .exhaustive(() => ({ kind: 'storage_failed' }))
  );
}

/** A failed document request in the feature's words. */
function toDocumentError(errors: ContractsFetchError[]): DocumentError {
  const refusal = refusalOf(errors);
  if (!refusal) return { kind: 'storage_failed' };

  return match(refusal.code)
    .returnType<DocumentError>()
    .with('not_pdf', 'too_large', (kind) => ({ kind }))
    .with('not_found', 'link_unavailable', () => ({ kind: 'missing' }))
    .with(
      'not_draft',
      'not_in_flight',
      'cannot_send',
      'cannot_merge',
      'no_database',
      'not_your_turn',
      'disclosure_required',
      'signature_field_lost',
      'signature_missing',
      'signature_too_large',
      'fields_misplaced',
      'fields_incomplete',
      'unknown_recipient',
      'rate_limited',
      'invalid',
      'internal',
      () => ({ kind: 'storage_failed' })
    )
    .exhaustive(() => ({ kind: 'storage_failed' }));
}

/** Read a response body as the shape it should have. */
function readAs<T>(schema: z.ZodType<T>, body: unknown): Fetched<T> {
  const read = schema.safeParse(body);
  if (read.success) return ok(read.data);
  return err([
    {
      code: 'INVALID_JSON',
      message:
        'The contracts service answered in a shape this version cannot read',
      refusal: null,
    },
  ]);
}

/** A response body that is one packet. */
const readPacket = (body: unknown) => readAs(wirePacketSchema, body);

const isElided = (mark: AdoptedSignature | undefined): boolean =>
  mark !== undefined && mark.kind !== 'typed' && mark.dataUrl === '';

/** A list left this packet's drawn or uploaded signature images out. */
function hasElidedMarks(packet: Packet): boolean {
  return packet.recipients.some(
    (recipient) => isElided(recipient.signature) || isElided(recipient.initials)
  );
}

/**
 * A list's copy of a packet, with the signature images an earlier whole load
 * of it brought. A mark belongs to one signing: a signer who had to sign
 * again adopted a new one, so the held image is not theirs any more.
 */
function withKnownMarks(listed: Packet, held: Packet | undefined): Packet {
  if (!held || !hasElidedMarks(listed)) return listed;

  const recipients = listed.recipients.map((recipient): Recipient => {
    const known = findRecipient(held, recipient.id);
    if (!known || known.signedAt !== recipient.signedAt) return recipient;

    const restored = { ...recipient };
    if (isElided(recipient.signature) && !isElided(known.signature)) {
      restored.signature = known.signature;
    }
    if (isElided(recipient.initials) && !isElided(known.initials)) {
      restored.initials = known.initials;
    }
    return restored;
  });
  return { ...listed, recipients };
}

/**
 * The packets of one page that this version can read. One it cannot read is
 * left out rather than hiding every other packet.
 */
function readablePackets(page: readonly unknown[]): Packet[] {
  const packets = page.flatMap((each) => {
    const read = listedPacketSchema.safeParse(each);
    if (!read.success) return [];
    const { marksElided: _marksElided, ...packet } = read.data;
    return [packet];
  });

  const unreadable = page.length - packets.length;
  if (unreadable > 0) {
    Telemetry.warn(
      'contracts: packets this version cannot read were left out',
      {
        'packet.unreadable_count': unreadable,
      }
    );
  }
  return packets;
}

/** Read whole what a list answered with, as one packet. */
async function loadWhole(
  client: ContractsClient,
  packetId: string
): Promise<Fetched<Packet>> {
  return (await client.getPacket({ packetId })).andThen(readPacket);
}

/**
 * Everything the workspace shows, read once as it opens: the databases, and
 * the packets page after page until the service says there are no more or
 * the cap is reached.
 */
async function loadEverything(
  client: ContractsClient,
  held: Workspace | undefined
): Promise<Fetched<Workspace>> {
  const first = (await client.workspace()).andThen((body) =>
    readAs(workspaceSchema, body)
  );
  if (first.isErr()) return err(first.error);

  const packets = readablePackets(first.value.packets);
  let next = first.value.next;
  for (let page = 1; page < MAX_INITIAL_PAGES && next !== undefined; page++) {
    const more = (await client.listPackets({ before: next })).andThen((body) =>
      readAs(packetPageSchema, body)
    );
    if (more.isErr()) return err(more.error);

    packets.push(...readablePackets(more.value.packets));
    // A page that points at itself would never end.
    next = more.value.next === next ? undefined : more.value.next;
  }

  // A packet an earlier visit loaded whole keeps its images.
  const known = new Map(
    (held?.packets ?? []).map((packet) => [packet.id, packet])
  );
  return ok({
    databases: first.value.databases,
    packets: packets.map((packet) =>
      withKnownMarks(packet, known.get(packet.id))
    ),
    asOf: first.value.asOf,
  });
}

/**
 * The packets changed since `since`, each once as it last changed, oldest
 * change first, and the moment to ask from next.
 */
async function loadChanges(
  client: ContractsClient,
  since: string
): Promise<Fetched<{ packets: Packet[]; asOf: string }>> {
  const changed = new Map<string, Packet>();
  let asOf = since;
  let full = true;
  while (full) {
    const answer = (await client.listChanges({ since: asOf })).andThen((body) =>
      readAs(packetChangesSchema, body)
    );
    if (answer.isErr()) return err(answer.error);

    for (const packet of readablePackets(answer.value.packets)) {
      // A later change takes the packet's place at the end.
      changed.delete(packet.id);
      changed.set(packet.id, packet);
    }
    // A full answer means more follow, unless it did not move on at all.
    full =
      answer.value.packets.length >= CHANGES_PAGE_SIZE &&
      answer.value.asOf !== asOf;
    asOf = answer.value.asOf;
  }
  return ok({ packets: [...changed.values()], asOf });
}

/**
 * A changed packet as the workspace keeps it. The change feed answers as a
 * list does, without signature images. A packet held whole stays whole: the
 * images it has are kept, and when the change brought one it lacks, such as
 * a new signature on a packet that is open, it is read whole again.
 */
async function keepWhole(
  client: ContractsClient,
  changed: Packet,
  held: Packet | undefined
): Promise<Packet> {
  const listed = withKnownMarks(changed, held);
  if (!held || hasElidedMarks(held) || !hasElidedMarks(listed)) return listed;

  // If it cannot be read now, opening the packet reads it.
  return (await loadWhole(client, changed.id)).unwrapOr(listed);
}

/**
 * The workspace brought up to date from the change feed: changed packets
 * take the place of the ones held, and new ones go first. A packet removed
 * elsewhere stays until the workspace is opened again.
 */
async function loadLatest(
  client: ContractsClient,
  held: Workspace,
  since: string
): Promise<Fetched<Workspace>> {
  const changes = await loadChanges(client, since);
  if (changes.isErr()) return err(changes.error);

  const known = new Map(held.packets.map((packet) => [packet.id, packet]));
  const changed = new Map<string, Packet>();
  for (const packet of changes.value.packets) {
    const kept = await keepWhole(client, packet, known.get(packet.id));
    changed.set(packet.id, kept);
  }

  const added = [...changed.values()].filter((packet) => !known.has(packet.id));
  return ok({
    databases: held.databases,
    packets: [
      // The feed lists the oldest change first; the newest packet leads.
      ...added.reverse(),
      ...held.packets.map((packet) => changed.get(packet.id) ?? packet),
    ],
    asOf: changes.value.asOf,
  });
}

/**
 * What the workspace query reads. Without a moment to ask for changes from
 * it reads everything; with one, only what changed since.
 */
function loadWorkspace(
  client: ContractsClient,
  held: Workspace | undefined
): Promise<Fetched<Workspace>> {
  return held?.asOf === undefined
    ? loadEverything(client, held)
    : loadLatest(client, held, held.asOf);
}

function workspaceQueryOptions(
  client: ContractsClient,
  queryClient: QueryClient,
  userId: string
) {
  const queryKey = contractsKeys.workspace(userId).queryKey;
  return queryOptions({
    queryKey,
    queryFn: () =>
      throwOnErr(() =>
        loadWorkspace(client, queryClient.getQueryData<Workspace>(queryKey))
      ),
    // Signers act elsewhere; the workspace follows them without a reload.
    refetchInterval: REFRESH_INTERVAL_MS,
    refetchOnWindowFocus: true,
    staleTime: 0,
    // A refresh keeps every row and field it already shows mounted.
    reconcile: 'id',
  });
}

/** Whether bytes start as a PDF does. */
function looksLikePdf(bytes: ArrayBuffer): boolean {
  const header = new TextDecoder().decode(bytes.slice(0, PDF_MAGIC.length));
  return header === PDF_MAGIC;
}

/**
 * Opened PDFs by document id. A document's bytes never change, so each is
 * fetched and opened once; a failed open is forgotten so it can be retried.
 */
function createPdfCache(
  fetchBytes: (
    documentId: string
  ) => ResultAsync<Uint8Array<ArrayBuffer>, ContractsFetchError[]>,
  openPdf: PdfTools['openPdf']
) {
  const opened = new Map<string, ResultAsync<PdfDocument, DocumentError>>();

  const open = (documentId: string) =>
    fetchBytes(documentId)
      .mapErr(toDocumentError)
      .andThen((bytes) =>
        ResultAsync.fromPromise(
          openPdf(bytes.buffer),
          (): DocumentError => ({ kind: 'unreadable' })
        )
      );

  return {
    open(documentId: string): ResultAsync<PdfDocument, DocumentError> {
      const opening = opened.get(documentId) ?? open(documentId);
      opened.set(documentId, opening);
      return opening.mapErr((error) => {
        opened.delete(documentId);
        return error;
      });
    },
    /** Keep a PDF that is already open, such as one just uploaded. */
    keep(documentId: string, pdf: PdfDocument) {
      opened.set(documentId, okAsync(pdf));
    },
    forget(documentId: string) {
      opened.delete(documentId);
    },
  };
}

/** What the service is told to start a packet with. */
function newPacketBody(input: DraftInput) {
  return {
    title: input.title,
    documents: input.documents.map((document) => document.id),
    recipients: input.recipients.map((recipient) => ({
      id: recipient.id,
      name: recipient.name,
      email: recipient.email,
      role: recipient.role,
      isSender: recipient.isSender,
    })),
    signingOrder: input.signingOrder,
    databaseIds: input.databaseIds,
    company: input.company,
    // The service reads a missing cadence as no reminders; the defaults are
    // the same ones a draft gets anywhere else.
    expirationDays: input.expirationDays ?? DEFAULT_EXPIRATION_DAYS,
    reminderDays:
      input.reminderDays === undefined
        ? DEFAULT_REMINDER_DAYS
        : input.reminderDays,
  };
}

/**
 * Contracts kept by the contracts service. Every packet is read once, into
 * one TanStack query, as the workspace opens; from then on the query asks
 * only what changed, every half minute and when the window is focused again.
 * A change made here writes the packet the service answers with into the
 * query instead of reading anything again. PDFs are fetched once and drawn
 * here.
 *
 * Create it under a Solid owner; it stops its clock on cleanup.
 */
export function createServerContracts(
  deps: ServerContractsDeps,
  viewer: Accessor<Viewer>
): ContractsData {
  const { client, queryClient } = deps;
  const userId = viewer().id;
  const queryKey = contractsKeys.workspace(userId).queryKey;
  // The change feed does not report a packet removed elsewhere, so a
  // workspace that opens reads everything once. What an earlier visit held
  // stays on screen until that read answers.
  queryClient.setQueryData<Workspace>(
    queryKey,
    (held) => held && { ...held, asOf: undefined }
  );
  const query = useQuery(
    () => workspaceQueryOptions(client, queryClient, userId),
    () => queryClient
  );
  const workspace = () => (queryReadyGate(query) ? query.data : undefined);

  const [now, setNow] = createSignal(deps.clock());
  const clock = setInterval(() => setNow(deps.clock()), CLOCK_INTERVAL_MS);
  onCleanup(() => clearInterval(clock));

  const pdfs = createPdfCache(
    (documentId) => client.getDocument({ documentId }),
    deps.openPdf
  );

  /**
   * Change what the workspace query holds. A list read that began before
   * the change would put the older packets back, so it is stopped first.
   */
  async function write(change: (held: Workspace) => Workspace): Promise<void> {
    if (queryClient.getQueryData<Workspace>(queryKey) === undefined) return;
    await queryClient.cancelQueries({ queryKey, exact: true });
    queryClient.setQueryData<Workspace>(queryKey, (held) =>
      held ? change(held) : held
    );
  }

  /** Put a packet the service answered with in place of the held one. */
  const store = (packet: Packet, removedId?: string) =>
    write((held) => {
      const kept = held.packets.filter((each) => each.id !== removedId);
      const known = kept.some((each) => each.id === packet.id);
      // A changed packet keeps its place; a new one is the newest.
      const packets = known
        ? kept.map((each) => (each.id === packet.id ? packet : each))
        : [packet, ...kept];
      return { ...held, packets };
    });

  /** A packet the service answered with, once the workspace holds it. */
  const stored = (packet: Packet, removedId?: string) =>
    ResultAsync.fromSafePromise(store(packet, removedId)).map(() => packet);

  /** One packet change: ask the service, then keep what it answers. */
  function change(
    request: ResultAsync<ContractPacket, ContractsFetchError[]>,
    removedId?: string
  ): ResultAsync<Packet, ContractsError> {
    return request
      .andThen(readPacket)
      .mapErr(toContractsError)
      .andThen((packet) => stored(packet, removedId));
  }

  /** Open a file here to count its pages; other formats are refused. */
  function openUpload(file: File): ResultAsync<PdfDocument, DocumentError> {
    const unreadable = (): DocumentError => ({ kind: 'unreadable' });
    return ResultAsync.fromPromise(file.arrayBuffer(), unreadable).andThen(
      (bytes) => {
        if (!looksLikePdf(bytes)) {
          return errAsync<PdfDocument, DocumentError>({ kind: 'not_pdf' });
        }
        return ResultAsync.fromPromise(deps.openPdf(bytes), unreadable);
      }
    );
  }

  function importDocument(
    file: File,
    origin: DocumentOrigin
  ): ResultAsync<PacketDocument, DocumentError> {
    // The service is told the page count; it stores PDFs without opening them.
    return openUpload(file).andThen((pdf) =>
      client
        .importDocument(file, {
          name: file.name.replace(/\.pdf$/i, ''),
          pageCount: pdf.pageCount,
          source: origin.source,
          convertedFrom: origin.convertedFrom,
        })
        .andThen((body) => readAs(packetDocumentSchema, body))
        .mapErr(toDocumentError)
        .map((document) => {
          // Already open here, so it is not fetched back to be shown.
          pdfs.keep(document.id, pdf);
          return document;
        })
    );
  }

  return {
    viewer,
    now,
    loading: () => query.isPending,
    loadFailed: () => query.isLoadingError,
    databases: () => workspace()?.databases ?? NONE,
    packets: () => workspace()?.packets ?? NONE,

    loadPacket: (packetId) =>
      traced('contracts.packet.load', { 'packet.id': packetId }, () => {
        const held = queryClient
          .getQueryData<Workspace>(queryKey)
          ?.packets.find((each) => each.id === packetId);
        if (held && !hasElidedMarks(held)) {
          return okAsync<Packet, ContractsError>(held);
        }
        return new ResultAsync(loadWhole(client, packetId))
          .mapErr(toContractsError)
          .andThen(stored);
      }),

    createDatabase: (name) =>
      traced('contracts.database.create', {}, () =>
        client
          .createDatabase({ name })
          .andThen((body) => readAs(contractDatabaseSchema, body))
          .mapErr(toContractsError)
          .andThen((database) =>
            ResultAsync.fromSafePromise(
              write((held) => ({
                ...held,
                databases: [...held.databases, database],
              }))
            ).map(() => database)
          )
      ),

    importDocument: (file, origin = { source: 'upload' }) =>
      traced(
        'contracts.document.import',
        { 'document.size_bytes': file.size, 'document.source': origin.source },
        () => importDocument(file, origin)
      ),
    openDocument: (documentId) =>
      traced('contracts.document.open', { 'document.id': documentId }, () =>
        pdfs.open(documentId)
      ),
    discardDocument: (documentId) => {
      pdfs.forget(documentId);
      // A document left behind costs space, nothing else.
      return client
        .discardDocument({ documentId })
        .map(() => undefined)
        .orElse(() => ok(undefined));
    },

    createDraft: (input) =>
      traced(
        'contracts.packet.create',
        {
          'packet.document_count': input.documents.length,
          'packet.recipient_count': input.recipients.length,
        },
        () => change(client.createPacket(newPacketBody(input)))
      ),
    saveFields: (packetId, fields) =>
      traced(
        'contracts.packet.place_fields',
        { 'packet.id': packetId, 'packet.field_count': fields.length },
        () => change(client.saveFields({ packetId, fields }))
      ),
    send: (packetId) =>
      traced('contracts.packet.send', { 'packet.id': packetId }, () =>
        change(client.send({ packetId }))
      ),
    remind: (packetId) =>
      traced('contracts.packet.remind', { 'packet.id': packetId }, () =>
        change(client.remind({ packetId }))
      ),
    voidPacket: (packetId, reason) =>
      traced('contracts.packet.void', { 'packet.id': packetId }, () =>
        change(client.voidPacket({ packetId, reason }))
      ),
    markSignedOffline: (packetId) =>
      traced(
        'contracts.packet.mark_signed_offline',
        { 'packet.id': packetId },
        () => change(client.markSignedOffline({ packetId }))
      ),
    replaceDocument: (packetId, documentId, replacement) =>
      traced(
        'contracts.packet.replace_document',
        {
          'packet.id': packetId,
          'document.page_count': replacement.pageCount,
        },
        () =>
          change(
            client.replaceDocument({
              packetId,
              documentId,
              replacementId: replacement.id,
            })
          ).map((packet) => {
            pdfs.forget(documentId);
            return packet;
          })
      ),
    mergePackets: (targetId, sourceId) =>
      traced(
        'contracts.packet.merge',
        { 'packet.id': targetId, 'packet.merged_id': sourceId },
        // The service removes the packet folded in; so does the workspace.
        () => change(client.merge({ packetId: targetId, sourceId }), sourceId)
      ),
    deleteDraft: (packetId) =>
      traced('contracts.packet.delete_draft', { 'packet.id': packetId }, () =>
        client
          .deleteDraft({ packetId })
          .mapErr(toContractsError)
          .andThen(() =>
            ResultAsync.fromSafePromise(
              write((held) => ({
                ...held,
                packets: held.packets.filter((each) => each.id !== packetId),
              }))
            )
          )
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

    verifyLog: async (packet) => {
      const check = await throwOnErr(async () =>
        (await client.checkAuditLog({ packetId: packet.id })).andThen((body) =>
          readAs(auditCheckSchema, body)
        )
      );
      return check.intact;
    },

    signingLink: (packetId, recipientId) =>
      traced('contracts.packet.signing_link', { 'packet.id': packetId }, () =>
        client
          .createSigningLink({ packetId, recipientId })
          .andThen((body) => readAs(signingLinkSchema, body))
          .mapErr(toContractsError)
          .map(({ token }) => deps.signingUrl(token))
      ),
  };
}

/** What a signing link opens, as its query keeps it. */
type OpenedLink = Exclude<SigningSession, { t: 'loading' }>;

const UNAVAILABLE: OpenedLink = { t: 'unavailable' };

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
 * answered fails, and is tried again.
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
    // A signer keeps their place while the network comes back: the page
    // waits rather than telling them their link is dead.
    retry: true,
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

  /** A step the service refused because the link stopped working. */
  function refused(errors: ContractsFetchError[]): ContractsError {
    if (refusalOf(errors)?.code === 'link_unavailable') {
      queryClient.setQueryData<OpenedLink>(queryKey, UNAVAILABLE);
    }
    return toContractsError(errors);
  }

  return {
    session: () =>
      queryReadyGate(query) ? query.data : ({ t: 'loading' } as const),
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
            .mapErr(refused)
            .andThen((body) =>
              readAs(signingSessionSchema, body).mapErr(toContractsError)
            )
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
