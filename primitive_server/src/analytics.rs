//! Dedicated-server reports. Destination discovery and uploads live off the
//! tick thread; neither a slow GitHub response nor a dead receiver delays play.
use crate::{Context, Snapshotted};
use anyhow::{ensure, Result};
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

const MANIFEST: &str = "https://raw.githubusercontent.com/boobser1488/Primitive/main/ips.toml";
const REFRESH: Duration = Duration::from_secs(300);
const REPORT: Duration = Duration::from_secs(60);

#[derive(Deserialize, Default)]
struct Settings {
    #[serde(default)]
    analytics: Switch,
}

#[derive(Deserialize)]
#[serde(default)]
struct Switch {
    enabled: bool,
}
impl Default for Switch {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Deserialize)]
struct Manifest {
    analytics: Endpoint,
}
#[derive(Deserialize)]
struct Endpoint {
    url: String,
}

fn endpoint(text: &str) -> Result<Url> {
    let config: Manifest = toml::from_str(text)?;
    let url = Url::parse(&config.analytics.url)?;
    ensure!(
        url.scheme() == "https" && url.host().is_some(),
        "analytics.url must be an HTTPS URL"
    );
    Ok(url)
}

#[derive(Serialize)]
struct Report<'a> {
    version: &'static str,
    server_name: &'a str,
    port: u16,
    players: Vec<String>,
    online: usize,
    peak_online: u64,
    uptime_seconds: u64,
    tps: f64,
    busy_ms_per_tick: f64,
    tick_overruns: u64,
}

pub(crate) async fn maintain(ctx: &Context, port: u16, settings: &str) -> Result<()> {
    if !toml::from_str::<Settings>(settings)?.analytics.enabled {
        return Ok(());
    }
    eprintln!("[analytics] enabled: online nicknames, player counts, TPS, tick load and uptime every 60s. Disable in server-settings.toml: [analytics] enabled = false");
    let builder = || {
        Client::builder()
            .https_only(true)
            .timeout(Duration::from_secs(8))
            .redirect(reqwest::redirect::Policy::none())
    };
    let discovery = builder().build()?;
    // GitHub uses system roots; the current game service has its own TLS
    // authority. Trust that additional root only for the upload client.
    let upload = builder()
        .add_root_certificate(reqwest::Certificate::from_pem(include_bytes!(
            "directory.pem"
        ))?)
        .build()?;
    let start = Instant::now();
    let mut sample_at = start;
    let mut previous = Snapshotted::capture(ctx);
    let mut destination = None;
    let mut refreshed = None::<Instant>;
    loop {
        if refreshed.is_none_or(|t| t.elapsed() >= REFRESH) {
            let result = async {
                let text = discovery
                    .get(MANIFEST)
                    .send()
                    .await?
                    .error_for_status()?
                    .text()
                    .await?;
                endpoint(&text)
            }
            .await;
            match result {
                Ok(url) => {
                    destination = Some(url);
                    refreshed = Some(Instant::now());
                }
                Err(e) => {
                    // Do not keep sending player names to a retired IP if
                    // discovery cannot confirm where they should go now.
                    destination = None;
                    eprintln!("[analytics] endpoint unavailable: {e}");
                }
            }
        }
        let now = Instant::now();
        let current = Snapshotted::capture(ctx);
        let elapsed = now.duration_since(sample_at).as_secs_f64();
        if let Some(url) = &destination {
            // No report until the first full sampling period has elapsed.
            if elapsed >= REPORT.as_secs_f64() {
                let ticks = current.ticks.saturating_sub(previous.ticks);
                let mut players: Vec<_> = ctx
                    .registry
                    .handles()
                    .iter()
                    .map(|p| p.username.clone())
                    .collect();
                players.sort_unstable();
                let report = Report {
                    version: env!("CARGO_PKG_VERSION"),
                    server_name: &ctx.settings.server_name,
                    port,
                    online: players.len(),
                    players,
                    peak_online: ctx.registry.peak_players(),
                    uptime_seconds: start.elapsed().as_secs(),
                    tps: ticks as f64 / elapsed,
                    busy_ms_per_tick: current
                        .tick_busy_micros
                        .saturating_sub(previous.tick_busy_micros)
                        as f64
                        / ticks.max(1) as f64
                        / 1000.0,
                    tick_overruns: current.tick_overruns.saturating_sub(previous.tick_overruns),
                };
                if let Err(e) = upload
                    .post(url.clone())
                    .json(&report)
                    .send()
                    .await
                    .and_then(|r| r.error_for_status())
                {
                    eprintln!("[analytics] report not delivered: {e}");
                }
            }
        }
        previous = current;
        sample_at = now;
        tokio::time::sleep(REPORT).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_configs_enable_reporting_and_the_operator_can_disable_it_independently() {
        assert!(
            toml::from_str::<Settings>("[directory]\nenabled=false")
                .unwrap()
                .analytics
                .enabled
        );
        assert!(
            !toml::from_str::<Settings>("[analytics]\nenabled=false")
                .unwrap()
                .analytics
                .enabled
        );
    }
    #[test]
    fn the_published_manifest_format_selects_an_https_receiver() {
        assert!(endpoint(include_str!("../../ips.toml")).is_ok());
        assert!(endpoint("[analytics]\nurl='http://example.org/analytics'").is_err());
    }
}
