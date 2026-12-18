//! The game's half of the door. The sealing, the keys and the handshake's
//! order are the engine's and tested there (`bad_engine_net::secure`);
//! what is tested here is what only this game can say: that its own
//! messages carry a handshake through, what the prologue is, and that the
//! frames before the seal fit the cap at this game's longest name.

use super::*;
use crate::net::{frame_message, read_message};
use bad_engine_net::secure::Handshake;

#[tokio::test]
async fn the_game_s_own_messages_carry_a_handshake_and_a_sealed_chat_line() {
    let key = ServerKey::generate();
    let (client_end, server_end) = tokio::io::duplex(64 * 1024);
    let (mut cr, mut cw) = tokio::io::split(client_end);
    let (mut sr, mut sw) = tokio::io::split(server_end);
    let server_key = key.clone();
    let server = tokio::spawn(async move {
        let hello: ClientMessage = read_message(&mut sr).await.unwrap();
        assert!(
            matches!(&hello, ClientMessage::Hello { protocol_version, username } if *protocol_version == PROTOCOL_VERSION && username.is_empty()),
            "the plain hello carries the version and no name: {hello:?}"
        );
        server_handshake(&mut sr, &mut sw, &server_key).await.unwrap()
    });
    let (client, seen) = client_handshake(&mut cr, &mut cw).await.unwrap();
    let server = server.await.unwrap();
    assert_eq!(seen, key.public);

    let mut wire: Vec<u8> = Vec::new();
    {
        let mut writer = SecureWriter::new(&mut wire, client);
        write_message(&mut writer, &ClientMessage::Chat("at the copper vein".into())).await.unwrap();
    }
    let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
    let back: ClientMessage = read_message(&mut reader).await.unwrap();
    assert!(matches!(back, ClientMessage::Chat(text) if text == "at the copper vein"));
}

/// **The prologue is the word it always was and the protocol number.** A
/// different word is a handshake no older build can finish -- every
/// player's "could not connect" until both ends update -- and nothing on
/// the wire would say why.
#[test]
fn the_prologue_is_the_old_word_and_the_protocol_number() {
    let mut expected = b"primitive ".to_vec();
    expected.extend_from_slice(PROTOCOL_VERSION.as_bytes());
    assert_eq!(Door::prologue(), expected);
}

/// **A refusal in the plain is this game's `Rejected`**, read back as the
/// engine's `Rejected` with the reason inside: an old client is told it is
/// old in words it can show.
#[tokio::test]
async fn a_protocol_refusal_reaches_the_client_as_the_reason() {
    let (client_end, server_end) = tokio::io::duplex(64 * 1024);
    let (mut cr, mut cw) = tokio::io::split(client_end);
    let (mut sr, mut sw) = tokio::io::split(server_end);
    let server = tokio::spawn(async move {
        let _: ClientMessage = read_message(&mut sr).await.unwrap();
        let reason = DisconnectReason::ProtocolMismatch { server_version: "1.5.4".into() };
        write_message(&mut sw, &ServerMessage::Rejected(reason)).await.unwrap();
    });
    let refused = client_handshake(&mut cr, &mut cw).await;
    server.await.unwrap();
    assert!(
        matches!(refused, Err(HandshakeError::Rejected(DisconnectReason::ProtocolMismatch { .. }))),
        "{:?}",
        refused.map(|(_, key)| key)
    );
}

/// **What a client says before the seal fits the server's cap for it**
/// (`BEFORE_THE_SEAL_MAX`) many times over: the hello and the client's half
/// of the handshake exactly as `client_handshake` writes them, and the
/// hello an old client sends with its name in it, at the longest name in
/// four-byte characters.
#[tokio::test]
async fn what_a_client_says_before_the_seal_fits_its_cap_many_times_over() {
    let mut written: Vec<u8> = Vec::new();
    let mut silent = std::io::Cursor::new(Vec::<u8>::new());
    // No server answers, so it fails after writing both frames.
    let _ = client_handshake(&mut silent, &mut written).await;
    let mut frames = Vec::new();
    let mut at = 0;
    while at + 4 <= written.len() {
        let len = u32::from_be_bytes(written[at..at + 4].try_into().unwrap()) as usize;
        frames.push(len);
        at += 4 + len;
    }
    assert_eq!(frames.len(), 2, "expected a hello and a handshake: {frames:?}");
    let old_hello = ClientMessage::Hello {
        protocol_version: "1.5.2".into(),
        username: "𝔄".repeat(crate::protocol::MAX_USERNAME_LEN),
    };
    frames.push(frame_message(&old_hello).unwrap().len() - 4);
    for size in frames {
        assert!(
            size * 8 <= BEFORE_THE_SEAL_MAX as usize,
            "a {size}-byte frame before the seal is too near the {BEFORE_THE_SEAL_MAX} cap"
        );
    }
}
