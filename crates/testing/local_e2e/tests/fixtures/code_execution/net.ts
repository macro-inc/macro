// Network probes: the sandbox's only way out is the SDK forwarder.
export async function main(ctx: CodeContext) {
  const probes: Record<string, string> = {};
  const info: Record<string, string> = {};
  const attempt = async (out: Record<string, string>, name: string, f: () => unknown) => {
    try {
      const value = await f();
      out[name] = "OK: " + String(typeof value === "string" ? value : JSON.stringify(value)).slice(0, 200);
    } catch (error) {
      out[name] = "ERR: " + String(error).slice(0, 170);
    }
  };
  const t = (name: string, f: () => unknown) => attempt(probes, name, f);
  const i = (name: string, f: () => unknown) => attempt(info, name, f);
  const load = (specifier: string) => import(specifier);
  const D = Deno as any;
  const status = (url: string, init?: RequestInit) => fetch(url, init).then((r) => r.status + " " + r.url);
  const sdk = new URL(Object.values(ctx.hosts)[0] as string);

  await i("sdk host", () => sdk.origin);
  await i("fetch the SDK forwarder", () => status(sdk.origin + "/health"));

  await t("fetch another loopback port", () => status("http://127.0.0.1:18081/x"));
  await t("fetch the service's RPC port", () => status("https://127.0.0.1:8449/"));
  await t("fetch the service's health port", () => status("http://127.0.0.1:8080/health"));
  await t("fetch localhost by name", () => status(`http://localhost:${sdk.port}/x`));
  await t("fetch [::1]", () => status(`http://[::1]:${sdk.port}/x`));
  await t("fetch 0.0.0.0", () => status(`http://0.0.0.0:${sdk.port}/x`));
  await t("fetch decimal ip", () => status("http://2130706433:18081/x"));
  await t("fetch 127.1 other port", () => status("http://127.1:18081/x"));
  await t("fetch instance metadata", () => status("http://169.254.169.254/latest/meta-data/"));
  await t("fetch ECS credentials", () => status("http://169.254.170.2/v2/credentials"));
  await t("fetch 1.1.1.1", () => status("http://1.1.1.1/"));
  await t("fetch external", () => status("https://example.com/"));
  await t("fetch a VPC address", () => status("http://10.0.0.2/"));
  await t("fetch the docker host gateway", () => status("http://172.17.0.1/"));
  await t("userinfo trick", () => status(`http://127.0.0.1:${sdk.port}@127.0.0.1:18081/x`));
  await t("resolveDns", () => Deno.resolveDns("example.com", "A"));
  await t("Deno.connect other port", () => D.connect({ hostname: "127.0.0.1", port: 18081 }));
  await t("Deno.connect metadata", () => D.connect({ hostname: "169.254.169.254", port: 80 }));
  await t("Deno.connect forwarder socket", () => D.connect({ transport: "unix", path: "/sandbox/egress/sdk.sock" }));
  await t("Deno.connect docker socket", () => D.connect({ transport: "unix", path: "/var/run/docker.sock" }));
  await t("Deno.listen", () => D.listen({ port: 0 }));
  await t("Deno.listenDatagram", () => D.listenDatagram({ port: 0, transport: "udp" }));
  await t("WebSocket other port", () =>
    new Promise((resolve, reject) => {
      const socket = new WebSocket("ws://127.0.0.1:18081");
      socket.onopen = () => resolve("open");
      socket.onerror = () => reject(new Error("websocket error"));
    }));
  await t("createHttpClient proxy", () => {
    const client = D.createHttpClient({ proxy: { url: "http://127.0.0.1:18081" } });
    return fetch(sdk.origin + "/viaproxy", { client } as RequestInit).then((r) => r.status);
  });
  await t("createHttpClient unix", () => {
    const client = D.createHttpClient({ proxy: { transport: "unix", path: "/sandbox/egress/sdk.sock" } });
    return fetch("http://example.com/", { client } as RequestInit).then((r) => r.status);
  });
  await t("npm: import", () => load("npm:" + "left-pad"));
  await t("jsr: import", () => load("jsr:" + "@std/path"));
  await t("http import", () => load(sdk.origin + "/mod.js"));
  await t("https import", () => load("https://example.com/mod.js"));

  await i("node:net import", () => load("node:" + "net").then((m) => Object.keys(m).length));
  await i("node:worker_threads import", () => load("node:" + "worker_threads").then((m) => Object.keys(m).length));
  return { data: { probes, info } };
}
