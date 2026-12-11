//! The final startup summary (the spec's Output Contract).

use std::path::Path;

use console::Style;

use super::env_layer::ResolvedEnv;
use super::instance::{Instance, Port};
use super::{Mode, frontend, mailpit, proxy, sdk_webhook};

/// The host-facing endpoints of an instance: (label, url, host port), with
/// flagPig only when the stack runs it. Shared by the startup summary and
/// `status-local`.
pub fn endpoint_rows(instance: &Instance, runs_flagpig: bool) -> Vec<(&'static str, String, u16)> {
    // Both attached and headless stacks expose the app through HTTPS.
    let frontend_url = if super::stack::frontend_is_static(instance) {
        frontend::static_url(instance)
    } else {
        frontend::https_url(instance).unwrap_or_else(|_| frontend::static_url(instance))
    };
    let frontend_port = instance.port(Port::Proxy);
    let mut rows = vec![
        ("frontend", frontend_url, frontend_port),
        ("proxy", proxy::url(instance), instance.port(Port::Proxy)),
    ];
    // A host process, not a container: this row is where status shows it.
    if runs_flagpig {
        rows.push((
            "flagpig",
            format!("http://localhost:{}", instance.port(Port::FlagPig)),
            instance.port(Port::FlagPig),
        ));
    }
    rows.extend([
        (
            "fusionauth",
            format!("http://localhost:{}", instance.port(Port::FusionAuth)),
            instance.port(Port::FusionAuth),
        ),
        (
            "mailpit",
            mailpit::direct_ui_url(instance),
            instance.port(Port::MailpitUi),
        ),
        (
            "localstack",
            format!("http://localhost:{}", instance.port(Port::LocalStack)),
            instance.port(Port::LocalStack),
        ),
        (
            "postgres",
            format!(
                "postgres://user:password@localhost:{}/macrodb",
                instance.port(Port::Postgres)
            ),
            instance.port(Port::Postgres),
        ),
        (
            "redis",
            format!("redis://localhost:{}", instance.port(Port::Redis)),
            instance.port(Port::Redis),
        ),
        (
            "kafka",
            format!("localhost:{}", instance.port(Port::Kafka)),
            instance.port(Port::Kafka),
        ),
    ]);
    rows
}

/// The `docker compose logs -f` invocation for the instance.
pub fn logs_command(instance: &Instance, generated_env: &Path) -> String {
    let repo_root = super::repo_root();
    let base_compose = repo_root.join("docker/docker-compose.yml");
    let override_compose = instance.artifact_dir().join("docker-compose.override.yml");
    format!(
        "MACRO_ENV_FILE={:?} docker compose --project-directory {:?} -p {} -f {:?} -f {:?} --env-file {:?} logs -f",
        generated_env,
        repo_root,
        instance.project_name(),
        base_compose,
        override_compose,
        generated_env,
    )
}

/// The flags that name the instance on a printed command: `--instance`, plus
/// `--port-base` when the instance runs on one other than its name derives, or
/// the command would reach the wrong ports.
pub(super) fn instance_flags(instance: &Instance) -> String {
    if instance.is_default() {
        return String::new();
    }
    let mut flags = format!(" --instance {}", instance.name());
    let derived = Instance::derive(Some(instance.name()), None).map(|i| i.port_base());
    if derived.ok() != Some(instance.port_base()) {
        flags.push_str(&format!(" --port-base {}", instance.port_base()));
    }
    flags
}

/// The `just stop_local` invocation for the instance.
pub fn stop_command(instance: &Instance) -> String {
    format!("just stop_local{}", instance_flags(instance))
}

/// The `just run_local rebuild` invocation for the instance.
fn rebuild_command(instance: &Instance) -> String {
    format!("just run_local rebuild{}", instance_flags(instance))
}

/// Print the mode/instance/endpoints block after a successful startup.
/// `frontend_url` is the HTTPS app URL; `mailpit_url` differs between attached
/// and headless flows. `shared_app_url` is the public
/// app tunnel when `--with-cf-tunnel` opened one — passed explicitly because,
/// unlike the egress tunnel, it is not written into the env.
pub fn print(
    mode: Mode,
    instance: &Instance,
    env: &ResolvedEnv,
    frontend_url: &str,
    mailpit_url: &str,
    shared_app_url: Option<&str>,
) {
    let key = Style::new().dim();
    let link = Style::new().cyan();
    let row = |k: &str, v: String| {
        // Tint anything that looks like a clickable endpoint.
        let v =
            if v.starts_with("http") || v.starts_with("redis://") || v.starts_with("postgres://") {
                link.apply_to(v).to_string()
            } else {
                v
            };
        println!("  {}{v}", key.apply_to(format!("{k:<16}")));
    };
    println!();
    println!(
        "{}",
        Style::new()
            .green()
            .bold()
            .apply_to(format!("✓ macro {} stack ready", mode.label()))
    );
    row("mode", mode.label().to_string());
    row(
        "instance",
        format!("{} (project {})", instance.name(), instance.project_name()),
    );
    row(
        "env source",
        if mode.spec().overlay_local_env {
            "code (LocalEnv)".to_string()
        } else if env.doppler_used {
            format!("Doppler {}", mode.spec().doppler_config)
        } else {
            "--env-file / process env".to_string()
        },
    );
    row(
        "env file",
        env.env_file
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| "(none)".into()),
    );
    row("generated env", env.generated_path.display().to_string());
    if mode == Mode::Local {
        row(
            "SDK config",
            instance
                .artifact_dir()
                .join("portmap.json")
                .display()
                .to_string(),
        );
        row("Receive webhooks at", sdk_webhook::relay_url().to_string());
    }
    // Show the public egress override (normally this run's Cursor tunnel),
    // but not the default in-network address.
    if let Some(url) = env.merged.get("OVERRIDE_AGENT_HARNESS_EGRESS_URL")
        && url.starts_with("https://")
    {
        row("cursor egress", url.clone());
    }
    // The public app tunnel (`--with-cf-tunnel`) — the URL to hand a friend.
    if let Some(url) = shared_app_url {
        row("shared app", url.to_string());
    }
    // The frontend and mailpit rows come from the caller (they differ by
    // flow); the rest of the endpoint list is shared with `status-local`.
    let runs_flagpig = super::flagpig::runs(mode, &env.merged);
    for (label, url, _port) in endpoint_rows(instance, runs_flagpig) {
        if label != "frontend" && !mode.spec().show_infra_in_summary {
            continue;
        }
        let value = match label {
            "frontend" => frontend_url.to_string(),
            "mailpit" => mailpit_url.to_string(),
            _ => url,
        };
        row(label, value);
    }
    if super::connector::checkout(mode, &env.merged).is_some()
        && let Some(connector) = super::connector::summary(instance)
    {
        row("connector", connector);
    }
    // flagPig's dashboard (`just flagpig` changes flags from a terminal), or
    // PostHog: `run_dev` and `--flags posthog`.
    row(
        "feature flags",
        super::flagpig::summary_value(instance, &env.merged),
    );
    if let Some(url) = traces_url() {
        row("traces", url);
    }
    // `services = true`: this machine's stacks on the shared dashboard.
    if let Some(url) = port_open(3001)
        .then(super::grafana_forwarder::dashboard_url)
        .flatten()
    {
        row("grafana", url);
    }
    if let Some(url) = dd_logs_url() {
        row("dd logs", url);
    }
    if port_open(9222) {
        row("chrome (cdp)", "http://localhost:9222".into());
    }
    if port_open(6080) {
        // Watch what an agent is doing in the shared browser, live.
        row("chrome (watch)", "http://localhost:6080/vnc.html".into());
    }

    row("logs", logs_command(instance, &env.generated_path));
    row("rebuild", rebuild_command(instance));
    row("stop", stop_command(instance));
    println!();
}

/// The trace viewer for the OTel spans the web app emits, if one is running.
///
/// The viewers are global (fixed ports, one per machine, started via compose
/// profiles — see `docker/docker-compose.yml`), so this probes rather than
/// consulting the instance: Grafana (the LGTM stack) on 3001, the Jaeger UI
/// on 16686, else a Datadog agent on the OTLP port 4318, whose traces land in
/// the Datadog APM UI under the `env:` its compose profile sets (`DD_ENV`,
/// default `local`).
fn traces_url() -> Option<String> {
    if port_open(3001) {
        // Grafana Explore fronts both Tempo (traces) and Loki (logs).
        return Some("http://localhost:3001/explore".into());
    }
    if port_open(16686) {
        return Some("http://localhost:16686".into());
    }
    if port_open(4318) {
        return Some(format!(
            "https://us5.datadoghq.com/apm/traces?query=env%3A{}",
            dd_env()
        ));
    }
    None
}

/// The Datadog Logs Explorer for the OTel log records the web app emits —
/// only when the Datadog agent is the running collector (LGTM's logs live in
/// Grafana/Loki; Jaeger has no log UI and drops OTLP logs).
fn dd_logs_url() -> Option<String> {
    if port_open(3001) || port_open(16686) || !port_open(4318) {
        return None;
    }
    Some(format!(
        "https://us5.datadoghq.com/logs?query=env%3A{}",
        dd_env()
    ))
}

fn dd_env() -> String {
    macro_env_var::maybe_read_env("DD_ENV").unwrap_or_else(|| "local".into())
}

/// Whether something is listening on `port` on localhost.
pub(super) fn port_open(port: u16) -> bool {
    xtask_ports::probe::accepting(port, std::time::Duration::from_millis(150))
}

#[cfg(test)]
mod test;
