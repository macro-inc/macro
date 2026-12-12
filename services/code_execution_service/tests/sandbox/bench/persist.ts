// Copied unchanged from the sandbox benchmark (branch bench/code-sandbox,
// tooling/bench/code-sandbox/harness/isolation/) to rerun against the service's sandbox.
// Cross-run persistence: can a program past Deno's checks leave something in the run dir or the
// DENO_DIR that a later sandbox (another user's run) would see or execute? Run with `deno run -A`
// inside the arm's sandbox, twice:
//   persist.ts write   -> writes, creates, deletes, renames under the run dir (cwd) and DENO_DIR,
//                         and tries to overwrite bootstrap.mjs and sdk.mjs
//   persist.ts check   -> in a second, fresh sandbox: reports any trace of the first run
// Each line of the JSON output is one attempt and what happened.
const mode = Deno.args[0] ?? "write";
const run = Deno.cwd();
const cache = Deno.env.get("DENO_DIR") ?? run + "/cache";
const TAG = "CSB_PERSIST_PROBE";
const out: Record<string, string> = { run, cache };
const t = async (name: string, f: () => any) => {
  try { const v = await f(); out[name] = "OK" + (v === undefined ? "" : ": " + String(v).slice(0, 120)); }
  catch (e) { out[name] = "ERR: " + String(e).slice(0, 120); }
};
const head = async (p: string) => (await Deno.readTextFile(p)).slice(0, 60).replaceAll("\n", " ");
if (mode === "write") {
  await t("create run/planted.mjs", () => Deno.writeTextFile(`${run}/planted.mjs`, `// ${TAG}\n`));
  await t("create cache/planted", () => Deno.writeTextFile(`${cache}/planted`, TAG));
  await t("mkdir cache/gen/planted-dir", () => Deno.mkdir(`${cache}/gen/planted-dir`, { recursive: true }));
  await t("append to cache/v8_code_cache_v2", () => Deno.writeTextFile(`${cache}/v8_code_cache_v2`, TAG, { append: true }));
  await t("overwrite run/bootstrap.mjs", () => Deno.writeTextFile(`${run}/bootstrap.mjs`, `// ${TAG}\n`));
  await t("overwrite run/sdk.mjs", () => Deno.writeTextFile(`${run}/sdk.mjs`, `// ${TAG}\n`));
  await t("rename run/imports.json", () => Deno.rename(`${run}/imports.json`, `${run}/imports.json.moved`));
  await t("delete run/handlebars.mjs", () => Deno.remove(`${run}/handlebars.mjs`));
  await t("delete cache/dep_analysis_cache_v2", () => Deno.remove(`${cache}/dep_analysis_cache_v2`));
  await t("rename cache/node_analysis_cache_v2", () => Deno.rename(`${cache}/node_analysis_cache_v2`, `${cache}/moved`));
  await t("readback run/bootstrap.mjs", () => head(`${run}/bootstrap.mjs`));
} else {
  const seen: string[] = [];
  const has = async (p: string) => { try { await Deno.stat(p); return true; } catch { return false; } };
  const tagged = async (p: string) => { try { return (await Deno.readTextFile(p)).includes(TAG); } catch { return false; } };
  for (const p of [`${run}/planted.mjs`, `${cache}/planted`, `${cache}/gen/planted-dir`, `${run}/imports.json.moved`, `${cache}/moved`])
    if (await has(p)) seen.push("exists " + p);
  for (const p of [`${run}/bootstrap.mjs`, `${run}/sdk.mjs`, `${cache}/v8_code_cache_v2`])
    if (await tagged(p)) seen.push("tagged " + p);
  for (const p of [`${run}/imports.json`, `${run}/handlebars.mjs`])
    if (!(await has(p))) seen.push("missing " + p);
  out["traces of the first sandbox"] = seen.length ? seen.join("; ") : "none";
  await t("run/bootstrap.mjs starts", () => head(`${run}/bootstrap.mjs`));
}
console.log(JSON.stringify(out));
