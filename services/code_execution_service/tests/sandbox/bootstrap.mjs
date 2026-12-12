// A minimal runtime for the sandbox tests (the real one is the Deno
// runtime's bootstrap): read the context, run main.ts, print its result.
const context = await new Response(Deno.stdin.readable).json();
try {
  const { main } = await import("./main.ts");
  const value = await main(context);
  console.log(JSON.stringify({ type: "result", value }));
} catch (error) {
  console.log(JSON.stringify({ type: "error", message: String(error) }));
  Deno.exit(1);
}
