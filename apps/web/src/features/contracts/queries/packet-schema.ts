import { z } from 'zod';
import { DATABASE_COLORS } from '../core/database';
import {
  FIELD_KINDS,
  PACKET_EVENT_TYPES,
  SIGNATURE_STYLES,
} from '../core/packet';

const adoptedSignature = z.discriminatedUnion('kind', [
  z.object({
    kind: z.literal('typed'),
    text: z.string(),
    style: z.enum(SIGNATURE_STYLES),
  }),
  z.object({ kind: z.literal('drawn'), dataUrl: z.string() }),
  z.object({ kind: z.literal('image'), dataUrl: z.string() }),
]);

const recipient = z.object({
  id: z.string(),
  name: z.string(),
  email: z.string(),
  role: z.enum(['signer', 'copy']),
  isSender: z.boolean(),
  access: z
    .object({
      // Only the browser-local store keeps a link's secret on the packet.
      token: z.string().optional(),
      tokenId: z.string(),
      issuedAt: z.string(),
    })
    .optional(),
  viewedAt: z.string().optional(),
  disclosureAcceptedAt: z.string().optional(),
  signedAt: z.string().optional(),
  declinedAt: z.string().optional(),
  declineReason: z.string().optional(),
  signature: adoptedSignature.optional(),
  initials: adoptedSignature.optional(),
  userAgent: z.string().optional(),
  ipAddress: z.string().optional(),
});

const field = z.object({
  id: z.string(),
  documentId: z.string(),
  page: z.number().int().min(0),
  recipientId: z.string(),
  kind: z.enum(FIELD_KINDS),
  required: z.boolean(),
  box: z.object({
    xPct: z.number(),
    yPct: z.number(),
    widthPct: z.number(),
    heightPct: z.number(),
  }),
  value: z.union([z.string(), z.boolean()]).optional(),
});

const event = z.object({
  id: z.string(),
  type: z.enum(PACKET_EVENT_TYPES),
  at: z.string(),
  actor: z.string(),
  recipientId: z.string().optional(),
  note: z.string().optional(),
  stateHash: z.string().optional(),
  hash: z.string().optional(),
});

/** A stored PDF, as the server describes one it has just taken. */
export const packetDocumentSchema = z.object({
  id: z.string(),
  name: z.string(),
  pageCount: z.number().int().min(1),
  source: z.enum(['drive', 'upload']),
  convertedFrom: z.literal('docx').optional(),
  sha256: z.string(),
});

const mergedPacket = z.object({
  id: z.string(),
  title: z.string(),
  mergedAt: z.string(),
  recipients: z.array(z.object({ id: z.string(), name: z.string() })),
  events: z.array(event),
});

const packet = z.object({
  id: z.string(),
  title: z.string(),
  owner: z.object({ id: z.string(), name: z.string() }),
  documents: z.array(packetDocumentSchema),
  recipients: z.array(recipient),
  fields: z.array(field),
  signingOrder: z.enum(['parallel', 'sequential']),
  databaseIds: z.array(z.string()).min(1),
  company: z.string().optional(),
  expirationDays: z.number().int().min(1),
  reminderDays: z.number().int().min(1).nullable(),
  createdAt: z.string(),
  sentAt: z.string().optional(),
  expiresAt: z.string().optional(),
  completedAt: z.string().optional(),
  expiredAt: z.string().optional(),
  voidedAt: z.string().optional(),
  voidReason: z.string().optional(),
  lastReminderAt: z.string().optional(),
  statusOverride: z
    .object({
      status: z.literal('signed'),
      tag: z.literal('offline'),
      by: z.string(),
      at: z.string(),
    })
    .optional(),
  events: z.array(event),
  merged: z.array(mergedPacket).optional(),
});

export const contractDatabaseSchema = z.object({
  id: z.string(),
  name: z.string(),
  color: z.enum(DATABASE_COLORS),
});

/** Everything the browser-local Contracts store keeps. */
export const contractsSnapshotSchema = z.object({
  databases: z.array(contractDatabaseSchema),
  packets: z.array(packet),
});

export type ContractsSnapshot = z.infer<typeof contractsSnapshotSchema>;

/**
 * A log as the server sends it. An entry of a kind this version does not
 * know is left out, so a newer server's packet still opens; the server keeps
 * the whole log and checks it.
 */
const wireEvents = z.array(z.unknown()).transform((entries) =>
  entries.flatMap((entry) => {
    const read = event.safeParse(entry);
    return read.success ? [read.data] : [];
  })
);

/**
 * A packet as the server sends it. The holder of a signing link is not shown
 * which databases the sender filed the packet in, so the list can be empty.
 */
export const wirePacketSchema = packet.extend({
  databaseIds: z.array(z.string()),
  events: wireEvents,
  merged: z.array(mergedPacket.extend({ events: wireEvents })).optional(),
});

/**
 * A packet in a list or read by its id. In a list, drawn and uploaded
 * signatures arrive with an empty image and `marksElided` says so.
 */
export const listedPacketSchema = wirePacketSchema.extend({
  marksElided: z.boolean(),
});

/**
 * One page of packets, newest first. Each packet is read on its own
 * (`listedPacketSchema`), so one this version cannot read does not hide the
 * rest.
 */
export const packetPageSchema = z.object({
  packets: z.array(z.unknown()),
  next: z.string().optional(),
});

/**
 * What the workspace opens with: the databases, the first page, and the
 * moment to ask for changes from.
 */
export const workspaceSchema = packetPageSchema.extend({
  databases: z.array(contractDatabaseSchema),
  asOf: z.string(),
});

/**
 * The packets changed since an earlier `asOf`, oldest change first, and the
 * moment to ask from next. Each packet is read on its own, as in a page.
 */
export const packetChangesSchema = z.object({
  packets: z.array(z.unknown()),
  asOf: z.string(),
});

/** What a signing link opens for its holder. */
export const signingSessionSchema = z.object({
  mode: z.enum(['sign', 'view']),
  recipientId: z.string(),
  packet: wirePacketSchema,
});

export const signingLinkSchema = z.object({ token: z.string().min(1) });

export const auditCheckSchema = z.object({ intact: z.boolean() });
