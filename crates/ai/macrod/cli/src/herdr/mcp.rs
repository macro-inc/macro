//! Native Codex MCP launch configuration. Credentials stay in private files,
//! never in the shell command, command arguments, or a user's global config.

use crate::private_file;
use agent_client_protocol::schema::v1::McpServer;
use std::path::{Path, PathBuf};

#[cfg(test)]
mod test;

pub(crate) struct CodexMcp {
    pub args: Vec<String>,
    pub environment: PathBuf,
}

pub(crate) fn codex(dir: &Path, servers: &[McpServer]) -> rootcause::Result<CodexMcp> {
    use std::os::unix::fs::DirBuilderExt as _;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let mut args = Vec::new();
    let mut environment = String::new();
    for (index, server) in servers.iter().enumerate() {
        let mut config = toml_edit::InlineTable::new();
        let name = match server {
            McpServer::Http(http) => {
                let parsed = reqwest::Url::parse(&http.url)?;
                if !parsed.username().is_empty()
                    || parsed.password().is_some()
                    || parsed.query().is_some()
                {
                    rootcause::bail!("MCP URL credentials must be supplied through headers");
                }
                config.insert("url", http.url.as_str().into());
                let mut headers = toml_edit::InlineTable::new();
                for (header_index, header) in http.headers.iter().enumerate() {
                    let variable = format!("MACROD_MCP_{index}_{header_index}");
                    headers.insert(&header.name, variable.clone().into());
                    environment.push_str(&format!(
                        "export {variable}={}\n",
                        shell_words::quote(&header.value)
                    ));
                }
                config.insert("env_http_headers", headers.into());
                &http.name
            }
            McpServer::Sse(_) => {
                rootcause::bail!("Codex native MCP requires streamable HTTP, not SSE")
            }
            // Stdio servers never get here: `herdr-acp` drops them as a
            // session opens.
            _ => rootcause::bail!("Codex native MCP does not support this MCP server transport"),
        };
        // TOML quotes both the server key and the inline table's strings.
        args.extend([
            "--config".to_owned(),
            format!(
                "mcp_servers.{}={}",
                toml_edit::Value::from(name.as_str()),
                toml_edit::Value::InlineTable(config)
            ),
        ]);
    }
    let environment_path = dir.join("mcp-environment.sh");
    private_file::write(&environment_path, environment.as_bytes())?;
    Ok(CodexMcp {
        args,
        environment: environment_path,
    })
}
