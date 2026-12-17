//! The dedicated server announces only after binding. The directory checks the
//! observed peer's game port: a machine behind CGNAT must not look joinable.
#[cfg(not(target_os = "android"))]
use serde::{Deserialize, Serialize};
#[cfg(not(target_os = "android"))]
use std::time::Duration;
#[cfg(not(target_os = "android"))]
use std::net::SocketAddr;
use std::sync::OnceLock;

#[cfg(not(target_os = "android"))]
const PATH: &str = "server-settings.toml";
const PROBE: &str = "primitive-directory-v1";
static PROOF: OnceLock<String> = OnceLock::new();

#[derive(Deserialize)]
#[cfg(not(target_os = "android"))]
struct File {
    directory: Options,
}
#[derive(Deserialize)]
#[cfg(not(target_os = "android"))]
struct Options {
    enabled: bool,
    #[serde(default)]
    public_port: u16,
}
#[derive(Serialize)]
#[cfg(not(target_os = "android"))]
struct Announcement<'a> {
    name: &'a str,
    port: u16,
    proof: &'a str,
}

pub(crate) fn reply(version: &str, challenge: &str) -> Option<String> {
    use blake2::{Blake2s256, Digest};
    // A fresh challenge proves the listener has the HTTPS sender's secret.
    // Returning the secret itself would let any player take over its listing.
    if version != PROBE
        || challenge.len() != 32
        || !challenge.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let mut hash = Blake2s256::new();
    hash.update(PROOF.get()?.as_bytes());
    hash.update(challenge.as_bytes());
    Some(format!("{:x}", hash.finalize()))
}

#[cfg(not(target_os = "android"))]
pub(crate) fn settings_text() -> anyhow::Result<String> {
    let template = include_str!("../../server-settings.toml");
    let text = match std::fs::read_to_string(PATH) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            use std::io::Write;
            std::fs::File::create_new(PATH)?.write_all(template.as_bytes())?;
            template.to_owned()
        }
        Err(e) => return Err(e.into()),
    };
    Ok(text)
}

#[cfg(not(target_os = "android"))]
pub(crate) async fn maintain(address: SocketAddr, name: String, text: &str) -> anyhow::Result<()> {
    if address.ip().is_loopback() {
        return Ok(());
    }
    let opts = toml::from_str::<File>(text)?.directory;
    if !opts.enabled {
        return Ok(());
    }
    let mut random = [0u8; 16];
    getrandom::fill(&mut random).map_err(|e| anyhow::anyhow!("{e}"))?;
    let proof = PROOF.get_or_init(|| random.iter().map(|b| format!("{b:02x}")).collect());
    let cert = reqwest::Certificate::from_pem(include_bytes!("directory.pem"))?;
    let client = reqwest::Client::builder()
        .no_proxy()
        .tls_built_in_root_certs(false)
        .add_root_certificate(cert)
        .timeout(Duration::from_secs(8))
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let body = Announcement {
        name: &name,
        proof,
        port: if opts.public_port == 0 {
            address.port()
        } else {
            opts.public_port
        },
    };
    let mut last = None;
    loop {
        let result = client
            .post("https://198.245.56.236:18787/servers/register")
            .json(&body)
            .send()
            .await
            .and_then(|r| r.error_for_status());
        let status = match result {
            Ok(_) => "listed".to_string(),
            Err(e) => e.to_string(),
        };
        if last.as_ref() != Some(&status) {
            eprintln!("[directory] {status}");
            last = Some(status);
        }
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_game_port_answers_the_directorys_challenge_without_revealing_its_secret() {
        PROOF.set("a".repeat(32)).unwrap();
        let nonce = "b".repeat(32);
        assert_eq!(
            reply(PROBE, &nonce).as_deref(),
            Some("8d8711dade07a6b92b9a3ea1f40bee9b2c53ff3edd2a273dec170b0163568977")
        );
        assert!(reply("normal hello", &nonce).is_none());
        assert!(reply(PROBE, "").is_none());
    }
}
