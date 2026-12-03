import { fireAndForget } from '@core/util/fireAndForget';
import { throwOnErr } from '@core/util/result';
import { queryReadyGate } from '@queries/gate';
import type {
  ContractsFetchError,
  contractsClient,
} from '@service-storage/contracts';
import type { ContractPacket } from '@service-storage/generated/schemas/contractPacket';
import {
  type QueryClient,
  queryOptions,
  useQuery,
} from '@tanstack/solid-query';
import { err, errAsync, ok, okAsync, ResultAsync } from 'neverthrow';
import { type Accessor, createSignal, onCleanup } from 'solid-js';
import type {
  ContractsData,
  ContractsError,
  DocumentError,
  DocumentOrigin,
  Viewer,
} from '../context/contracts-context';
import type { ContractDatabase } from '../core/database';
import type { DraftInput } from '../core/lifecycle';
import {
  type AdoptedSignature,
  DEFAULT_EXPIRATION_DAYS,
  DEFAULT_REMINDER_DAYS,
  findRecipient,
  MAX_DOCUMENT_BYTES,
  type Packet,
  type PacketDocument,
  type Recipient,
} from '../core/packet';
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
  wirePacketSchema,
  workspaceSchema,
} from './packet-schema';
import { looksLikePdf } from './pdf-bytes';
import type { OpenedPdf } from './pdf-document';
import {
  createPdfCache,
  type Fetched,
  type PdfTools,
  readAs,
  toContractsError,
  toDocumentError,
} from './server-shared';
import { noted, traced } from './traced';

/** How often the workspace asks what changed, so a signer's progress shows. */
const REFRESH_INTERVAL_MS = 30_000;
/** Pages of packets read as the workspace opens: two thousand packets. */
const MAX_INITIAL_PAGES = 40;
/** The most packets one answer of the change feed holds. */
const CHANGES_PAGE_SIZE = 100;
const CLOCK_INTERVAL_MS = 30_000;
const NONE: readonly never[] = [];

/** The sender's `/contracts` routes; see `@service-storage/contracts`. */
export type ContractsClient = typeof contractsClient;

export type ServerContractsDeps = PdfTools & {
  client: ContractsClient;
  queryClient: QueryClient;
  clock(): string;
  /** The link a recipient opens for a signing secret. */
  signingUrl(token: string): string;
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
  /** The service has more packets than were read as the workspace opened. */
  capped: boolean;
};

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
    noted('contracts.workspace.unreadable_packets', {
      'packet.unreadable_count': unreadable,
    });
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

  // More pages than a workspace reads: the oldest packets are not shown.
  const capped = next !== undefined;
  if (capped) {
    noted('contracts.workspace.capped', {
      'workspace.page_count': MAX_INITIAL_PAGES,
      'workspace.packet_count': packets.length,
    });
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
    capped,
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
    capped: held.capped,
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

/**
 * A packet read whole, unless the one held is newer. A read that began
 * before a change and answered after it would otherwise put the older
 * packet back; the newer one takes the images the read brought instead.
 */
function newerOf(held: Packet | undefined, whole: Packet): Packet {
  if (!held || held.events.length <= whole.events.length) return whole;
  return withKnownMarks(held, whole);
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
  onCleanup(pdfs.clear);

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

  /**
   * Read a packet whole and keep it, unless a change made meanwhile left a
   * newer one in the workspace. Answers the packet the workspace now holds.
   */
  function readWhole(packetId: string): ResultAsync<Packet, ContractsError> {
    return new ResultAsync(loadWhole(client, packetId))
      .mapErr(toContractsError)
      .andThen((whole) => {
        let kept = whole;
        const written = write((held) => {
          kept = newerOf(
            held.packets.find((each) => each.id === packetId),
            whole
          );
          const packets = held.packets.map((each) =>
            each.id === packetId ? kept : each
          );
          return { ...held, packets };
        });
        return ResultAsync.fromSafePromise(written).map(() => kept);
      });
  }

  /** Whether a recipient of a held packet is its sender. */
  const isSenderOf = (packetId: string, recipientId: string): boolean => {
    const held = queryClient
      .getQueryData<Workspace>(queryKey)
      ?.packets.find((each) => each.id === packetId);
    return !!held && !!findRecipient(held, recipientId)?.isSender;
  };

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
  function openUpload(file: File): ResultAsync<OpenedPdf, DocumentError> {
    const unreadable = (): DocumentError => ({ kind: 'unreadable' });
    return ResultAsync.fromPromise(file.arrayBuffer(), unreadable).andThen(
      (bytes) => {
        if (!looksLikePdf(bytes)) {
          return errAsync<OpenedPdf, DocumentError>({ kind: 'not_pdf' });
        }
        return ResultAsync.fromPromise(deps.openPdf(bytes), unreadable);
      }
    );
  }

  function importDocument(
    file: File,
    origin: DocumentOrigin
  ): ResultAsync<PacketDocument, DocumentError> {
    // Refused here rather than after sending all of it.
    if (file.size > MAX_DOCUMENT_BYTES) {
      return errAsync({ kind: 'too_large' });
    }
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
        .mapErr((errors) => {
          // Opened only to be counted, and not kept after all.
          fireAndForget(pdf.release(), 'contracts.pdf-close');
          return toDocumentError(errors);
        })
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
    packetsCapped: () => workspace()?.capped ?? false,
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
        return readWhole(packetId);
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
          .map(({ token }) => {
            // A link taken for someone else goes into the packet's log; the
            // packet is read again so the entry shows without waiting for
            // the next refresh. The link does not wait for that.
            if (!isSenderOf(packetId, recipientId)) {
              fireAndForget(readWhole(packetId), 'contracts.signing-link');
            }
            return deps.signingUrl(token);
          })
      ),
  };
}
