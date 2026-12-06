# Database restore rehearsal

The `restore` Pulumi stack starts Connect on the newest available automated
snapshot of the prod database. It runs prod's deployed image, serves one ECS
task at `https://connect-restore.dev.macro.com`, and checks the API and customer
IDs. It has its own KMS key, so existing grants cannot be decrypted or refreshed
there. The integration suite uses a new customer and DCR apps only. This proves
that the snapshot can boot and serve those checks; it does not prove that prod's
OAuth grants work in the copy. A real restore keeps prod's grant key.

From the repository root, with Pulumi and AWS access, `jq`, `base64`, and a
local Rust toolchain:

```sh
connect/tooling/restore-rehearsal.sh up
connect/tooling/restore-rehearsal.sh check
connect/tooling/restore-rehearsal.sh down
```

Supply `CONNECT_OPERATOR_KEY` and `CONNECT_ADMIN_TOTP_SECRET` (the operator
API's second factor) through your secret environment, without putting them in
shell history. `up` prints the selected snapshot and the path to a
mode-600 integration key file. Run all three commands on the same machine;
`down` removes that file after destroying the stack. Always run `down`, including
after a failed check or partial `up`. Allow roughly 20–45 minutes for RDS
restore and ECS startup, plus time for the integration suite. Destroy can take
another 10–30 minutes. AWS charges for the scratch resources while they exist.

## Real restore

For a host or zone failure, use the prod database's multi-AZ failover first.
For data loss or corruption, choose a snapshot within prod's 14-day automated
backup retention. In `infra/stacks/macro-connect/index.ts`, set `snapshotIdentifier` on the prod
database resource to that snapshot and use Pulumi to preview the prod stack.
Read the preview for a database replacement and its dependent changes before
applying anything. The existing identifier, deletion protection, and Pulumi
protection need a planned Pulumi replacement sequence and downtime; change
them through Pulumi, never an AWS write command. Keep prod's KMS grant key and
credentials for the restored service. After the restore, verify `/health`, the
catalog, customer data, and a real grant before admitting traffic.
