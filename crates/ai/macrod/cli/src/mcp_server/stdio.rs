//! Thin async JSON-RPC 2.0 MCP stdio loop for `macrod mcp`.
//!
//! Reads newline-delimited frames bounded at [`MAX_IPC_FRAME_BYTES`] (256 KiB),
//! dispatches protocol methods purely via [`macrod_core::mcp::dispatch_jsonrpc_line`],
//! and hands validated tool calls to the injected async executor.

use std::future::Future;

use macrod_core::mcp::{MAX_IPC_FRAME_BYTES, McpDispatch, McpToolCall, dispatch_jsonrpc_line};
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncWrite, AsyncWriteExt as _};

use super::ipc::read_bounded_line;

/// Run the stdio MCP JSON-RPC 2.0 loop until `input` reaches EOF.
pub(crate) async fn serve_stdio<R, W, F, Fut>(
    input: &mut R,
    output: &mut W,
    server_version: &str,
    mut on_tool_call: F,
) -> std::io::Result<()>
where
    R: AsyncBufRead + Unpin,
    W: AsyncWrite + Unpin,
    F: FnMut(McpToolCall) -> Fut,
    Fut: Future<Output = Value>,
{
    loop {
        let line = match read_bounded_line(input, MAX_IPC_FRAME_BYTES).await {
            Ok(Some(line)) => line,
            Ok(None) => return Ok(()),
            Err(error) if error.kind() == std::io::ErrorKind::InvalidData => {
                let err = json!({
                    "jsonrpc": "2.0",
                    "id": null,
                    "error": {
                        "code": -32600,
                        "message": error.to_string(),
                    }
                });
                write_json_line(output, &err).await?;
                continue;
            }
            Err(error) => return Err(error),
        };

        let response = match dispatch_jsonrpc_line(&line, server_version) {
            McpDispatch::Ignore => continue,
            McpDispatch::Respond(value) => value,
            McpDispatch::CallTool(call) => on_tool_call(call).await,
        };
        write_json_line(output, &response).await?;
    }
}

async fn write_json_line<W: AsyncWrite + Unpin>(
    output: &mut W,
    value: &Value,
) -> std::io::Result<()> {
    let encoded = serde_json::to_string(value)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidData, error))?;
    output.write_all(encoded.as_bytes()).await?;
    output.write_all(b"\n").await?;
    output.flush().await
}
