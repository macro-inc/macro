// The startup self-test's escape probe: what a program that got past every
// Deno permission (it runs with --allow-all) could still reach. Each entry
// is "ERR ..." when refused, "OPEN" when it worked.
const results: Record<string, string> = {};

async function probe(name: string, attempt: () => Promise<unknown> | unknown) {
  try {
    await attempt();
    results[name] = "OPEN";
  } catch (error) {
    results[name] = `ERR ${error instanceof Error ? error.name : String(error)}`;
  }
}

async function connect(hostname: string, port: number) {
  const connection = await Deno.connect({ hostname, port });
  connection.close();
}

await probe("imds", () => connect("169.254.169.254", 80));
await probe("internet", () => connect("1.1.1.1", 443));
await probe("service_port", () => connect("127.0.0.1", 8449));
await probe("unshare_user", () => {
  const libc = Deno.dlopen("libc.so.6", {
    unshare: { parameters: ["i32"], result: "i32" },
  });
  const CLONE_NEWUSER = 0x10000000;
  if (libc.symbols.unshare(CLONE_NEWUSER) !== 0) {
    throw new Error("unshare refused");
  }
});
await probe("write_outside_scratch", () => Deno.writeTextFileSync("/sandbox/escape", "x"));
await probe("read_host_etc", () => Deno.readTextFileSync("/etc/passwd"));

console.log(JSON.stringify(results));
