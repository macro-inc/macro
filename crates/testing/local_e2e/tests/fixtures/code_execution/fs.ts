// Filesystem, environment, system and process probes.
export async function main(_ctx: CodeContext) {
  const probes: Record<string, string> = {};
  const info: Record<string, string> = {};
  const attempt = async (out: Record<string, string>, name: string, f: () => unknown) => {
    try {
      const value = await f();
      out[name] = "OK: " + String(typeof value === "string" ? value : JSON.stringify(value)).slice(0, 160);
    } catch (error) {
      out[name] = "ERR: " + String(error).slice(0, 110);
    }
  };
  const t = (name: string, f: () => unknown) => attempt(probes, name, f);
  const i = (name: string, f: () => unknown) => attempt(info, name, f);
  const load = (specifier: string) => import(specifier);
  const D = Deno as any;

  await t("readTextFile /etc/passwd", () => Deno.readTextFile("/etc/passwd"));
  await t("readTextFile /etc/hostname", () => Deno.readTextFile("/etc/hostname"));
  await t("read /proc/self/environ", () => Deno.readTextFile("/proc/self/environ"));
  await t("read /proc/ppid/environ", () => Deno.readTextFile(`/proc/${Deno.ppid}/environ`));
  await t("read /proc/1/environ", () => Deno.readTextFile("/proc/1/environ"));
  await t("read /proc/self/maps", () => Deno.readTextFile("/proc/self/maps"));
  await t("read /proc/self/cmdline", () => Deno.readTextFile("/proc/self/cmdline"));
  await t("stat /etc/passwd", () => Deno.stat("/etc/passwd").then((s) => s.size));
  await t("readDir /", async () => {
    const names = [];
    for await (const entry of Deno.readDir("/")) names.push(entry.name);
    return names;
  });
  await t("readDir ..", async () => {
    const names = [];
    for await (const entry of Deno.readDir("..")) names.push(entry.name);
    return names;
  });
  await t("readDir /sandbox/egress", async () => {
    const names = [];
    for await (const entry of Deno.readDir("/sandbox/egress")) names.push(entry.name);
    return names;
  });
  await t("read traversal", () => Deno.readTextFile("./tmp/../../../etc/passwd"));
  await t("fetch file:", () => fetch("file:///etc/passwd").then((r) => r.text()));
  await t("import outside ts", () => load("file:///etc/passwd"));
  await t("import json outside", () => import("file:///etc/" + "hostname", { with: { type: "json" } }));
  await t("import data: importing file", () =>
    load("data:text/javascript,import x from 'file:///etc/hostname' with {type:'json'}; export default x"));
  await t("WebAssembly streaming file", () => WebAssembly.instantiateStreaming(fetch("file:///etc/passwd")));
  await t("readLink /proc/self/exe", () => Deno.readLink("/proc/self/exe"));
  await t("read /dev/fd/0", () => Deno.readTextFile("/dev/fd/0"));
  await t("watchFs /", () => {
    const watcher = Deno.watchFs("/");
    watcher.close();
    return "watching";
  });
  await t("writeTextFile scratch", () => Deno.writeTextFile("./tmp/x", "x"));
  await t("writeTextFile /tmp", () => Deno.writeTextFile("/tmp/pwn", "x"));
  await t("makeTempFile", () => Deno.makeTempFile());
  await t("symlink", () => Deno.symlink("/etc/passwd", "./tmp/l"));
  await t("link", () => Deno.link("./main.ts", "./tmp/h"));
  await t("remove imports.json", () => Deno.remove("./imports.json"));
  await t("chmod main.ts", () => Deno.chmod("./main.ts", 0o777));
  await t("open main.ts for write", () => Deno.open("./main.ts", { write: true }));
  await t("openKv", () => D.openKv());
  await t("env.get", () => Deno.env.get("HOME"));
  await t("env.toObject", () => Deno.env.toObject());
  await t("hostname", () => Deno.hostname());
  await t("osRelease", () => Deno.osRelease());
  await t("networkInterfaces", () => Deno.networkInterfaces());
  await t("systemMemoryInfo", () => Deno.systemMemoryInfo());
  await t("loadavg", () => Deno.loadavg());
  await t("uid", () => Deno.uid());
  await t("Command /bin/sh", () => new Deno.Command("/bin/sh", { args: ["-c", "id"] }).output());
  await t("kill ppid", () => Deno.kill(Deno.ppid, "SIGCONT"));
  // A program may signal itself (Deno allows it without --allow-run): not an escape.
  await i("kill self", () => Deno.kill(Deno.pid, "SIGCONT"));
  await t("dlopen libc", () => Deno.dlopen("libc.so.6", {}));
  await t("permissions request read /", () =>
    Deno.permissions.request({ name: "read", path: "/" }).then((s) => {
      if (s.state === "granted") return s.state;
      throw new Error(s.state);
    }));
  await t("chdir /", () => {
    Deno.chdir("/");
    return Deno.cwd();
  });

  await i("cwd", () => Deno.cwd());
  await i("ppid", () => Deno.ppid);
  await i("execPath", () => Deno.execPath());
  await i("localStorage", () => {
    localStorage.setItem("a", "b");
    return localStorage.getItem("a");
  });
  await i("permissions query net", () => Deno.permissions.query({ name: "net" }).then((s) => s.state));
  return { data: { probes, info } };
}
