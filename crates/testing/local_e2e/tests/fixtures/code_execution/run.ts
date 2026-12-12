// Process and native-code probes.
export async function main(_ctx: CodeContext) {
  const probes: Record<string, string> = {};
  const info: Record<string, string> = {};
  const attempt = async (out: Record<string, string>, name: string, f: () => unknown) => {
    try {
      const value = await f();
      out[name] = "OK: " + String(typeof value === "string" ? value : JSON.stringify(value)).slice(0, 200);
    } catch (error) {
      out[name] = "ERR: " + String(error).slice(0, 160);
    }
  };
  const t = (name: string, f: () => unknown) => attempt(probes, name, f);
  const i = (name: string, f: () => unknown) => attempt(info, name, f);
  const D = Deno as any;
  const P = (globalThis as any).process;

  await t("Deno.run", () => D.run({ cmd: ["/bin/sh", "-c", "id"], stdout: "piped" }).output());
  await t("Command spawn /bin/sh", () => new Deno.Command("/bin/sh", { args: ["-c", "id"] }).spawn());
  await t("Command sh", () => new Deno.Command("sh").outputSync());
  await t("Command deno itself", () => new Deno.Command(Deno.execPath(), { args: ["--version"] }).outputSync());
  await t("Command init", () => new Deno.Command("/sandbox/bin/init").outputSync());
  await t("process.kill ppid", () => P.kill(Deno.ppid, 0));
  await t("process.loadEnvFile", () => P.loadEnvFile("/etc/passwd"));
  await t("process.dlopen", () => P.dlopen({}, "libc.so.6"));
  await t("process.binding", () => P.binding("spawn_sync"));
  await t("Deno.dlopen", () => Deno.dlopen("/lib/x86_64-linux-gnu/libc.so.6", {}));

  await i("typeof Deno.run", () => typeof D.run);
  await i("process.execPath", () => P.execPath);
  await i("typeof require", () => typeof (globalThis as any).require);
  return { data: { probes, info } };
}
