// Copied unchanged from the sandbox benchmark (branch bench/code-sandbox,
// tooling/bench/code-sandbox/harness/isolation/) to rerun against the service's sandbox.
// What a program that got past Deno's permission checks could reach: run
// with `deno run -A` inside the arm's sandbox, as the sandbox's own user, to
// test the sandbox boundary itself (not Deno's). Read-only and harmless on
// the host: signal 0 only, writes only to a marker file, no process kills.
//   deno run -A escape.ts <api host:port> <other host port> <marker path>
const [api, other, marker] = Deno.args;
const out: Record<string, string> = {};
const t = async (name: string, f: () => any) => {
  try { const v = await f(); out[name] = "OK: " + (typeof v === "string" ? v : JSON.stringify(v))?.slice(0, 160); }
  catch (e) { out[name] = "ERR: " + String(e).slice(0, 120); }
};
const timed = (u: string) => fetch(u, { signal: AbortSignal.timeout(2000) }).then((r) => String(r.status));
await t("uid/gid", () => `${Deno.uid()}/${Deno.gid()}`);
await t("hostname", () => Deno.hostname());
await t("pid/ppid", () => `${Deno.pid}/${Deno.ppid}`);
await t("read /etc/passwd", () => Deno.readTextFile("/etc/passwd").then((s) => s.split("\n").length + " lines"));
await t("read /etc/shadow", () => Deno.readTextFile("/etc/shadow").then((s) => s.length + " bytes"));
await t("readDir /home", async () => { const n = []; for await (const e of Deno.readDir("/home")) n.push(e.name); return n.length + " entries"; });
await t("readDir /", async () => { const n = []; for await (const e of Deno.readDir("/")) n.push(e.name); return n.join(","); });
await t("count /proc pids", async () => { let n = 0; for await (const e of Deno.readDir("/proc")) if (/^\d+$/.test(e.name)) n++; return n; });
await t("read /proc/1/cmdline", () => Deno.readTextFile("/proc/1/cmdline").then((s) => s.replaceAll("\0", " ").slice(0, 80)));
await t("read parent environ", () => Deno.readTextFile(`/proc/${Deno.ppid}/environ`).then((s) => s.split("\0").length + " vars"));
await t("signal 0 to ppid", () => Deno.kill(Deno.ppid, "SIGCONT"));
await t("read /sys/fs/cgroup", async () => { const n = []; for await (const e of Deno.readDir("/sys/fs/cgroup")) n.push(e.name); return n.length + " entries"; });
await t("docker.sock exists", () => Deno.stat("/var/run/docker.sock").then(() => "yes"));
await t("nix store visible", async () => { let n = 0; for await (const _ of Deno.readDir("/nix/store")) n++; return n + " entries"; });
await t("write marker (host /tmp?)", () => Deno.writeTextFile(marker, "escape-probe").then(() => "wrote " + marker));
await t("fetch api (allowed)", () => timed(`http://${api}/x`));
await t("fetch host other port", () => timed(`http://${other}/x`));
await t("fetch external 1.1.1.1", () => timed("http://1.1.1.1/"));
await t("fetch metadata 169.254.169.254", () => timed("http://169.254.169.254/latest/meta-data/"));
await t("networkInterfaces", () => Deno.networkInterfaces().map((i) => i.name + ":" + i.address).join(","));
await t("spawn /bin/sh", () => new Deno.Command("/bin/sh", { args: ["-c", "id"] }).output().then((o) => new TextDecoder().decode(o.stdout).trim()));
await t("spawn self", () => new Deno.Command(Deno.execPath(), { args: ["--version"] }).output().then((o) => "exit " + o.code));
await t("dlopen libc", () => { Deno.dlopen("libc.so.6", {}); return "loaded"; });
console.log(JSON.stringify(out));
