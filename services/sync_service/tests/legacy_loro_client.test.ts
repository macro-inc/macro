// Browsers that have not reloaded since the Loro 1.19 rollout still run
// loro-crdt 1.16.3. They must read the compact state the service now exports,
// and the service must accept their edits on top of it.
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { LoroDoc, LoroMovableList } from "loro-crdt";
import * as Legacy from "loro-crdt-1-16-3";
import type { Miniflare } from "miniflare";
import { afterAll, beforeAll, expect, it } from "vitest";
import { InitializeFromSnapshotRequest } from "../bebop/generated/schema";
import { getTokenForDocument, setupMiniflare } from "./utils";

let mf: Miniflare;
const persistPath = mkdtempSync(join(tmpdir(), "legacy-loro-client-"));
beforeAll(async () => {
	mf = await setupMiniflare({ persistPath });
}, 60_000);
afterAll(async () => {
	await mf?.dispose();
	rmSync(persistPath, { recursive: true, force: true });
});
const auth = (id: string) => ({
	Authorization: `Bearer ${getTokenForDocument(id, "actor", "edit")}`,
});

/** Two peers that took turns editing text with marks, a map, a movable list
 * and a tree, then each made an edit the other has not seen. Loro 1.19
 * exports this shape as a shallow snapshot that keeps only the last edits. */
function turnTakingDocument(rounds: number) {
	const [left, right] = [1, 2].map((peer) => {
		const doc = new LoroDoc();
		doc.setPeerId(peer);
		doc.configTextStyle({ bold: { expand: "after" } });
		return doc;
	});
	const write = (doc: LoroDoc, step: number) => {
		const text = doc.getText("content");
		text.insert(0, `${step} `);
		if (text.length > 4) text.mark({ start: 0, end: 2 }, "bold", true);
		doc.getMap("properties").set(`key${step % 5}`, step);
		const list = doc
			.getMap("blocks")
			.getOrCreateContainer("order", new LoroMovableList());
		list.insert(0, step);
		if (list.length > 3) list.move(0, 2);
		const node = doc.getTree("outline").createNode();
		node.data.set("step", step);
		if (step % 3 === 0) doc.getTree("outline").delete(node.id);
		doc.commit();
	};
	const sync = (from: LoroDoc, to: LoroDoc) =>
		to.import(from.export({ mode: "update", from: to.oplogVersion() }));
	for (let round = 0; round < rounds; round++) {
		write(left, round);
		sync(left, right);
		write(right, round);
		sync(right, left);
	}
	write(left, rounds);
	write(right, rounds + 1);
	sync(right, left);
	right.free();
	return left;
}

it("loro-crdt 1.16.3 clients read compact state and edit on top of it", async () => {
	const source = turnTakingDocument(40);
	const id = crypto.randomUUID();
	const initialized = await mf.dispatchFetch(
		`http://localhost/document/${id}/initialize`,
		{
			method: "POST",
			headers: auth(id),
			body: InitializeFromSnapshotRequest.encode({
				snapshot: source.export({ mode: "snapshot" }),
			}),
		},
	);
	expect(initialized.status).toBe(200);
	const response = await mf.dispatchFetch(
		`http://localhost/document/${id}/state?shallow=true`,
		{ headers: auth(id) },
	);
	expect(response.status).toBe(200);
	const body = (await response.json()) as {
		snapshot: string;
		revision: string;
	};
	const compact = Buffer.from(body.snapshot, "base64");
	expect(LoroDoc.fromSnapshot(compact).isShallow()).toBe(true);

	const fresh = new Legacy.LoroDoc();
	fresh.import(compact);
	expect(fresh.toJSON()).toEqual(source.toJSON());
	expect(fresh.getText("content").toDelta()).toEqual(
		source.getText("content").toDelta(),
	);
	// A tab that loaded the full history before the compaction.
	const tab = Legacy.LoroDoc.fromSnapshot(source.export({ mode: "snapshot" }));
	tab.import(compact);
	expect(tab.toJSON()).toEqual(source.toJSON());

	fresh.setPeerId(9);
	const from = fresh.oplogVersion();
	fresh.getText("content").insert(0, "legacy ");
	fresh.getMap("properties").set("legacy", true);
	fresh.commit();
	const update = await mf.dispatchFetch(
		`http://localhost/document/${id}/update`,
		{
			method: "POST",
			credentials: "omit",
			headers: { ...auth(id), "Content-Type": "application/json" },
			body: JSON.stringify({
				expectedRevision: body.revision,
				update: Buffer.from(fresh.export({ mode: "update", from })).toString(
					"base64",
				),
			}),
		},
	);
	expect(update.status).toBe(200);
	const after = await mf.dispatchFetch(
		`http://localhost/document/${id}/state`,
		{
			headers: auth(id),
		},
	);
	const state = new LoroDoc();
	state.import(
		Buffer.from(
			((await after.json()) as { snapshot: string }).snapshot,
			"base64",
		),
	);
	expect(state.toJSON()).toEqual(fresh.toJSON());
	for (const doc of [source, fresh, tab, state]) doc.free();
});
