---
name: connect-live-check
description: Check one Macro Connect app for real, end to end. Use when asked to live-check or conformance-test an app, before an app's `status` becomes `live`, or when the scheduled live check reports an app as FAIL or SKIP.
---

# Live-check one app

One app per run: a real consent as `connect@macro.com` through Connect dev,
then a real read through Connect. Read `connect/docs/testing.md` (the live check
section) and `connect/docs/test-accounts.md` first.

Never, in any step:

- call a tool that writes, sends, or deletes, or approve one a vendor suggests;
- connect or read any account but `connect@macro.com`'s own test workspace
  (never a Macro workspace, never a real user's data);
- print, log, paste, or commit a token, the customer key, or a password,
  or put one in a command's arguments (pipe them; `connect_integration`
  reads the key from the environment and redacts its own output);
- email or message a vendor: a vendor problem goes in the record, and any
  correspondence is `connect-submission`'s;
- solve a CAPTCHA or device check: that goes to the human queue in `connect/STATUS.md`.

1. **Set up.** The app must be `live` in the Connect you check (dev serves
   what is merged; for an app not yet live, check a Connect built from the
   branch). The test grants live under Macro dev's customer, as user
   `macro|connect@macro.com`, the user the scheduled check reads. Put that
   customer's key in `CONNECT_IT_CUSTOMER_KEY` without printing it (Tod:
   `$TOD useCredential` with `CONNECT_MACRO_DEV_CUSTOMER_KEY`), and start
   Connect's browser if it isn't running:

   ```sh
   connect/tooling/browser/run.sh   # only if http://localhost:9333 does not answer
   ```

2. **See what's there.** Run the check before consenting, from the repository root in `nix develop` (the first build there is long). `PASS` means the
   consent already exists: skip to step 5. `SKIP` means consent is missing, and a
   `FAIL` reading `needs_reauth` means it must be given again: continue.

   ```sh
   cargo run --quiet -p connect_integration -- --live \
     --base-url https://connect-dev.macro.com --user 'macro|connect@macro.com' --app <id>
   ```

3. **Create a connect session** and open it in Connect's browser. That
   customer allows only Macro dev's redirect origin. The key reaches curl on
   stdin (`printf` is a shell builtin), never in its arguments, which every
   process on the machine can read:

   ```sh
   url="$(printf 'authorization: Bearer %s\n' "$CONNECT_IT_CUSTOMER_KEY" \
     | curl -sS -m10 https://connect-dev.macro.com/v1/connect-sessions \
     -H @- -H 'content-type: application/json' \
     -d '{"external_user_id":"macro|connect@macro.com","app_id":"<id>","redirect_url":"https://document-cognition-dev.macro.com/pipedream/mcp/connect/callback?app_slug=<id>"}' \
     | jq -r .connect_url)"
   bun connect/tooling/browser/cdp.ts open "$url"
   ```

4. **Consent** as `connect@macro.com`, in the vendor's test workspace from
   `connect/docs/test-accounts.md` (create one per that page if the vendor has none,
   and add its row). Grant the narrowest access the screen offers: read-only
   where it is a choice, one workspace where it asks. Sign-in and 2FA are
   ours (`CONNECT_ACCOUNT_*`, piped to `cdp.ts type -`). Done when the
   browser lands on Macro dev's callback with no `error` in the URL. Submit
   consent once: a double submit reuses the state and can leave no
   connection. A background tab needs `/json/activate` before clicks.

5. **Read.** Run the command from step 2 again.

6. **Judge.** Pass is all of:
   - the line is `PASS <id>: ...`;
   - it names a tool (`... <tool> ok`). If it says `tools/list counts as the
     read`, the app has no usable entry in `READ_TOOLS`
     (`crates/connect_integration/src/live.rs`): pick a read-only tool from the
     server's own `tools/list` (a get-me, list, or search that needs no
     arguments), add it, and run again. Leave `tools/list` as the read only
     when the server has no such tool, and say so in the record;
   - for a refresh: a later run, after the token's lifetime, says
     `token refreshed`. One run cannot show it; note the date it was first seen.

   `FAIL` is a finding, not something to retry until it passes: keep the
   line, and look at Connect's logs for that app before touching anything.

7. **Record.**
   - `connect/docs/catalog.md`, the app's Conformance row: the date, "live check on
     dev", the tool count, the tool read, and whether a refresh was seen.
   - `connect/docs/test-accounts.md`: a new or changed test workspace.
   - `connect/submissions/<vendor>.md` log, for an `own_app` app: one dated line.
   - A failure you can't fix in this run: `connect/STATUS.md`, with the `FAIL` line.
   Never record a token, a key, or data read from the account.

Done when the app has a dated `PASS` with a named read in its Conformance
row, or its `FAIL` or human-only blocker is in `connect/STATUS.md` with the exact line.
