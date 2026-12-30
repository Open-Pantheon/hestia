import json
import os
from pathlib import Path
from subprocess import run
import sys
from tempfile import TemporaryDirectory
import unittest

from native_media import pair_error, read_report, reported_settings


REPORT = """Hestia stream report — Test app on 192.0.2.17
== Summary
  Result: stopped after 1 s
== Settings
  resolution             1920x1080 @ 60 fps
  bitrate                6000 kbps
  audio                  Stereo
  video range            SDR
  hardware decoding      on
== Launch
  resumed                true
== Stream
  decoder                Decode
  RTSP                   rtsp://192.0.2.17
== Negotiated
  video               VideoFormat { codec: H264, ten_bit: false, yuv444: false }
  audio               2 ch, 1 streams, 5 ms packets, encrypted
  video protection    AES-GCM
  audio protection    AES-CBC
  control protection  AES-GCM
== Video transport and recovery
  frames forwarded to decoder  60
== Audio
  packets received              200
== Audio playback
  packets decoded               200
  decode errors                 0
  buffer underruns              1 (5 ms of silence)
  buffer skips after bursts     2 (16 ms skipped)
== Decoder totals
  decoded        60
  dropped        0
  errors         0
== Log
192.0.2.17 example-private-value
"""

MIRROR = """== Media route
  mirror offer                         WebTransport video and audio
  WebTransport pictures submitted      59
  GameStream pictures submitted        0
  WebTransport Opus packets submitted  199
  GameStream Opus packets submitted    0
  first routed Opus submitted          40.00 ms
  GameStream Opus resumed              1000.00 ms
  Opus switch gap                      251.25 ms
  Opus resumed before GameStream video  42.50 ms
"""

REQUESTED = {"width": 1920, "height": 1080, "fps": 60, "bitrate_kbps": 6000, "seconds": 1}


def reports(*replacements):
    """Both reports of a pair, each with the same replacements."""
    pair = {"gamestream": REPORT, "webtransport": REPORT.replace("== Log", MIRROR + "== Log")}
    for old, new in replacements:
        assert old in pair["webtransport"], old
        pair = {route: text.replace(old, new) for route, text in pair.items()}
    return {route: read_report(text) for route, text in pair.items()}


class NativeMediaTests(unittest.TestCase):
    def test_routes_and_settings(self):
        baseline = read_report(REPORT)
        candidate = read_report(REPORT.replace("== Log", MIRROR + "== Log"))
        self.assertEqual(candidate["video_route"], "webtransport")
        self.assertEqual(candidate["audio_route"], "webtransport")
        self.assertEqual(candidate["audio_skipped_ms"], 16)
        self.assertEqual(candidate["first_opus_ms"], 40)
        self.assertEqual(candidate["gamestream_opus_resumed_ms"], 1000)
        self.assertEqual(candidate["opus_switch_gap_ms"], 251.25)
        self.assertEqual(candidate["audio_lead_at_video_handoff_ms"], 42.5)
        self.assertIsNone(baseline["opus_switch_gap_ms"])
        self.assertNotIn("192.0.2.17", json.dumps(candidate))
        self.assertIsNone(pair_error({"gamestream": baseline, "webtransport": candidate}, REQUESTED, False, True))

    def test_a_gamestream_start_is_not_a_fallback(self):
        started = MIRROR.replace("submitted        0", "submitted        2").replace("submitted    0", "submitted    9")
        started += "  GameStream pictures at the start     2\n  GameStream Opus packets at the start  9\n"
        candidate = read_report(REPORT.replace("== Log", started + "== Log"))
        self.assertEqual((candidate["video_route"], candidate["audio_route"]), ("webtransport", "webtransport"))

    def test_mixed_routes_are_retained_only_in_fallback_comparison(self):
        baseline = read_report(REPORT)
        candidate = read_report(REPORT.replace("== Log", MIRROR.replace("submitted        0", "submitted        2") + "== Log"))
        pair = {"gamestream": baseline, "webtransport": candidate}
        self.assertEqual(candidate["video_route"], "mixed")
        self.assertEqual(candidate["audio_route"], "webtransport")
        self.assertEqual(pair_error(pair, REQUESTED, False, True), "webtransport_media_unavailable")
        self.assertIsNone(pair_error(pair, REQUESTED, True, True))
        candidate["resumed"] = False
        self.assertEqual(pair_error(pair, REQUESTED, True, True), "launch_and_resume_differ")
        candidate["configuration"]["video protection"] = "unencrypted"
        self.assertEqual(pair_error(pair, REQUESTED, True, True), "stream_settings_or_decoder_differ")

    def test_blocked_path_needs_an_offer(self):
        baseline = read_report(REPORT)
        fallback = MIRROR.replace("submitted      59", "submitted      0").replace("submitted  199", "submitted  0")
        fallback = fallback.replace("submitted        0", "submitted        60").replace("submitted    0", "submitted    200")
        blocked = read_report(REPORT.replace("== Log", fallback + "== Log"))
        self.assertEqual((blocked["video_route"], blocked["audio_route"]), ("gamestream", "gamestream"))
        self.assertTrue(blocked["webtransport_offered"])
        self.assertIsNone(pair_error({"gamestream": baseline, "webtransport": blocked}, REQUESTED, True, True))
        disabled = read_report(REPORT.replace("== Log", "== Media route\n  mirror offer  GameStream\n== Log"))
        self.assertEqual((disabled["video_route"], disabled["audio_route"]), ("gamestream", "gamestream"))
        self.assertFalse(disabled["webtransport_offered"])
        for expect_fallback in (False, True):
            self.assertEqual(
                pair_error({"gamestream": baseline, "webtransport": disabled}, REQUESTED, expect_fallback, True),
                "webtransport_not_offered",
            )
        self.assertIsNone(baseline["webtransport_offered"])

    def test_unencrypted_media_is_rejected(self):
        for channel, cipher in (("video", "AES-GCM"), ("audio", "AES-CBC"), ("control", "AES-GCM")):
            line = f"  {channel} protection".ljust(22)
            with self.subTest(channel):
                pair = reports((line + cipher, line + "unencrypted"))
                self.assertEqual(pair_error(pair, REQUESTED, False, True), "encryption_missing")

    def test_other_values_than_requested_are_rejected(self):
        for old, new in (
            ("1920x1080 @ 60", "1280x720 @ 60"), ("1920x1080 @ 60", "1920x1080 @ 30"), ("6000 kbps", "8000 kbps"),
        ):
            with self.subTest(new):
                pair = reports((old, new))
                self.assertEqual(pair_error(pair, REQUESTED, False, True), "requested_settings_not_used")

    def test_reported_settings_come_from_the_reports(self):
        samples = list(reports().values())
        reported = {"width": 1920, "height": 1080, "fps": 60, "bitrate_kbps": 6000}
        self.assertEqual(reported_settings([*samples, {"error": "cli_timeout"}]), reported)
        other = reports(("1080 @ 60", "1080 @ 30"))["gamestream"]
        self.assertEqual(reported_settings([*samples, other]), {**reported, "fps": None})
        self.assertEqual(reported_settings([{"error": "cli_timeout"}]), dict.fromkeys(reported))

    def test_missing_hardware_decoding_field_is_rejected(self):
        pair = reports(("  hardware decoding      on\n", ""))
        self.assertEqual(pair_error(pair, REQUESTED, False, True), "stream_settings_or_decoder_differ")

    def test_too_few_pictures_are_rejected(self):
        self.assertIsNone(pair_error(reports(("decoded        60", "decoded        48")), REQUESTED, False, True))
        few = reports(("decoded        60", "decoded        47"))
        self.assertEqual(pair_error(few, REQUESTED, False, True), "too_few_pictures")
        # Decoded pictures count both routes, so WebTransport needs its own share.
        late = reports(("WebTransport pictures submitted      59", "WebTransport pictures submitted      47"))
        self.assertEqual(pair_error(late, REQUESTED, False, True), "too_few_pictures")

    def test_decoder_errors_and_drops_are_rejected(self):
        requested = {**REQUESTED, "seconds": 2}
        many = [("decoded        60", "decoded        120"), ("submitted      59", "submitted      119")]
        for name in ("dropped        ", "errors         "):
            with self.subTest(name):
                self.assertIsNone(pair_error(reports(*many, (name + "0", name + "1")), requested, False, True))
                pair = reports(*many, (name + "0", name + "2"))
                self.assertEqual(pair_error(pair, requested, False, True), "decoder_errors_or_drops")
                pair = reports((f"  {name}0\n", ""))
                self.assertEqual(pair_error(pair, REQUESTED, False, True), "decoder_errors_or_drops")

    def test_cli_without_the_feature_is_refused(self):
        result = run([
            sys.executable, str(Path(__file__).with_name("native_media.py")), "fixture", "1",
            "--data-dir", ".", "--hestia", sys.executable, "--route", "lan", "--rtt-ms", "2",
            "--client-revision", "client", "--host-revision", "host",
        ], capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("webtransport-media", result.stderr)
        self.assertEqual(result.stdout, "")

    def test_command_alternation_and_filtered_output(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "reports").mkdir()
            fixture = root / "fake-hestia"
            fixture.write_text(
                f"#!{sys.executable}\n"
                "from pathlib import Path\n"
                "import sys\n"
                "if '--help' in sys.argv:\n"
                "    raise SystemExit(print('--webtransport-media'))\n"
                f"archive = Path({str(root)!r})\n"
                "mirror = '--webtransport-media' in sys.argv\n"
                "assert sys.argv[sys.argv.index('--width') + 1] == '640'\n"
                "assert sys.argv[sys.argv.index('--height') + 1] == '360'\n"
                "assert sys.argv[sys.argv.index('--fps') + 1] == '30'\n"
                "with (archive / 'order').open('a') as log:\n"
                "    log.write(('mirror' if mirror else 'game') + '\\n')\n"
                f"report = {REPORT!r}.replace('1920x1080 @ 60', '640x360 @ 30')\n"
                "if (archive / 'larger').exists():\n"
                "    report = report.replace('640x360', '1280x720')\n"
                "if mirror:\n"
                f"    report = report.replace('== Log', {MIRROR!r} + '== Log')\n"
                "path = archive / 'reports' / 'stream-20261220-120001.txt'\n"
                "path.write_text(report)\n"
                "print('report:', path, file=sys.stderr)\n"
                "print('[2026-12-20T12:00:00Z DEBUG hestia_timing] op=stream_connect elapsed_ms=20 ok=true', file=sys.stderr)\n"
                "latency = 45 if mirror else 50\n"
                "print(f'[2026-12-20T12:00:00Z DEBUG hestia_timing] op=first_frame_ready elapsed_ms={latency} ok=true', file=sys.stderr)\n"
            )
            fixture.chmod(0o700)
            command = [
                sys.executable, str(Path(__file__).with_name("native_media.py")), "fixture", "1",
                "--data-dir", str(root), "--hestia", str(fixture), "--audio", "--route", "lan",
                "--rtt-ms", "2", "--client-revision", "client", "--host-revision", "host",
                "--runs", "2", "--seconds", "1", "--width", "640", "--height", "360", "--fps", "30",
            ]
            result = run(command, capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
            summary = json.loads(result.stdout)
            self.assertEqual((root / "order").read_text().splitlines(), ["game", "mirror", "mirror", "game"])
            self.assertEqual(summary["matched_pairs"], 2)
            self.assertEqual((summary["width"], summary["height"], summary["fps"]), (640, 360, 30))
            self.assertEqual(summary["summary"][0]["metrics"]["first_frame_ready_ms"]["median_paired_delta"], -5)
            self.assertNotIn(os.fspath(root), result.stdout)
            self.assertNotIn("192.0.2.17", result.stdout)

            (root / "larger").touch()
            result = run(command, capture_output=True, text=True)
            self.assertEqual(result.returncode, 1, result.stderr + result.stdout)
            rejected = json.loads(result.stdout)
            self.assertEqual((rejected["matched_pairs"], rejected["summary"]), (0, []))
            self.assertEqual([trial["error"] for trial in rejected["trials"]], ["requested_settings_not_used"] * 2)
            self.assertEqual(rejected["trials"][0]["samples"]["gamestream"]["decoded_pictures"], 60)
            self.assertEqual((rejected["width"], rejected["height"], rejected["fps"]), (1280, 720, 30))
            self.assertEqual(rejected["requested"]["width"], 640)
            self.assertIn("1/2 rejected: requested_settings_not_used", result.stderr)


if __name__ == "__main__":
    unittest.main()
