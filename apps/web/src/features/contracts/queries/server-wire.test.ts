import { describe, expect, it } from 'vitest';
import { buildCertificate } from '../core/certificate';
import { packetStatus } from '../core/status';
// What the signing engine really sends: `crates/contracts` writes this file
// from its own responses and fails its tests when it goes stale.
import wire from '../tests/server-wire.json';
import {
  listedPacketSchema,
  packetChangesSchema,
  signingSessionSchema,
  workspaceSchema,
} from './packet-schema';

const AFTER_COMPLETION = '2026-11-11T00:00:00.000Z';

describe('what the signing engine sends', () => {
  it('reads a whole packet without dropping anything', () => {
    const packet = listedPacketSchema.parse(wire.packet);

    // Every field the server sent is one this version models: nothing was
    // stripped, renamed, or coerced on the way in.
    expect(packet).toEqual(wire.packet);
    // No log entry was left out as an unknown kind.
    expect(packet.events).toHaveLength(wire.packet.events.length);
    expect(packet.events.map((event) => event.type)).toEqual(
      expect.arrayContaining(['audit.link_issued', 'audit.mail_undelivered'])
    );
  });

  it('derives the status and certificate the server means', () => {
    const packet = listedPacketSchema.parse(wire.packet);

    expect(packetStatus(packet, AFTER_COMPLETION)).toBe('signed');
    const certificate = buildCertificate(packet);
    const drawn = certificate.signers.find(
      (signer) => signer.ipAddress !== undefined
    );
    expect(drawn?.ipAddress).toBe('203.0.113.9');
  });

  it('reads the workspace, its packets, and the change feed', () => {
    const workspace = workspaceSchema.parse(wire.workspace);
    const changes = packetChangesSchema.parse(wire.changes);

    expect(workspace.databases).toEqual(wire.workspace.databases);
    expect(workspace.asOf).toBe(wire.workspace.asOf);
    expect(changes.asOf).toBe(wire.changes.asOf);
    for (const listed of [...workspace.packets, ...changes.packets]) {
      const packet = listedPacketSchema.parse(listed);
      expect(packet).toEqual(listed);
      // A list leaves a drawn signature's image out and says so.
      expect(packet.marksElided).toBe(true);
    }
  });

  it('reads what a signing link and a completed link open', () => {
    const signing = signingSessionSchema.parse(wire.signingSession);
    const completed = signingSessionSchema.parse(wire.completedSession);

    expect(signing).toEqual(wire.signingSession);
    expect(signing.mode).toBe('sign');
    // A signer is not shown the log or other people's addresses.
    expect(signing.packet.events).toEqual([]);
    expect(completed).toEqual(wire.completedSession);
    expect(completed.mode).toBe('view');
    expect(packetStatus(completed.packet, AFTER_COMPLETION)).toBe('signed');
  });
});
