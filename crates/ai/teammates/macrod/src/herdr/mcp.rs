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
            McpServer::Stdio(stdio) => {
                let mut script = String::new();
                for variable in &stdio.env {
                    if !valid_variable(&variable.name) {
                        rootcause::bail!("invalid MCP environment variable");
                    }
                    script.push_str(&format!(
                        "export {}={}\n",
                        variable.name,
                        shell_words::quote(&variable.value)
                    ));
                }
                let mut command_line = vec![stdio.command.to_string_lossy().into_owned()];
                command_line.extend(stdio.args.iter().cloned());
                script.push_str(&format!("exec {}\n", shell_words::join(&command_line)));
                let launcher = dir.join(format!("mcp-{index}.sh"));
                private_file::write(&launcher, script.as_bytes())?;
                config.insert("command", "/bin/sh".into());
                let mut launch_args = toml_edit::Array::new();
                launch_args.push(launcher.to_string_lossy().as_ref());
                config.insert("args", launch_args.into());
                &stdio.name
            }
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

fn valid_variable(name: &str) -> bool {
    let mut chars = name.chars();
    chars
        .next()
        .is_some_and(|ch| ch.is_ascii_alphabetic() || ch == '_')
        && chars.all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
}
