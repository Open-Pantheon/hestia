//! A paired client attaches in time although the first packets are lost.
#![cfg(not(target_arch = "wasm32"))]

use std::future::pending;
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use hestia_crypto::ClientIdentity;
use hestia_webtransport::attach_media_with_video_repair;
use hestia_webtransport::native::{CONTROL_PATH, Listener, paired_client};
use rustls::pki_types::{CertificateDer, PrivateKeyDer};
use tokio::net::UdpSocket;
use web_transport::Session;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

const LOCAL: SocketAddr = SocketAddr::new(std::net::IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
/// The client continues with GameStream alone after this time.
const ATTACH_LIMIT: Duration = Duration::from_millis(750);
/// Long enough for all packets of the first reply, and shorter than any resend.
const FIRST_REPLY: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, PartialEq)]
enum Lost {
    FirstClientPacket,
    FirstHostReply,
}

/// Forward one client's packets and count the lost ones.
async fn relay(client_side: UdpSocket, host: SocketAddr, lost: Lost, count: Arc<AtomicUsize>) -> std::io::Result<()> {
    let host_side = UdpSocket::bind(LOCAL).await?;
    host_side.connect(host).await?;
    let (mut from_client, mut from_host) = (vec![0; 65_536], vec![0; 65_536]);
    let mut client = None;
    let mut first_reply = None;
    loop {
        tokio::select! {
            received = client_side.recv_from(&mut from_client) => {
                let (size, address) = received?;
                if client.replace(address).is_none() && lost == Lost::FirstClientPacket {
                    count.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                host_side.send(&from_client[..size]).await?;
            }
            received = host_side.recv(&mut from_host) => {
                let size = received?;
                let started = *first_reply.get_or_insert_with(Instant::now);
                if lost == Lost::FirstHostReply && started.elapsed() < FIRST_REPLY {
                    count.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                let Some(client) = client else { continue };
                client_side.send_to(&from_host[..size], client).await?;
            }
        }
    }
}

async fn attaches_despite(lost: Lost) -> Result<()> {
    let host = ClientIdentity::generate()?;
    let owner = ClientIdentity::generate()?;
    let listener = Listener::bind(
        LOCAL,
        vec![CertificateDer::from(host.cert_der().to_vec())],
        PrivateKeyDer::try_from(host.key_der().to_vec())?,
        |_, _| true,
    )?;
    let (ticket, _source) = listener.media_offers().prepare(owner.cert_der())?;
    let socket = UdpSocket::bind(LOCAL).await?;
    let url = format!("https://{}{CONTROL_PATH}", socket.local_addr()?).parse()?;
    let count = Arc::new(AtomicUsize::new(0));
    tokio::spawn(relay(socket, listener.local_addr()?, lost, count.clone()));
    tokio::spawn(listener.run(pending()));

    let client = paired_client(LOCAL, &owner, host.cert_der())?;
    let started = Instant::now();
    let session: Session = client.connect(url).await?;
    assert!(attach_media_with_video_repair(&session, ticket).await?);
    let (elapsed, count) = (started.elapsed(), count.load(Ordering::Relaxed));
    println!("attached after {elapsed:?} with {count} lost packets");
    assert!(count > 0);
    assert!(elapsed < ATTACH_LIMIT, "attached after {elapsed:?}");
    Ok(())
}

#[tokio::test]
async fn a_lost_first_client_packet_is_resent_in_time() -> Result<()> {
    attaches_despite(Lost::FirstClientPacket).await
}

#[tokio::test]
async fn a_lost_first_host_reply_is_resent_in_time() -> Result<()> {
    attaches_despite(Lost::FirstHostReply).await
}
