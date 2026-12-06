// `bun test-cdpgate-calls.ts <devtools>`: as a script of the agent's would,
// opens a tab over DevTools, clicks in it, runs page script and takes a
// screenshot, and prints how each went: `input=ok|refused evaluate=ok
// screenshot=ok`. The VM test runs it before, during and after a take-over.
const devtools = process.argv[2] ?? "http://127.0.0.1:9223";
const tab = await (await fetch(`${devtools}/json/new?about:blank`, { method: "PUT" })).json();
const socket = new WebSocket(tab.webSocketDebuggerUrl);
await new Promise((resolve) => socket.addEventListener("open", resolve, { once: true }));

type Answer = { id: number; result?: Record<string, unknown>; error?: { message: string } };
const pending = new Map<number, (answer: Answer) => void>();
socket.addEventListener("message", (event) => {
  const answer = JSON.parse(String(event.data)) as Answer;
  pending.get(answer.id)?.(answer);
});
let next = 0;
const send = (method: string, params: Record<string, unknown>) =>
  new Promise<Answer>((resolve) => {
    next += 1;
    pending.set(next, resolve);
    socket.send(JSON.stringify({ id: next, method, params }));
  });

const click = await send("Input.dispatchMouseEvent", { type: "mousePressed", x: 10, y: 10, button: "left", clickCount: 1 });
await send("Input.dispatchMouseEvent", { type: "mouseReleased", x: 10, y: 10, button: "left", clickCount: 1 });
const evaluate = await send("Runtime.evaluate", { expression: "1 + 1", returnByValue: true });
const screenshot = await send("Page.captureScreenshot", {});

const input = click.error ? (click.error.message.includes("person is using this computer") ? "refused" : `error:${click.error.message}`) : "ok";
const evaluated = (evaluate.result?.result as { value?: unknown } | undefined)?.value === 2 ? "ok" : "failed";
const captured = typeof screenshot.result?.data === "string" ? "ok" : "failed";
console.log(`input=${input} evaluate=${evaluated} screenshot=${captured}`);
socket.close();
await fetch(`${devtools}/json/close/${tab.id}`);
