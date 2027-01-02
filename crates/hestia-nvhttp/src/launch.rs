//! `/launch` and `/resume`.

use std::time::Duration;

use hestia_crypto::{hex, pairing::random_bytes};
use url::Url;

pub const BROWSER_CONTROL_PATH: &str = "/hestia/browser/control";

/// The approved WSS path for browser launch offers and host configuration.
pub fn parse_browser_websocket_url(text: &str) -> Option<Url> {
    if text.len() > 2048 {
        return None;
    }
    let url = Url::parse(text).ok()?;
    (url.scheme() == "wss"
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none()
        && url.path() == BROWSER_CONTROL_PATH
        && url.port_or_known_default().is_some_and(|port| port != 0)
        && url.query().is_none()
        && url.fragment().is_none())
    .then_some(url)
}

/// Speaker layout requested from the host.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AudioConfig {
    #[default]
    Stereo,
    Surround51,
    Surround71,
}

impl AudioConfig {
    pub fn channel_count(self) -> u32 {
        match self {
            Self::Stereo => 2,
            Self::Surround51 => 6,
            Self::Surround71 => 8,
        }
    }

    /// WAVEFORMATEXTENSIBLE channel mask.
    pub fn channel_mask(self) -> u32 {
        match self {
            Self::Stereo => 0x3,
            Self::Surround51 => 0x3f,
            Self::Surround71 => 0x63f,
        }
    }

    /// Value of the `surroundAudioInfo` launch parameter.
    pub fn surround_audio_info(self) -> u32 {
        (self.channel_mask() << 16) | self.channel_count()
    }
}

/// Experimental media mirror requested alongside the regular GameStream session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaMirrorRequest {
    #[default]
    Off,
    Native,
    /// The enrolled browser's uncompressed P-256 public key.
    Browser([u8; 65]),
    /// Request controller input for the enrolled browser and this launch.
    BrowserGamepad([u8; 65]),
}

/// What the client's screen can show of the HDR video it is sent, for the
/// monitor a host makes for the stream. The units are those of HDR10's static
/// metadata, and of the kernel's `hdr_output_metadata`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HdrLuminance {
    /// The brightest a small part of the picture may be, in cd/m².
    pub peak: u16,
    /// The brightest a whole picture may be, in cd/m². At most `peak`.
    pub frame_average: Option<u16>,
    /// The darkest it shows, in 0.0001 cd/m². Below `peak`.
    pub min: Option<u32>,
}

impl HdrLuminance {
    /// PQ's own limit, in cd/m².
    pub const LIMIT: u32 = 10_000;

    /// From what a screen reports, in the units above. `None` without a peak;
    /// screens leave the others out, or name values that contradict it.
    pub fn new(peak: u32, frame_average: Option<u32>, min: Option<u32>) -> Option<Self> {
        let peak = u16::try_from(peak.min(Self::LIMIT)).ok().filter(|&peak| peak > 0)?;
        Some(Self {
            peak,
            frame_average: frame_average
                .filter(|&average| average > 0)
                .map(|average| u16::try_from(average).map_or(peak, |average| average.min(peak))),
            min: min.filter(|&min| min < u32::from(peak) * 10_000),
        })
    }
}

impl std::fmt::Display for HdrLuminance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "peak {}", self.peak)?;
        if let Some(average) = self.frame_average {
            write!(f, ", frame average {average}")?;
        }
        if let Some(min) = self.min {
            write!(f, ", minimum {}", f64::from(min) / 10_000.0)?;
        }
        f.write_str(" cd/m²")
    }
}

/// Everything `/launch` (or `/resume`) needs. The remote-input key and key id
/// are also the AES-GCM key material for the RTSP/control/input streams, so
/// the streaming layer must reuse the values sent here.
#[derive(Debug, Clone)]
pub struct LaunchRequest {
    pub app_id: u32,
    pub width: u32,
    pub height: u32,
    pub fps: u32,
    /// Let the host change its display mode to match the stream ("SOPS").
    pub optimize_game_settings: bool,
    /// Keep playing audio on the host too.
    pub play_audio_on_host: bool,
    pub audio: AudioConfig,
    /// Bitmask of attached gamepads.
    pub gamepad_mask: u16,
    pub persist_gamepads_after_disconnect: bool,
    /// Requests a 10-bit HDR stream.
    pub hdr: bool,
    /// Hermes: how bright and dark this client's screen gets, for the virtual
    /// display's EDID. Sent with `hdr` only; hosts that don't know it ignore it.
    pub hdr_luminance: Option<HdrLuminance>,
    /// Apollo/Hermes: stream from a virtual display sized to this client.
    pub virtual_display: bool,
    /// Ask Hermes Auto to try Vulkan Video first for this stream.
    pub prefer_vulkan_video: bool,
    /// Hermes: refuse the stream unless every frame stays in GPU memory on
    /// the host. Hermes confirms it in the reply
    /// ([`LaunchResponse::strict_gpu_only`]).
    pub strict_gpu_only: bool,
    pub media_mirror: MediaMirrorRequest,
    /// Apollo/Hermes: desktop scale factor in percent.
    pub scale_factor: Option<u32>,
    pub remote_input_key: [u8; 16],
    pub remote_input_key_id: u32,
    /// `corever` 1 asks for encrypted RTSP (`rtspenc://`), which modern hosts
    /// may require.
    pub core_version: u32,
}

impl LaunchRequest {
    pub fn new(app_id: u32, width: u32, height: u32, fps: u32) -> Self {
        Self {
            app_id,
            width,
            height,
            fps,
            optimize_game_settings: true,
            play_audio_on_host: false,
            audio: AudioConfig::Stereo,
            gamepad_mask: 0,
            persist_gamepads_after_disconnect: false,
            hdr: false,
            hdr_luminance: None,
            virtual_display: false,
            prefer_vulkan_video: false,
            strict_gpu_only: false,
            media_mirror: MediaMirrorRequest::Off,
            scale_factor: None,
            remote_input_key: random_bytes::<16>(),
            remote_input_key_id: u32::from_be_bytes(random_bytes::<4>()),
            core_version: 1,
        }
    }

    pub fn query_pairs(&self) -> Vec<(&'static str, String)> {
        let mut q = vec![
            ("appid", self.app_id.to_string()),
            ("mode", format!("{}x{}x{}", self.width, self.height, self.fps)),
            ("additionalStates", "1".into()),
            ("sops", u8::from(self.optimize_game_settings).to_string()),
            ("rikey", hex::encode(&self.remote_input_key)),
            // The host parses rikeyid as a decimal int and prepends it, big
            // endian, to the IV. Send it as the signed value Moonlight sends.
            ("rikeyid", (self.remote_input_key_id as i32).to_string()),
        ];
        if self.hdr {
            q.extend([
                ("hdrMode", "1".into()),
                ("clientHdrCapVersion", "0".into()),
                ("clientHdrCapSupportedFlagsInUint32", "0".into()),
                ("clientHdrCapMetaDataId", "NV_STATIC_METADATA_TYPE_1".into()),
                ("clientHdrCapDisplayData", "0x0x0x0x0x0x0x0x0x0x0".into()),
            ]);
            if let Some(screen) = self.hdr_luminance {
                q.push(("hdrMaxLuminance", screen.peak.to_string()));
                if let Some(average) = screen.frame_average {
                    q.push(("hdrMaxFrameAverageLuminance", average.to_string()));
                }
                if let Some(min) = screen.min {
                    q.push(("hdrMinLuminance", min.to_string()));
                }
            }
        }
        q.extend([
            ("localAudioPlayMode", u8::from(self.play_audio_on_host).to_string()),
            ("surroundAudioInfo", self.audio.surround_audio_info().to_string()),
            ("remoteControllersBitmap", self.gamepad_mask.to_string()),
            ("gcmap", self.gamepad_mask.to_string()),
            (
                "gcpersist",
                u8::from(self.persist_gamepads_after_disconnect).to_string(),
            ),
        ]);
        if self.virtual_display {
            q.push(("virtualDisplay", "1".into()));
        }
        if self.prefer_vulkan_video {
            q.push(("preferVulkanVideo", "1".into()));
        }
        if self.strict_gpu_only {
            q.push(("strictGpuOnly", "1".into()));
        }
        match self.media_mirror {
            MediaMirrorRequest::Off => {}
            MediaMirrorRequest::Native => q.push(("hestiaWebTransportMedia", "1".into())),
            MediaMirrorRequest::Browser(key) | MediaMirrorRequest::BrowserGamepad(key) => {
                q.push(("hestiaBrowserWebTransportKey", hex::encode(&key)));
                if matches!(self.media_mirror, MediaMirrorRequest::BrowserGamepad(_)) {
                    q.push(("hestiaBrowserWebTransportInput", "1".into()));
                }
            }
        }
        if let Some(scale) = self.scale_factor {
            q.push(("scaleFactor", scale.to_string()));
        }
        q.push(("corever", self.core_version.to_string()));
        q
    }
}

/// Optional media offer from the launch peer reached over pinned HTTPS.
#[derive(Clone)]
pub struct WebTransportMediaOffer {
    pub endpoint: std::net::SocketAddr,
    pub ticket: [u8; 16],
    /// The longest time between two pictures of a still screen, from a host
    /// that can pause its GameStream copy of the stream.
    pub pause: Option<Duration>,
}

impl std::fmt::Debug for WebTransportMediaOffer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebTransportMediaOffer")
            .field("endpoint", &self.endpoint)
            .finish_non_exhaustive()
    }
}

impl WebTransportMediaOffer {
    pub(crate) fn from_launch(root: &crate::xml::Element, peer: std::net::SocketAddr) -> Option<Self> {
        let mut offer = Self::parse(root, peer, "hestiaWebTransportPort", "hestiaWebTransportTicket")?;
        offer.pause = root
            .child_text("hestiaWebTransportPause")
            .and_then(|text| text.parse().ok())
            .map(|ms: u32| Duration::from_millis(ms.into()));
        Some(offer)
    }

    fn parse(
        root: &crate::xml::Element,
        mut peer: std::net::SocketAddr,
        port_name: &str,
        ticket_name: &str,
    ) -> Option<Self> {
        let port: u16 = root.child_text(port_name)?.parse().ok()?;
        let text = root.child_text(ticket_name)?;
        if port == 0 || text.len() != 32 {
            return None;
        }
        let ticket = hex::decode(text)?.try_into().ok()?;
        peer.set_port(port);
        Some(Self {
            endpoint: peer,
            ticket,
            pause: None,
        })
    }
}

/// Browser-owned media offer returned over the paired GameStream connection.
#[derive(Debug, Clone)]
pub struct BrowserMediaOffer {
    pub media: WebTransportMediaOffer,
    pub certificate_sha256: [u8; 32],
    /// Optional alternate route supplied with this launch's single-use offer.
    pub websocket_url: Option<Url>,
}

impl BrowserMediaOffer {
    pub(crate) fn from_launch(root: &crate::xml::Element, peer: std::net::SocketAddr) -> Option<Self> {
        let media = WebTransportMediaOffer::parse(
            root,
            peer,
            "hestiaBrowserWebTransportPort",
            "hestiaBrowserWebTransportTicket",
        )?;
        let certificate = root.child_text("hestiaBrowserWebTransportCertificateSha256")?;
        if certificate.len() != 64 {
            return None;
        }
        let certificate_sha256 = hex::decode(certificate)?.try_into().ok()?;
        let mut urls = root.children_named("hestiaBrowserWebSocketUrl");
        let websocket_url = urls.next().and_then(|value| {
            if urls.next().is_some() || !value.children.is_empty() {
                return None;
            }
            parse_browser_websocket_url(value.text.trim())
        });
        Some(Self {
            media,
            certificate_sha256,
            websocket_url,
        })
    }
}

#[derive(Debug, Clone)]
pub struct LaunchResponse {
    /// `rtsp://host:48010` or `rtspenc://host:48010`.
    pub session_url: String,
    pub resumed: bool,
    /// Codec flags from the encoder selected for this launch, when supplied.
    pub codec_mode_support: Option<u32>,
    /// Address that returned the launch response over pinned TLS.
    pub authenticated_peer: Option<std::net::SocketAddr>,
    /// The host confirmed it enforces a strict GPU-only request.
    pub strict_gpu_only: bool,
    pub webtransport_media: Option<WebTransportMediaOffer>,
    pub browser_media: Option<BrowserMediaOffer>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_info_matches_moonlight() {
        // SURROUNDAUDIOINFO_FROM_AUDIO_CONFIGURATION(AUDIO_CONFIGURATION_STEREO)
        assert_eq!(AudioConfig::Stereo.surround_audio_info(), 196_610);
        assert_eq!(AudioConfig::Surround51.surround_audio_info(), (0x3f << 16) | 6);
    }

    #[test]
    fn query_contains_required_fields() {
        let mut req = LaunchRequest::new(7, 1920, 1080, 120);
        req.remote_input_key_id = 0xffff_fffe;
        let q = req.query_pairs();
        let get = |k: &str| q.iter().find(|(key, _)| *key == k).map(|(_, v)| v.as_str());
        assert_eq!(get("mode"), Some("1920x1080x120"));
        assert_eq!(get("rikeyid"), Some("-2"));
        assert_eq!(get("rikey").map(str::len), Some(32));
        assert_eq!(get("localAudioPlayMode"), Some("0"));
        assert_eq!(get("corever"), Some("1"));
        assert_eq!(get("virtualDisplay"), None);
        assert_eq!(get("preferVulkanVideo"), None);
        assert_eq!(get("strictGpuOnly"), None);
        assert_eq!(get("hestiaWebTransportMedia"), None);
        assert_eq!(get("hestiaBrowserWebTransportKey"), None);
    }

    #[test]
    fn hdr_luminance_keeps_only_what_fits_together() {
        let screen = |peak, frame_average, min| {
            Some(HdrLuminance {
                peak,
                frame_average,
                min,
            })
        };
        assert_eq!(
            HdrLuminance::new(1300, Some(800), Some(5)),
            screen(1300, Some(800), Some(5))
        );
        assert_eq!(HdrLuminance::new(600, None, Some(0)), screen(600, None, Some(0)));
        // A whole picture is no brighter than its brightest part.
        assert_eq!(HdrLuminance::new(500, Some(800), None), screen(500, Some(500), None));
        assert_eq!(HdrLuminance::new(500, Some(70_000), None), screen(500, Some(500), None));
        assert_eq!(HdrLuminance::new(500, Some(0), None), screen(500, None, None));
        // Black isn't as bright as white.
        assert_eq!(HdrLuminance::new(1, None, Some(9_999)), screen(1, None, Some(9_999)));
        assert_eq!(HdrLuminance::new(1, None, Some(10_000)), screen(1, None, None));
        assert_eq!(HdrLuminance::new(20_000, None, None), screen(10_000, None, None));
        assert_eq!(HdrLuminance::new(0, Some(400), Some(5)), None);

        let text = |luminance: Option<HdrLuminance>| luminance.unwrap().to_string();
        assert_eq!(
            text(screen(1300, Some(800), Some(5))),
            "peak 1300, frame average 800, minimum 0.0005 cd/m²"
        );
        assert_eq!(text(screen(600, None, None)), "peak 600 cd/m²");
    }

    #[test]
    fn names_the_screens_luminance_for_hdr_only() {
        let mut request = LaunchRequest::new(1, 1920, 1080, 60);
        let sent = |request: &LaunchRequest| -> Vec<(&'static str, String)> {
            let mut query = request.query_pairs();
            query.retain(|(key, _)| key.contains("Luminance"));
            query
        };
        request.hdr = true;
        assert_eq!(sent(&request), []);
        request.hdr_luminance = HdrLuminance::new(1300, Some(800), Some(5));
        assert_eq!(
            sent(&request),
            [
                ("hdrMaxLuminance", "1300".into()),
                ("hdrMaxFrameAverageLuminance", "800".into()),
                ("hdrMinLuminance", "5".into()),
            ]
        );
        // Android can report 500 for both. The host decides what to put
        // in the EDID, including when two distinct values share a code.
        for average in [500, 499] {
            request.hdr_luminance = HdrLuminance::new(500, Some(average), Some(0));
            assert_eq!(
                sent(&request),
                [
                    ("hdrMaxLuminance", "500".into()),
                    ("hdrMaxFrameAverageLuminance", average.to_string()),
                    ("hdrMinLuminance", "0".into()),
                ]
            );
        }
        request.hdr_luminance = HdrLuminance::new(600, None, None);
        assert_eq!(sent(&request), [("hdrMaxLuminance", "600".into())]);
        request.hdr = false;
        assert_eq!(sent(&request), []);
    }

    #[test]
    fn opts_in_to_media_and_keeps_ticket_out_of_debug() {
        let mut request = LaunchRequest::new(1, 1920, 1080, 60);
        request.media_mirror = MediaMirrorRequest::Native;
        assert!(request.query_pairs().contains(&("hestiaWebTransportMedia", "1".into())));

        let xml = crate::xml::parse("<root><hestiaWebTransportPort>47990</hestiaWebTransportPort><hestiaWebTransportTicket>0123456789abcdef0123456789ABCDEF</hestiaWebTransportTicket></root>").unwrap();
        let peer = "[2001:db8::1]:47984".parse().unwrap();
        let offer = WebTransportMediaOffer::from_launch(&xml, peer).unwrap();
        assert_eq!(offer.endpoint, "[2001:db8::1]:47990".parse().unwrap());
        assert_eq!(hex::encode(&offer.ticket), "0123456789abcdef0123456789abcdef");
        assert!(!format!("{offer:?}").contains("0123456789abcdef"));
    }

    #[test]
    fn ignores_absent_and_invalid_launch_offers() {
        let peer = "192.0.2.5:47984".parse().unwrap();
        for (port, ticket) in [
            ("0", "0123456789abcdef0123456789abcdef"),
            ("47990", "too-short"),
            ("invalid", "0123456789abcdef0123456789abcdef"),
        ] {
            let root = crate::xml::parse(&format!("<root><hestiaWebTransportPort>{port}</hestiaWebTransportPort><hestiaWebTransportTicket>{ticket}</hestiaWebTransportTicket></root>")).unwrap();
            assert!(WebTransportMediaOffer::from_launch(&root, peer).is_none());
        }
        let root = crate::xml::parse("<root><sessionUrl0>rtsp://192.0.2.5:48010</sessionUrl0></root>").unwrap();
        assert!(WebTransportMediaOffer::from_launch(&root, peer).is_none());
    }

    #[test]
    fn asks_for_strict_gpu_only() {
        let mut request = LaunchRequest::new(1, 1920, 1080, 60);
        request.strict_gpu_only = true;
        assert!(
            request
                .query_pairs()
                .iter()
                .any(|(key, value)| *key == "strictGpuOnly" && value == "1")
        );
    }

    #[test]
    fn opts_into_vulkan_video_for_launch_and_resume() {
        let mut request = LaunchRequest::new(1, 1920, 1080, 60);
        request.prefer_vulkan_video = true;
        let query = request.query_pairs();
        assert!(
            query
                .iter()
                .any(|(key, value)| *key == "preferVulkanVideo" && value == "1")
        );
    }

    #[test]
    fn a_media_offer_says_whether_the_host_can_pause() {
        let peer = "192.0.2.7:47984".parse().unwrap();
        let ticket = "07".repeat(16);
        for (pause, expected) in [
            ("", None),
            ("<hestiaWebTransportPause>84</hestiaWebTransportPause>", Some(84)),
            ("<hestiaWebTransportPause>-1</hestiaWebTransportPause>", None),
            ("<hestiaWebTransportPause>soon</hestiaWebTransportPause>", None),
        ] {
            let reply = format!(
                "<root><hestiaWebTransportPort>48003</hestiaWebTransportPort>\
                 <hestiaWebTransportTicket>{ticket}</hestiaWebTransportTicket>{pause}</root>"
            );
            let root = crate::xml::parse(&reply).unwrap();
            let offer = WebTransportMediaOffer::from_launch(&root, peer).unwrap();
            assert_eq!(offer.endpoint, "192.0.2.7:48003".parse().unwrap());
            assert_eq!(offer.ticket, [7; 16]);
            assert_eq!(offer.pause, expected.map(Duration::from_millis), "{pause}");
        }
    }
}
