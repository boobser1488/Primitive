use super::*;
use crate::net::frame_message;

/// A matched pair of transports, as two ends of a handshake would
/// leave them, without a socket.
async fn pair() -> (Transport, Transport, ServerKey, [u8; 32]) {
    let key = ServerKey::generate();
    let (client_end, server_end) = tokio::io::duplex(64 * 1024);
    let (mut cr, mut cw) = tokio::io::split(client_end);
    let (mut sr, mut sw) = tokio::io::split(server_end);
    let server_key = key.clone();
    let server = tokio::spawn(async move {
        let hello: ClientMessage = read_message(&mut sr).await.unwrap();
        assert!(matches!(hello, ClientMessage::Hello { .. }));
        server_handshake(&mut sr, &mut sw, &server_key).await.unwrap()
    });
    let (client, seen) = client_handshake(&mut cr, &mut cw).await.unwrap();
    (client, server.await.unwrap(), key, seen)
}

#[tokio::test]
async fn the_client_learns_the_key_the_server_actually_holds() {
    let (_, _, key, seen) = pair().await;
    assert_eq!(seen, key.public);
}

#[tokio::test]
async fn a_chat_line_is_not_on_the_wire_in_any_form_a_listener_could_read() {
    let (client, server, _, _) = pair().await;
    let secret_line = "meet me at the copper vein at dusk";
    let frame = frame_message(&ClientMessage::Chat(secret_line.to_string())).unwrap();

    let mut wire: Vec<u8> = Vec::new();
    {
        let mut writer = SecureWriter::new(&mut wire, client);
        writer.write_all(&frame).await.unwrap();
        writer.flush().await.unwrap();
    }
    assert!(
        !wire.windows(secret_line.len()).any(|w| w == secret_line.as_bytes()),
        "the line went out readable"
    );
    // ...not even a recognisable piece of it.
    assert!(!wire.windows(8).any(|w| w == &secret_line.as_bytes()[..8]));

    let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
    let back: ClientMessage = read_message(&mut reader).await.unwrap();
    assert!(matches!(back, ClientMessage::Chat(text) if text == secret_line));
}

#[tokio::test]
async fn a_byte_changed_on_the_way_ends_the_connection_rather_than_the_message() {
    let (client, server, _, _) = pair().await;
    let frame = frame_message(&ClientMessage::Chat("give me the axe".to_string())).unwrap();
    let mut wire: Vec<u8> = Vec::new();
    {
        let mut writer = SecureWriter::new(&mut wire, client);
        writer.write_all(&frame).await.unwrap();
        writer.flush().await.unwrap();
    }
    let last = wire.len() - 1;
    wire[last] ^= 0x01;
    let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
    assert!(read_message::<_, ClientMessage>(&mut reader).await.is_err());
}

#[tokio::test]
async fn a_message_bigger_than_one_record_arrives_whole() {
    // A chunk is twenty kilobytes and a record holds sixty-four, but a
    // message may be up to sixteen megabytes, and one that crosses a
    // record boundary must come out of the far end in one piece.
    let (client, server, _, _) = pair().await;
    let big = "x".repeat(200_000);
    let mut wire: Vec<u8> = Vec::new();
    {
        let mut writer = SecureWriter::new(&mut wire, client);
        for _ in 0..3 {
            write_message(&mut writer, &ClientMessage::Chat(big.clone())).await.unwrap();
        }
    }
    let frame = frame_message(&ClientMessage::Chat(big.clone())).unwrap();
    assert_eq!(wire.len(), 3 * sealed_size(frame.len()), "the overhead is what it says");
    let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
    for _ in 0..3 {
        let back: ClientMessage = read_message(&mut reader).await.unwrap();
        assert!(matches!(back, ClientMessage::Chat(text) if text.len() == 200_000));
    }
}

#[tokio::test]
async fn a_reply_sealed_by_the_server_opens_on_the_client() {
    let (client, server, _, _) = pair().await;
    let mut wire: Vec<u8> = Vec::new();
    {
        let mut writer = SecureWriter::new(&mut wire, server);
        write_message(&mut writer, &ServerMessage::Ping { nonce: 77 }).await.unwrap();
    }
    let mut reader = SecureReader::new(std::io::Cursor::new(wire), client);
    let back: ServerMessage = read_message(&mut reader).await.unwrap();
    assert!(matches!(back, ServerMessage::Ping { nonce: 77 }));
}

#[test]
fn a_fingerprint_is_six_groups_and_follows_the_key() {
    let a = ServerKey::generate();
    let b = ServerKey::generate();
    let print = fingerprint(&a.public);
    assert_eq!(print.split('-').count(), 6, "{print}");
    assert_eq!(print, fingerprint(&a.public), "the same key, the same print");
    assert_ne!(print, fingerprint(&b.public));
}

#[test]
fn a_key_survives_being_written_as_text() {
    let key = ServerKey::generate();
    assert_eq!(key_from_hex(&to_hex(&key.public)), Some(key.public));
    assert_eq!(key_from_hex("abc"), None);
    assert_eq!(key_from_hex(&"zz".repeat(32)), None);
}

#[test]
fn a_debug_print_of_a_key_never_shows_the_private_half() {
    let key = ServerKey::generate();
    let printed = format!("{key:?}");
    assert!(!printed.contains(&to_hex(&key.private)), "{printed}");
}

#[test]
fn the_overhead_is_eighteen_bytes_a_record() {
    assert_eq!(sealed_size(13), 13 + 18);
    assert_eq!(sealed_size(MAX_PLAIN), MAX_PLAIN + 18);
    assert_eq!(sealed_size(MAX_PLAIN + 1), MAX_PLAIN + 1 + 36);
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
        protocol_version: 59,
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
