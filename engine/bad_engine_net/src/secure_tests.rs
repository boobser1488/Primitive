use super::*;
use bad_engine_core::net::frame_message;
use serde::Deserialize;

/// A stand-in game's client messages: the hello, the offer, and a line of
/// chat to seal.
#[derive(Debug, Serialize, Deserialize)]
enum Said {
    Hello(u32),
    Offer(Vec<u8>),
    Chat(String),
}

/// A stand-in game's server messages.
#[derive(Debug, Serialize, Deserialize)]
enum Heard {
    Answer(Vec<u8>),
    No(String),
    Ping { nonce: u64 },
}

/// The stand-in game's door.
struct Door;

impl Handshake for Door {
    type Client = Said;
    type Server = Heard;
    type Refusal = String;
    fn prologue() -> Vec<u8> {
        b"cubes 1".to_vec()
    }
    fn hello() -> Said {
        Said::Hello(1)
    }
    fn offer(noise: Vec<u8>) -> Said {
        Said::Offer(noise)
    }
    fn offered(message: Said) -> Result<Vec<u8>, Said> {
        match message {
            Said::Offer(bytes) => Ok(bytes),
            other => Err(other),
        }
    }
    fn answer(noise: Vec<u8>) -> Heard {
        Heard::Answer(noise)
    }
    fn answered(message: Heard) -> Answered<Heard, String> {
        match message {
            Heard::Answer(bytes) => Answered::Answer(bytes),
            Heard::No(reason) => Answered::Refused(reason),
            other => Answered::Other(other),
        }
    }
}

/// The same door in a build whose frames mean something else.
struct OtherBuild;

impl Handshake for OtherBuild {
    type Client = Said;
    type Server = Heard;
    type Refusal = String;
    fn prologue() -> Vec<u8> {
        b"cubes 2".to_vec()
    }
    fn hello() -> Said {
        Door::hello()
    }
    fn offer(noise: Vec<u8>) -> Said {
        Door::offer(noise)
    }
    fn offered(message: Said) -> Result<Vec<u8>, Said> {
        Door::offered(message)
    }
    fn answer(noise: Vec<u8>) -> Heard {
        Door::answer(noise)
    }
    fn answered(message: Heard) -> Answered<Heard, String> {
        Door::answered(message)
    }
}

/// A matched pair of transports, as two ends of a handshake would
/// leave them, without a socket.
async fn pair() -> (Transport, Transport, ServerKey, [u8; 32]) {
    let key = ServerKey::generate();
    let (client_end, server_end) = tokio::io::duplex(64 * 1024);
    let (mut cr, mut cw) = tokio::io::split(client_end);
    let (mut sr, mut sw) = tokio::io::split(server_end);
    let server_key = key.clone();
    let server = tokio::spawn(async move {
        let hello: Said = read_message(&mut sr).await.unwrap();
        assert!(matches!(hello, Said::Hello(1)));
        server_handshake::<Door, _, _>(&mut sr, &mut sw, &server_key).await.unwrap()
    });
    let (client, seen) = client_handshake::<Door, _, _>(&mut cr, &mut cw).await.unwrap();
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
    let frame = frame_message(&Said::Chat(secret_line.to_string())).unwrap();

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
    let back: Said = read_message(&mut reader).await.unwrap();
    assert!(matches!(back, Said::Chat(text) if text == secret_line));
}

#[tokio::test]
async fn a_byte_changed_on_the_way_ends_the_connection_rather_than_the_message() {
    let (client, server, _, _) = pair().await;
    let frame = frame_message(&Said::Chat("give me the axe".to_string())).unwrap();
    let mut wire: Vec<u8> = Vec::new();
    {
        let mut writer = SecureWriter::new(&mut wire, client);
        writer.write_all(&frame).await.unwrap();
        writer.flush().await.unwrap();
    }
    let last = wire.len() - 1;
    wire[last] ^= 0x01;
    let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
    assert!(read_message::<_, Said>(&mut reader).await.is_err());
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
            write_message(&mut writer, &Said::Chat(big.clone())).await.unwrap();
        }
    }
    let frame = frame_message(&Said::Chat(big.clone())).unwrap();
    assert_eq!(wire.len(), 3 * sealed_size(frame.len()), "the overhead is what it says");
    let mut reader = SecureReader::new(std::io::Cursor::new(wire), server);
    for _ in 0..3 {
        let back: Said = read_message(&mut reader).await.unwrap();
        assert!(matches!(back, Said::Chat(text) if text.len() == 200_000));
    }
}

#[tokio::test]
async fn a_reply_sealed_by_the_server_opens_on_the_client() {
    let (client, server, _, _) = pair().await;
    let mut wire: Vec<u8> = Vec::new();
    {
        let mut writer = SecureWriter::new(&mut wire, server);
        write_message(&mut writer, &Heard::Ping { nonce: 77 }).await.unwrap();
    }
    let mut reader = SecureReader::new(std::io::Cursor::new(wire), client);
    let back: Heard = read_message(&mut reader).await.unwrap();
    assert!(matches!(back, Heard::Ping { nonce: 77 }));
}

/// **A refusal comes back in the game's own words**, not as a broken
/// handshake: an old client is told it is old.
#[tokio::test]
async fn a_server_that_says_no_is_heard_saying_no() {
    let (client_end, server_end) = tokio::io::duplex(64 * 1024);
    let (mut cr, mut cw) = tokio::io::split(client_end);
    let (mut sr, mut sw) = tokio::io::split(server_end);
    let server = tokio::spawn(async move {
        let _: Said = read_message(&mut sr).await.unwrap();
        write_message(&mut sw, &Heard::No("too old".into())).await.unwrap();
    });
    let refused = client_handshake::<Door, _, _>(&mut cr, &mut cw).await;
    server.await.unwrap();
    match refused {
        Err(HandshakeError::Rejected(reason)) => assert_eq!(reason, "too old"),
        other => panic!("expected the refusal, got {:?}", other.map(|(_, key)| key)),
    }
}

/// **Two builds whose prologues differ never share a key.** The prologue
/// is the game's version; a client and a server that disagree on what the
/// frames mean must fail at the door, not at the first frame they misread.
#[tokio::test]
async fn two_builds_with_different_prologues_fail_at_the_handshake() {
    let key = ServerKey::generate();
    let (client_end, server_end) = tokio::io::duplex(64 * 1024);
    let (mut cr, mut cw) = tokio::io::split(client_end);
    let (mut sr, mut sw) = tokio::io::split(server_end);
    let server = tokio::spawn(async move {
        let _: Said = read_message(&mut sr).await.unwrap();
        server_handshake::<OtherBuild, _, _>(&mut sr, &mut sw, &key).await.is_ok()
    });
    let client = client_handshake::<Door, _, _>(&mut cr, &mut cw).await;
    let _ = server.await.unwrap();
    assert!(matches!(client, Err(HandshakeError::Crypto(_))), "the client sealed a channel across two prologues");
}

/// **The order on the wire is the engine's: the hello, then the offer.**
/// A game's old server reads the hello, refuses its number and never looks
/// at the offer behind it -- which only works if the hello goes first.
#[tokio::test]
async fn the_client_says_hello_before_it_offers_a_key() {
    let mut written: Vec<u8> = Vec::new();
    let mut silent = std::io::Cursor::new(Vec::<u8>::new());
    // No server answers, so it fails after writing both frames.
    let _ = client_handshake::<Door, _, _>(&mut silent, &mut written).await;
    let mut reader = std::io::Cursor::new(written);
    assert!(matches!(read_message::<_, Said>(&mut reader).await.unwrap(), Said::Hello(1)));
    assert!(matches!(read_message::<_, Said>(&mut reader).await.unwrap(), Said::Offer(_)));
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
