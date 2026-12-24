# Hestia core experience parity

**Baseline · 24 December 2026** | [Hestia RS nightly b492f67][h] | [Moonlight PC 6.2.0][qt] | [Moonlight Android 12.2][ma] | [Artemis Android 20.2.6][ar]

**Can someone sit down, start a game, play comfortably and return tomorrow without troubleshooting?** Hestia already implements the main path on Android and Linux/Wayland. The first development priority is proving that path survives repeated connections, delayed frames and changes of focus. On Android TV, start with the [reports from Usman and other testers][73]. On handhelds, look for missed input and poor touch placement. On desktop, start with mouse capture and consistent frame delivery.

This is a source review and a proposed test plan. No matched three-client measurements are attached yet. The priorities and tolerances below are starting points for the team. Adjust them after the first device runs.

[Desktop](#desktop-parity) · [Android](#android-parity) · [Shared comparison](#comparison) · [Implementation](#implementation-checklist) · [Development queue](#development-queue) · [Desktop tests](#desktop-reproduction) · [TV reproduction](#android-tv-reproduction) · [Benchmarks](#comparison-protocol) · [Sign-off](#parity-sign-off) · [Report](#test-report)

## How to use this file

1. Pick a device and a task ID. Check the comparison for the relevant reference client.
2. An **implementation** check means a code path exists at the pinned revision. An open implementation item needs investigation or work. Inspect the linked code before opening a duplicate issue.
3. A **development** check means the stated outcome was reproduced, verified and linked to a report. Record individual device results even while the overall task remains open.
4. A **sign-off** check means every required task passed for that specific device and reference. Include the build, report and exceptions. Reopen affected checks on regression.
5. Use **blocked** for missing hardware, host support or evidence. Use **N/A** only when the scenario cannot apply, with a reason. Never turn either into a pass. Report results per device and task, without averaging unrelated features into a parity percentage.

## Desktop parity

Compare **Hestia Desktop against Moonlight Qt** with the same host, client computer, operating system, display and input devices. Keep separate results for a Linux desktop (LX), a Linux handheld in Gamescope (HH) and the experimental Windows build (WX). A pass on one tells us nothing about the others.

### Linux desktop and handhelds

| Workflow | Moonlight Qt 6.2.0 | Hestia Linux b492f67 | What needs a decision or a test | Task |
| --- | --- | --- | --- | --- |
| First run and daily launch | Linux packages including AppImage, host grid and game library | AppImage or tarball, host profiles, Hermes preflight | Compare clean start, pairing, time to input and settings retained after restart | S01, S02, S03 |
| Change display mode | Windowed, borderless windowed and fullscreen | Stream menu switches fullscreen. Separate borderless selection unconfirmed | Check geometry restoration, local escape and whether borderless adds value | L02 |
| Move between displays | Windowed mode and selectable stream resolution/FPS | Reads Wayland output modes for display settings | Test mixed scaling and refresh. Record the actual output for each client | L02, L03 |
| Aim in a game, then point at desktop text | Mouse capture and remote desktop mode | Relative capture, absolute pointing and optional Hermes cursor overlay | Compare first click, cursor alignment, clipping and recapture after focus loss | L01, L04 |
| Send or keep OS shortcuts | System keyboard capture options and live keyboard grab toggle | Fullscreen Wayland shortcut inhibition when allowed. Menu returns shortcuts locally | Test denied permissions and a safe local escape while keys are held | L01, L05 |
| Use local shortcuts | Dedicated actions for fullscreen, minimise and pointer mode | Four configurable keyboard actions. More actions use the stream menu | Measure how many steps interrupt gameplay and whether bindings conflict | L05 |
| Balance latency against tearing | V-Sync and frame pacing controls | Pacing modes and an Allow tearing request subject to compositor policy | Compare actual presentation times. Settings with similar names can behave differently | V02, V03, L03 |
| Select hardware decode | Automatic, forced software or hardware, renderer selection | VA-API, Vulkan Video on supported paths, Strict GPU-only beta and H.264 software fallback | Record decode device, render device, copies and fallback reason | V01, L06 |
| Read small coloured text | Optional YUV 4:4:4 on compatible hosts | Standard decoder paths reviewed here offer 4:2:0 | Compare common 4:2:0 first. Keep a separate 4:4:4 capability result | G04 |
| Play in HDR | HDR subject to display, driver and renderer support | HDR beta on compatible Wayland/decoder combinations | Confirm real HDR output, SDR fallback and return to the desktop | V04, L02 |
| Switch away from a game | Options to mute audio or allow gamepad input in the background | Focus-aware controller handling. Equivalent background preferences unconfirmed | Check audible sound, host input and accidental clicks while another app is active | L07 |
| Use a gamepad in Steam game mode | SDL controller support, gamepad mouse and button swap | Direct evdev or Steam Input, gamepad mouse, Gamescope scaling | Check duplicate inputs, focus, touch targets and player assignment | I01, I02, L08 |
| Play longer than the desktop idle timeout | Keep-display-awake setting | Wayland idle inhibition during streaming | Check controller-only play and release of the inhibitor after exit | L09 |
| Leave a game running or close it | Disconnect shortcut and optional quit-on-end preference | Explicit Disconnect and Quit actions | Confirm the default never terminates a game unexpectedly | S02 |

Evidence · [Moonlight Qt release][qt], [desktop settings][qset], [controller handling][qpad] and [shortcuts][qkeys] · [Hestia desktop events][hdesktop], [stream menu][hstreamui], [Wayland integration][hinhibit], [output detection][houtput], [Gamescope layout][hgamescope] and [video paths][video].

### Shortcut migration

The prefix for each letter is **Ctrl + Alt + Shift**. These are the defaults. Record any remapping before testing. Match the outcome even when the key differs.

| Key | Moonlight Qt | Hestia Linux | Test |
| --- | --- | --- | --- |
| Q | Disconnect and leave the game running | Disconnect | Confirm the same game resumes |
| S | Toggle statistics | Toggle statistics | Ensure the overlay does not intercept input |
| Z | Toggle capture | Toggle mouse capture | Check mouse and keyboard separately after switching focus |
| M | Switch mouse mode | Open the stream menu | Check that a migrating user can find the intended mouse action |
| X | Toggle fullscreen | Fullscreen action in the menu | Count steps and verify return to the original window size |
| K | Toggle system keyboard grab in 6.2.0 | System key setting and temporary local control in the menu | Verify how to recover local Alt+Tab |
| V | Type clipboard text on the host | Clipboard actions in the menu and optional sync with Hermes | Use disposable text. Distinguish typing from clipboard transfer |

Sources · [Moonlight PC key bindings][qkeys], [6.2.0 changes][qt] and [Hestia keyboard actions][hkeys].

### Windows desktop preview

Compare [Hestia Windows x64 at 973f1ef][hwin] with [Moonlight Qt for Windows x64][qt] on the same PC. This Hestia branch diverged from the main snapshot at `1749520`. Test the code present in that build. Linux features and subsequent main-branch fixes need independent confirmation on Windows.

| Workflow | Moonlight Qt for Windows | Hestia Windows preview | Verify |
| --- | --- | --- | --- |
| Run and reconnect | Installer or portable build | Experimental GUI and CLI | W01, S02 |
| Play with hardware decoding | Hardware decode on compatible GPUs | D3D11VA for H.264, HEVC and AV1 with GPU readback, software H.264 fallback | W01, V02, V03 |
| Keep keyboard and pointer control | Capture and desktop modes | Windows scancode mapping and pointer capture | W02 |
| Use Xbox and PlayStation controllers | SDL gamepads and rumble | XInput plus direct Sony HID for DualShock 4 and DualSense | W02, I01 |
| Hear multichannel sound | Stereo, 5.1 and 7.1 | Surround according to Windows speaker configuration, stereo downmix | W03, A02 |
| Use an HDR display | Conditional HDR | HDR presentation unavailable at this revision | W03, V04 |

Sources · [Windows build notes][hwin], [Windows input][hwininput], [controller code][hwinpads] and [D3D11VA integration][hwindec]. The Windows HDR gap stays open even if SDR passes.

## Android parity

Compare Hestia Android separately with **Moonlight Android** and **Artemis Android**. Use the MA and AR columns of the [shared comparison](#comparison) below. Artemis is an Android reference only.

| Device | First comparison | Later checks |
| --- | --- | --- |
| Phone or tablet | Touch-only input, virtual controls, rotate and return from picture-in-picture (M01, M02) | Pen and keyboard (M03), custom layouts and trackpad sensitivity (G03), external display (G05) |
| Android TV or streaming box | Remote navigation, reconnect and picture bounds (S02, T01, T02) | HDR transitions (V04), surround (A02), extended recovery (R02) |

## Comparison

**PC** means Moonlight Qt on Linux/Wayland. **MA** and **AR** mean Moonlight Android and Artemis on the same Android device as Hestia. A phone result cannot certify a TV. Use stable reference releases, excluding Artemis 20.3 experimental builds. Hestia here is the Rust client in Open-Pantheon, separate from the earlier Qt fork.

**Yes** means the reference exposes the capability. **Conditional** depends on hardware, OS, host or session. **?** means this review did not establish an equivalent. **Measure** means the comparison requires a matched run. **N/A** is outside the platform comparison. The Hestia column describes implementation. The last column points to the work needed to evaluate it.

### Getting into a game

| Player task | PC | MA | AR | Hestia at b492f67 | Verify |
| --- | --- | --- | --- | --- | --- |
| Find a PC, add it manually and pair | Yes | Yes | Yes | LAN discovery, IP/name, PIN and Hermes OTP | S01 |
| Wake a sleeping PC | Conditional | Conditional | Conditional | Wake-on-LAN with known MAC, waits for host | S01 |
| Launch from artwork and identify a running game | Yes | Yes | Yes | App grid, running state and cancel during startup | S02 |
| Leave the game running, resume or explicitly quit | Yes | Yes | Yes | Separate actions and quit confirmation in the library | S02, T01 |
| Reach games using a controller | Yes | Yes | Yes | D-pad navigation, focus restoration and in-stream menu | T01, I01 |
| Hide unwanted titles | Yes | Yes | Yes | No equivalent control identified in the reviewed library UI | G01 |
| Choose resolution, FPS and bitrate | Yes | Yes | Yes | Presets, custom resolution, manual bitrate and host profiles | S03 |
| Return to the same stream from picture-in-picture | N/A | Conditional | Conditional | Supported Android phones and tablets | M01 |

Sources · [PC hosts][qpc] and [apps][qapp] · [MA hosts][mpc] and [apps][mapp] · [AR hosts][apc] and [apps][aapp] · [Hestia features][h] and [library UI][hui]

### Playing and recovering

| Player task | PC | MA | AR | Hestia at b492f67 | Verify |
| --- | --- | --- | --- | --- | --- |
| Decode H.264, HEVC or AV1 in hardware | Conditional | Conditional | Conditional | Android MediaCodec, Linux VA-API and supported Vulkan paths | V01 |
| Trade responsiveness for smoother motion | Frame pacing, V-Sync | Frame pacing | Frame pacing, low-latency option | Prefer lowest latency, Balanced, Smoothest. Actual scheduling depends on output path | V02, V03 |
| Fill the display while keeping input aligned | Window and fullscreen modes | Stretch option | Fit, Fill, Stretch, zoom | Fit, Fill, Stretch, pan and zoom with output-specific limits | T02, M01 |
| Play in HDR on supported hardware | Conditional | Conditional | Conditional | Android Direct video, Linux HDR beta, SDR fallback | V04 |
| Hear stereo and surround sound | Yes | Yes | Yes | Stereo, 5.1 and 7.1 with fallback or downmix | A01, A02 |
| Identify a slow connection mid-game | Stats, warnings | Stats, warnings | Stats, simplified overlay | Live diagnosis, overlay, per-session report | D01 |
| Recover usable video and input after loss | Measure | Measure | Measure | FEC, keyframe requests, decoder recovery, control retransmission | R01, R02 |
| Read fine colour detail on the desktop | YUV 4:4:4 with compatible host | ? | ? | Standard decoder offers reviewed here use 4:2:0 | G04 |

Sources · [PC features][qread] and [settings][qset] · [MA settings][mset] and [playback][mgame] · [AR settings][aset] and [playback][agame] · [Hestia video][video], [settings][hset] and [recovery][hrec]

### Controls and mobile use

| Player task | PC | MA | AR | Hestia at b492f67 | Verify |
| --- | --- | --- | --- | --- | --- |
| Use multiple controllers | Up to 16 | 16 protocol slots | 16 protocol slots | Four slots including the virtual pad. Actual device and host limits apply | I01, G02 |
| Use rumble and motion sensors | Conditional | Conditional | Conditional | Rumble, gyro and accelerometer, Android device fallback for motion | I01, I02 |
| Move the pointer with a gamepad | Yes | Yes | Yes | Configurable shortcut, sticks for motion and scroll | I01 |
| Swap A/B and X/Y | Yes | Yes | Yes | Device mappings exist. Global user swap needs review | G02 |
| Capture a mouse and send desktop shortcuts | Yes | OS-dependent | OS-dependent | Wayland relative capture, fullscreen system keys, local escape | L01 |
| Switch between touchpad and direct touch | Conditional | Yes | Yes | Trackpad, absolute mouse and native touch where supported | M02 |
| Play with virtual controls | N/A | Virtual pad, opacity | Virtual pad, free stick, custom buttons | Multi-touch pad, triggers and stick clicks. Layout editing needs review | M02, G03 |
| Tune trackpad sensitivity per axis | N/A | ? | Yes | No independent X/Y controls identified | G03 |
| Type or draw remotely | Keyboard | Keyboard, stylus path | Keyboard, stylus path | Keyboard bar, physical keys and Android pen events | M03, L01 |
| Use a phone as input for an external screen | N/A | ? | External monitor mode | Dedicated dual-screen controls unverified | G05 |

Sources · [PC input][qpad] · [MA controller handling][mpad] · [AR controller handling][apad] and [mobile features][aread] · [Hestia gamepads][hpad], [touch and pen][htouch] and [virtual pad][hvirtual]

### Host integration

Compare the shared GameStream experience first. Keep these workflows in a separate report because a host change also changes capture, encoding and session behaviour.

| Outcome | Hestia with Hermes | Reference and development question | Verify |
| --- | --- | --- | --- |
| Start on the right display | Prepare virtual display size, scale, HDR and Gamescope | [Artemis with Apollo][aread] also integrates virtual displays. Can a player return to the original desktop after a failed launch? | H01 |
| Control the host from the client | Readiness checks, commands, recovery and clipboard | Artemis exposes Apollo commands and clipboard sync. Check permissions, cancellation and feedback on Hermes. | H02 |
| Diagnose a bad session | Encoder, capture path, bottleneck diagnosis and shareable reports | Compare the time it takes to identify the problem with each client's normal statistics UI. | D01 |
| Adapt to changing bandwidth | Hermes bitrate adaptation, metered settings and a live target | Test against Hestia fixed bitrate first. A reference client's manual bitrate setting does not establish equivalent adaptation. | H03 |
| Use optional media paths | Microphone on compatible hosts, PyroWave and experimental transport work | Verify fallback independently. Keep the common-codec comparison reproducible. | H02, H04 |

See [Hermes features][h], [automatic bitrate][hbit] and [transport validation][hquic]. The shared baseline covers Linux and Android. Windows has a separate [preview comparison](#windows-desktop-preview). Other hosts, macOS and iOS are outside this baseline.

## Implementation checklist

These boxes describe Hestia source coverage only. The corresponding player outcomes start open in the [development queue](#development-queue).

- [x] **S01–S03** · Discovery, pairing, wake, app lifecycle, saved host profiles and session preparation. See [client features][h], [launch][hlaunch] and [profile handling][hprofiles].
- [x] **T01, I01** · Controller navigation, focus after Quit and controller operation of the stream menu. See [focus tests][hfocus] and [menu handling][hmenu].
- [x] **T02** · Direct video uses the Android window bounds. There is a [layout test][hlayout] and a [window sizing change][rotate].
- [x] **V01–V03** · Hardware decode, software H.264 fallback, frame scheduling and recovery from held frames. See [video pipeline][video] and [pacing tests][hpacing].
- [x] **V04** · HDR negotiation and presentation paths, including [Linux HDR beta][video]. Check the actual output on each display.
- [x] **A01–A02** · Opus playback, surround fallback, buffer adaptation and dropout handling. See [audio buffering tests][hfifo].
- [x] **R01–R02** · Recovery after loss, decoder backlog handling and control retransmission. See [video recovery][hrec] and [control changes][control].
- [x] **I01–I02, L01** · Multiple pads, motion, shortcuts, mouse capture and physical keyboard input. See [controller support][hpad] and [stream input][htouch].
- [x] **M01–M03** · Android picture-in-picture, touch modes, virtual controls and pen event translation. See [platform input][hplatform] and [pen pressure and tilt tests][htouch].
- [x] **D01** · Live diagnosis and reports on successful and failed streams. See [report fields][video] and [diagnosis logic][hdiag].
- [ ] **G01–G05** · Resolve the narrower capability gaps below individually. Link an implementation, a verified existing equivalent or an explicit scope decision for each.

The [roadmap][road] and some older limitation notes still list features such as HDR and pen input as pending. The paths above establish what exists in this snapshot. They cannot establish which devices work reliably.

## Development queue

Use the task ID at the start of an issue title, such as `[T02] Top edge remains black on SHIELD TV at 1440p`. Attach the smallest failing case, the last known good build if available and a link to the results log. Assign the issue to the component that first diverges from expected behaviour.

| First observation | What to compare next | Likely place to start |
| --- | --- | --- |
| The host never starts the game | Cancelled launch, host readiness and chosen address | Session preparation and [launch][hlaunch] |
| The game runs and audio plays but video stops | Last packet, last decoded frame and last displayed frame | [Transport][hrec], then [decoder and presentation][video] |
| The image is smooth but actions feel late | External latency, input delivery and decoder queue age before and after a burst | [Input][htouch] and [pacing][hpacing] |
| The TV menu stops responding after Quit | First D-pad event, focused item and whether the running tile disappeared | [Menu routing][hmenu] and [focus tests][hfocus] |

**Suggested order** · Run S02, T01 and T02 on a TV first. A missed button, black screen or failed resume blocks the rest of the session. Once the path works, measure V02, V03, A01 and R01 together on the same scene. Keep tablet customisation and uncommon device configurations separate from those results.

### P0 · Start, play, leave and come back

- [ ] **S01 · Connect from a clean install.** Discover the PC, reject one incorrect PIN, retry successfully, close and reopen the client. Add the same PC by address. Expect one usable pairing. On a wake-capable LAN, wake the sleeping PC and open its library without re-pairing. Record discovery time, prompts and failures.
- [ ] **S02 · Start and resume.** Run ten launch → disconnect → resume → quit cycles. Cancel one extra launch and retry. The game survives disconnect, resume restores the original state, Quit ends it and the next launch succeeds. Count attempts, time to first moving frame and time to first accepted input separately.
- [ ] **T01 · Navigate from the couch.** Start from a cold app with only a remote, then repeat with a Bluetooth controller. Open a host, launch, open and close the menu, disconnect, quit and select another title. Repeat after a failed launch. Every action has visible focus, one press advances once and the game receives no menu input.
- [ ] **T02 · Fill a 4K TV correctly.** Run the [TV procedure](#android-tv-reproduction). The picture uses the intended bounds, menus remain reachable and pointing at a corner hits the same corner in the host image. Record Direct video on and off independently.
- [ ] **V01 · Get consistent moving video.** Start with H.264 SDR at 1080p60. Test HEVC and AV1 separately when both ends advertise hardware support. Record negotiated format, decoder and render path. Exercise Auto and an unsupported choice separately. Require a usable fallback or a clear reason and a working retry. Inspect a fine text grid, a moving high-detail scene and dark gradients at the same bitrate. Save paired crops if text blurs, blacks crush or blocks persist.
- [ ] **V02 · Respond to input.** Compare button-to-visible-action latency using the [measurement protocol](#comparison-protocol). Record p50 and p95 per run. Repeat in the final five minutes of a 30-minute session to catch delay that accumulates over time.
- [ ] **V03 · Preserve motion.** Pan continuously through a repeatable scene. Measure displayed frame gaps, repeated frames and freezes against each reference. Compare defaults first. Then compare equivalent low-latency modes. Change Hestia pacing independently to isolate scheduling problems.
- [ ] **I01 · Keep control throughout play.** Check face buttons, diagonals, independent triggers, both sticks and rumble. Connect a second pad, unplug and reconnect the first, then toggle controller mouse and return to play. Require stable player assignments, no duplicate presses, no stuck buttons and no accidental host click when leaving the menu.
- [ ] **A01 · Keep stereo in sync.** Use a scene with a synchronised flash and click. Measure offset at start and after 30 minutes. Check for crackles, silence, rising delay or audio continuing alone after video stalls. Compare the same audio output and volume settings.
- [ ] **R01 · Recover after a brief disruption.** Apply the repeatable interruption below during movement. Release a button during the interruption. Confirm motion, current button state, sound and response return without restarting the app. Record the longest freeze, recovery time and any persistent delay.
- [ ] **L01 · Leave and re-enter a Wayland game.** Test relative motion in a game and absolute pointing on the desktop. Switch focus, toggle fullscreen, open the stream menu and disconnect. Test local escape and forwarded Alt+Tab with permission granted and denied. The local cursor and keyboard must always return.

### Desktop development checklist

Run these cases alongside the common P0 and P1 scenarios. Report failures under the platform where they occurred. For Windows use W01–W03 in place of the Wayland-specific cases.

- [ ] **L02 · P0 · Window transitions.** Start windowed, resize, maximise, enter fullscreen, exit and repeat five times. Move to a second monitor with a different scale if available. Require a visible menu, correct aspect ratio, usable window bounds and accurate corner clicks after every transition. Record separate borderless support as a feature difference.
- [ ] **L03 · P0 · Frame delivery on desktop.** Run the same 60 FPS pan at 60 Hz, then at 120 Hz where possible. Keep the stream rate fixed for that comparison. Test native 120 FPS separately. Measure V02 and V03 with defaults and then with latency-oriented settings. Record compositor, refresh, VRR, V-Sync and actual tearing behaviour. A request accepted by the UI is insufficient evidence.
- [ ] **L04 · P0 · Mouse accuracy.** In relative mode make repeated full turns without hitting a desktop boundary. In absolute mode click a nine-point target grid, drag-select text and scroll. Toggle the Hestia cursor overlay on a compatible host. Require one visible pointer, correct click positions and no unintended click on recapture.
- [ ] **L05 · P0 · Keyboard ownership.** Use the shortcut table on a US and a non-US layout. Hold a movement key, change focus, release it locally and return. Check Super, Alt+Tab, modifiers and a remapped menu shortcut. Require clean releases, a discoverable escape and no local command sent to the game.
- [ ] **L06 · P1 · Decode and render paths.** On each available GPU compare Auto with the advertised hardware path and a software H.264 control. Log CPU load, frame gaps, decode queue and actual copy path. On hybrid graphics record both GPUs. Require visible playback or an actionable fallback, including when Strict GPU-only cannot run.
- [ ] **L07 · P1 · Background behaviour.** Switch focus to another application during sound and controller activity. Exercise the reference's background preferences separately. Record where sound and input go before and after returning. Require predictable focus, no stuck input and no duplicate audio. File missing preference controls separately.
- [ ] **L08 · P0 on handhelds · Gamescope.** Launch from Steam game mode and navigate the library, controller tester and stream menu without a keyboard. Repeat with Steam Input active and disabled. Verify a single press advances once, one physical pad occupies one slot and returning from suspend allows play or a clean resume.
- [ ] **L09 · P1 · Desktop idle.** Set a short known display timeout for the test, play using only a controller past that interval, then disconnect and let the desktop idle. Check that the display stays awake during play and resumes its normal idle policy afterwards. Restore the original timeout.
- [ ] **W01 · Windows preview · Playback.** Run the branch's software and D3D11VA decode checks, then use a live host. Confirm the real decoder, measure startup and record any fallbacks. Repeat the common SDR tests on the same Windows machine in Moonlight Qt.
- [ ] **W02 · Windows preview · Input.** Test mouse capture, Alt+Tab, Win, right-side modifiers, Xbox and Sony controllers over supported connections. Verify focus restoration, rumble, hot plugging and clean releases. Record each controller model separately.
- [ ] **W03 · Windows preview · Output.** Test stereo and configured surround routes, then request HDR on capable hardware. Require correct SDR colours and clear handling of unavailable HDR. Keep V04 blocked for this build until actual HDR presentation is available.

### P1 · Make varied setups reliable

- [ ] **S03 · Save useful settings.** Save two named profiles with different FPS, bitrate and audio layouts. Switch host, relaunch and return. Compare the active profile with the negotiated session. An unsupported option must be explained without overwriting the saved choice.
- [ ] **V04 · Verify HDR end to end.** Run SDR → HDR → SDR with the same scene, then ten HDR reconnects. Match the host output, bit depth, client presentation mode and display HDR indicator. Compare highlights, near-black detail and skin tones with a known reference. On SDR-only hardware, require a clear fallback. Record Linux and Android separately.
- [ ] **A02 · Change audio routes.** Check a channel-identification clip on stereo, 5.1 and 7.1 where available. Switch to headphones and back. Verify left/right placement, centre dialogue, appropriate fallback, no doubled audio and recovery after a Bluetooth interruption.
- [ ] **R02 · Handle a longer outage.** Stop connectivity until the session times out, restore it and follow the UI. A player can resume or relaunch without killing Hestia. Check stale audio, held keys, controller focus and duplicate host sessions. Record whether recovery is automatic or manual.
- [ ] **I02 · Test device-specific controls.** On supported hardware, check gyro axis direction, vibration, deadzones and four distinct controller slots for 30 minutes. On Linux repeat with Direct and Steam Input. On Android compare pad sensors with device motion fallback. Flag duplicates or drift separately.
- [ ] **M01 · Move between apps and screens.** Rotate twice, use a cutout display, zoom, pan, enter picture-in-picture and return. Closing picture-in-picture leaves the host game running. Check aspect ratio, input mapping, audio focus and visible controls after each transition.
- [ ] **M02 · Play without a physical controller.** Hold a stick, trigger and face button at once. Lift each finger independently, slide off the pad and interrupt a gesture with the menu. Test tap, drag, right-click, two-finger scroll and native multi-touch. No stuck input or accidental mode changes.
- [ ] **M03 · Enter text and draw.** Test a non-US keyboard, accented text, backspace and modifier shortcuts. With a capable pen and host, check hover, pressure, tilt, side button and eraser. A single stroke must not also move or click the mouse.
- [ ] **D01 · Explain a failure.** Reproduce an unreachable host, unsupported decoder and bandwidth bottleneck separately. Record whether the user can identify the next action, recover and share a useful report. Verify overlay and post-session report preferences independently.

### P2 · Decide which feature gaps matter

These are product decisions. Closing a decision as out of scope leaves the comparison difference visible.

- [ ] **G01 · Library organisation.** Compare finding one game among 50 titles. Evaluate hiding and restoring titles per host as in [Moonlight PC][qapp]. Preserve access to any running title and provide a way to undo hiding.
- [ ] **G02 · Controller options.** Check whether users need face-button swapping, battery feedback or more than four slots. Confirm host limits before expanding slot counts. If swapping is added, verify prompts, tester output and streamed actions agree.
- [ ] **G03 · Mobile customisation.** Compare [Artemis controls][aset] with Hestia on a phone and a tablet. Rank editable position, size, opacity, free stick, custom keys, import/export and X/Y sensitivity by missed taps. Prototype the most useful change and include reset to defaults.
- [ ] **G04 · Desktop text clarity.** Compare small coloured text at identical resolution and scale. Assess 4:4:4 only where the host can deliver it. Measure bandwidth and decode cost and preserve a 4:2:0 fallback.
- [ ] **G05 · External monitor.** Test the Artemis workflow with video on a second screen and input on the phone. Document whether mirroring meets the same need. If adding a dedicated mode, verify keyboard placement, pointer mapping and display removal during play.

### Hermes-specific regression checks

- [ ] **H01 · Session cleanup.** Prepare a virtual display, cancel before the first frame, retry and quit. Verify the original display and session state return. Repeat with isolated sessions enabled and disabled.
- [ ] **H02 · User permissions.** Deny and allow clipboard, microphone and server actions individually. Verify that denied actions cannot proceed, mute stops capture and clipboard sync stops on disconnect.
- [ ] **H03 · Automatic bitrate.** Reduce available bandwidth, restore it and inspect the target over time. Verify recovery without repeated oscillation, the effective floor and metered ceiling, and behaviour when the host cannot adapt. [PyroWave has no automatic bitrate band][hbit].
- [ ] **H04 · Optional paths.** On an enabled build, check loss of the optional media transport and return to GameStream. Test unavailable PyroWave independently. Record path changes, user feedback, duplicate audio and any interruption. See [transport validation][hquic].

## Desktop reproduction

Use this sequence for the first **Hestia vs Moonlight Qt** bug report. Start with the common 1080p60 SDR scene. Run each step in both clients before changing the hardware or compositor.

1. **Record the environment.** On Linux capture the compositor and version, native Wayland or XWayland for each client, GPU and driver, monitor scale, refresh, VRR and audio route. On Windows record the OS build, DPI scaling and GPU driver. Separate mismatched display backends in the results.
2. **Start from the desktop.** Pair once, close the app and relaunch. Start the same game windowed. Time the first changing frame and first successful action. Open statistics and capture the decoder and renderer.
3. **Switch from desktop work to aiming.** Click a grid target, capture the pointer, turn continuously, enter fullscreen and open the menu while holding a key. Switch away, release the key and return. Record any lost release, duplicate click or trapped pointer.
4. **Stress presentation.** Run the same camera pan. Repeat after resizing or moving the window, then test another refresh rate if available. Compare frame gaps before changing codecs. Test one variable at a time.
5. **Leave and return.** Disconnect, verify the local keyboard and cursor work, resume the same game, then quit explicitly. Capture the first incorrect event and attach the matching client and host timestamps.

| First symptom | Quick isolation step | Next task |
| --- | --- | --- |
| Pointer drifts on the second monitor | Return to one monitor at 100% scaling, then restore the second display | L02, L04 |
| Stream is smooth but aiming feels delayed | Compare the same scene with the same controller, refresh and frame pacing target | L03, V02 |
| Game keeps moving after Alt+Tab | Compare the host input viewer before focus loss and after return | L01, L05, W02 |
| GPU decode is active but CPU load is high | Inspect readback, colour conversion and render GPU before blaming the decoder | L06, W01 |
| One gamepad advances the menu twice | Compare Direct and Steam Input separately and inspect the controller tester | L08, I02 |

## Android TV reproduction

Start with [issue #73][73]. Usman reported black borders on a 4K TV with a 1440p stream, controls losing focus after Quit, and video freezing while audio continued. Later reports include a SHIELD TV. Track the TV's internal decoder and an external streaming box as different clients.

| Symptom | Work already in the snapshot | Evidence still needed |
| --- | --- | --- |
| D-pad appears dead after Quit | [Focus change][focusfix], [regression tests][hfocus], [controller menu][menufix] | Film the first D-pad press after normal Quit and failed launch. Include remote and Bluetooth pad. |
| Black strip at top or on three edges | [Remove unused action bar][bars], [measure against the window][rotate] | Photograph all four edges with a marked border in the source. Save the reported surface size and offset. |
| Stuck picture while sound continues | [Realtek decoder option][realtek], [backlog recovery][backlog] | Capture the decoder name, last moving frame, audio continuity, resets and keyframe delay. Apply the Realtek hypothesis only to matching hardware. |
| HDR crashes on repeated connections | [HDR negotiation, output and fallback][video] | Identify the first failing cycle and whether failure is before the first frame, during playback or on return to the library. |

**Reproduction order**

1. Record TV model, Android version, box model if applicable, Hermes version, host GPU, client build and controller. Disable TV overscan and motion interpolation. Keep game mode constant.
2. Use a 4K 16:9 display, a 2560 × 1440 source at 60 FPS, HEVC SDR, Direct video on and a normal virtual display. Start with Fit. Keep a moving object, a clock and a thin visible border on all four edges.
3. Cycle Fit → Fill → Stretch. With matching aspect ratios all three should reach every edge. Then use a 16:10 source. Fit should centre with intentional bars, Fill should crop symmetrically and Stretch should reach every edge. Check the menu and pointer after each change.
4. Repeat with Direct video off as a diagnostic control. Record any performance cost. Return to Direct video and change only HDR. Repeat with isolated sessions. If two variables changed together, rerun the failing pair with just one changed.
5. Run the S02 cycle test. After a failure, collect the client report and corresponding Hermes log before restarting either side. Record UTC timestamps, snapshots of the TV edges and whether the very next D-pad press worked. Link the follow-up to #73.

## Comparison protocol

### Test configurations

| ID | Client device | Reference | Start here | Extend only when supported |
| --- | --- | --- | --- | --- |
| TV | 4K Android TV or SHIELD, Bluetooth pad plus remote | MA and AR separately | 1080p60 H.264 SDR, wired if available | 1440p60 HEVC, 4K60 HEVC, HDR, Direct video |
| PH | Android phone or tablet | MA and AR separately | 1080p60 H.264 SDR, same 5 GHz access point | Native aspect ratio, 90/120 Hz, AV1, touch, pen |
| WX | Windows x64 preview at 973f1ef | Moonlight Qt for Windows x64 | 1080p60 H.264 SDR, Ethernet | HEVC, AV1, XInput, Sony HID, surround |
| LX | Linux/Wayland PC, keyboard, mouse and pad | PC on the same compositor | 1080p60 H.264 SDR, Ethernet | 1440p120, 4K60, HDR, separate AMD/Intel/NVIDIA results |
| HH | Linux handheld in game mode | PC on the same handheld | 1080p60 H.264 SDR | Native resolution, Steam Input, suspend/resume, battery and heat |

**Common path.** Use the same Hermes build, host session type, application, scene, encoder, codec profile, output route, display refresh and controller. Use a separate client device from the host. Start at **1080p60 H.264 SDR, 20 Mbps fixed, stereo** on a stable link. Use GameStream for this comparison. If an optional transport takes over, select a host configuration that keeps all clients on GameStream. Confirm what actually negotiated. A fallback to a different codec invalidates a matched codec comparison.

**Two passes.** First run untouched defaults and count the steps, prompts, failed starts and adjustments required to play. Then run the matched configuration. Record both. If a reference cannot use the same Hermes session, mark it blocked and investigate compatibility. A separate Apollo or Sunshine run can inform product design but changes the host variable.

**Repeatability.** Use the same scene or replay and start from comparable device temperatures. Rotate client order across three rounds. For steady-state data, warm up for 60 seconds and capture five minutes per client per round. Log startup separately. Add one 30-minute run per client for drift, heat and delayed stalls. Preserve individual runs, including failures.

**Disruption.** Use a separate run after the clean tests. On an isolated test connection, interrupt delivery for 500 ms at 60, 120 and 180 seconds of a moving scene. Use the same controllable test link for every client. Record actual interruption times and restore the clean path after each event. Measure from link restoration to one second of continuous moving video, audible sound and responsive controls. Report the three events individually. Uncontrolled Wi-Fi drops are useful field reports but cannot substitute for matched interruptions.

### Proposed acceptance criteria

Use the **same external measurement method** for every client. For each device, calculate Hestia minus each reference separately. Compare the median of three per-run values and publish all three plus the worst case. A crash, stuck control or unrecoverable freeze fails the relevant task even if the median looks good. Treat a difference smaller than measurement uncertainty as inconclusive if it could cross a threshold.

| ID | How to measure | Proposed pass condition per reference |
| --- | --- | --- |
| S01 | Time discovery, manual add and successful pairing independently. Repeat after reopening the client. | One usable host entry and no repeated PIN after restart. Manual entry works when discovery is unavailable. |
| S02 | Timestamp selection, first visibly changing frame and first accepted action. Separate cold launch and warm resume. | 10/10 successful cycles, no orphan game. Median first-frame and interaction times each within 1 s of the reference or faster. |
| T01, T02, L01 | Film navigation and capture all screen edges. Repeat focus changes ten times. | No lost focus, double actions, trapped cursor, unintended crop or missed first input. |
| V02 | Film the button and screen together at 240 fps or faster. Use a consistent observable press point or input LED. Collect at least 50 presses per run. | Median and p95 input-to-visible-response each at most one displayed frame slower. At 60 Hz one frame is 16.67 ms, at 120 Hz it is 8.33 ms. |
| V03 | Use a visible frame counter on a constant-motion source. Count gaps longer than 1.5 source frame periods and record p95/p99 intervals. Exclude deliberate interruptions. | At most one additional long gap per minute and no unexplained freeze of 250 ms or more on a clean link. |
| A01 | Record the same flash/click with a shared audio/video clock. Measure absolute A/V offset at start and finish and count audible gaps. | Offset within 20 ms of the reference or better, drift at most 20 ms over 30 minutes and no additional dropouts on a clean link. |
| R01 | Record recovery from each interruption and whether the released control remains active. | Recovery in all events, median recovery at most 500 ms behind the reference and no stuck input. |
| I01, M02 | Record the host's input viewer and the physical or virtual input sequence. Repeat ten times. | No missing releases, swapped players, duplicate actions or taps leaking through the overlay. |

For other tasks, use the stated outcome in the queue. If the reference also fails a basic safety or usability check, document both failures and keep the Hestia defect open. Revisit the proposed limits after collecting baseline variance on real devices.

### Reading the numbers

- **Input-to-visible response** includes the controller, network, game, encoder, decoder and display. A 240 fps camera samples every 4.17 ms. Record the camera rate and any difference in TV processing.
- **Frame delivery** measures what appeared on screen. A 60 FPS average can conceal alternating short and long frames. Look at the longest gap and the time series.
- **Decoder latency** helps locate a cause. One [Hestia change][tail] reported a codec p95 drop from 32.25 ms to 9.25 ms on one device. This is a before/after decoder observation only. It supplies no Moonlight or Artemis result.
- **Queue growth** can mimic network lag. A [Balanced pacing investigation][balanced] observed approximately 145 ms of accumulated delay before the change. Compare queue depth before and after a loss burst. Check the [report field definitions][video] before comparing counters.
- **Audio** and **video** can fail independently. If sound continues while video stops, record both. For Android Direct video, distinguish buffer release, rendering and callback arrival. Never add separate stage percentiles to estimate total p95.

## Parity sign-off

Use one copy of the relevant line per physical device, OS and reference version. Attach the evidence next to the checked line. Any unresolved applicable P0 item keeps the line open. A shared scenario can reuse the same Hestia capture for two reference comparisons when the setup is identical.

**Common set** · S01, S02, V01 (H.264 SDR), V02, V03, I01, A01 and R01. Run each device's additional cases below. P1 capabilities such as HDR and surround receive their own results and cannot be inferred from SDR stereo. For shared checks, compare the common outcome. For instance, adding a second address is a Hestia regression check within S01. A reference without that option can still provide pairing and discovery timings.

- [ ] **TV × Moonlight Android** · Common set + T01, T02 and 1440p60 HEVC SDR on a 4K display.
- [ ] **TV × Artemis** · Common set + T01, T02 and 1440p60 HEVC SDR on the same TV.
- [ ] **PH × Moonlight Android** · Common set + M01 and M02. Record a touch-only run separately.
- [ ] **PH × Artemis** · Common set + M01 and M02. Document any control-layout workarounds.
- [ ] **LX × Moonlight Qt** · Common set + L01–L05. Record the GPU, driver, compositor and actual decoder path.
- [ ] **HH × Moonlight Qt** · Common set + T01, L08 and I02 where applicable. Include the controller source.
- [ ] **LX × Moonlight Qt extended desktop** · L06, L07 and L09. Keep separate results per GPU and compositor.
- [ ] **WX × Moonlight Qt for Windows** · Preview SDR only. Run the common set and W01–W03 using the branch revision. Record unsupported HDR separately.
- [ ] **HDR extension** · Duplicate per supported device/reference. Require V04 plus V02, V03 and S02 repeated in HDR.
- [ ] **Surround extension** · Duplicate per supported device/reference and speaker layout. Require A02 and A01 repeated with that output route.

### Results log

Replace the placeholder with one row per device, reference and task. Use **pass**, **fail**, **blocked**, **N/A** or **pending**. Link a raw report or issue for every decision. Re-run affected tasks when the decoder, timing, input or host behaviour changes.

| Date | Device and OS | Hestia / Hermes | Reference | Task | Hestia result | Reference result | Verdict | Evidence / owner |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| — | — | — | — | — | — | — | Pending | Awaiting matched runs |

## Test report

Copy this block into a new issue or test comment. Remove secrets, pairing codes, personal addresses and identifying details from attachments before sharing.

```text
Task ID, priority, device ID and tester
Date/time (UTC), Hestia SHA, reference version, Hermes build
Client hardware, OS, driver, display resolution/Hz, input and audio devices
Desktop only — display backend, compositor, monitor scale, VRR, focus, capture and controller source
Host GPU, encoder, app/scene, isolated or normal session, virtual display
Network, connection type, baseline RTT, loss, disruption schedule
Pass type (defaults or matched), client order, duration, camera rate
Requested and negotiated resolution, FPS, codec, bitrate, HDR, speaker layout
Actual decoder, renderer, transport, pacing, controller source
Steps and expected outcome
Hestia observations and raw values for each run
Reference observations and raw values for each run
Difference, measurement uncertainty, first failing cycle and timestamp
Verdict, reason, workaround, issue link, owner and retest build
Attachments (client reports, matched host logs, photos, high-speed capture)
```

### Where to investigate a failure

| Symptom | Start here | Existing regression coverage |
| --- | --- | --- |
| Lost focus, dead buttons or failed cancel | [Library UI][hui], [launch][hlaunch], [menu routing][hmenu] | [TV focus][hfocus], [launch cancellation][hcancel] |
| Crop, black bars or misaligned touch | [Android video layout][video], [stream input][htouch] | [Direct video geometry][hlayout] |
| Rising delay or stutter | [Pacing][hpacing], [video recovery][hrec], [report fields][video] | Burst scheduling, keyframe wait, decoder backlog and jitter tests in those modules |
| Audio gaps or growing A/V offset | [Audio FIFO][hfifo] | Underrun, priming, channel layout and crossfade tests |
| Stuck input or wrong player | [Gamepad state][hpad], [virtual controls][hvirtual], [menu routing][hmenu] | Reconnection, simultaneous fingers and neutral gamepad state while the menu is open |
| Bitrate never recovers | [Bitrate controller][hbit] | Sustained loss, metered cap, recovery and cooldown tests |

Run the relevant checks from the repository root in a configured [Linux development environment][h]. These commands exercise code and simulated UI behaviour. Keep device sign-off separate.

```sh
cargo test -p hestia-app --test tv_quit_focus --test direct_video_layout --test session_launch
cargo test -p hestia-app desktop_input
cargo test -p hestia-frontend
cargo test -p hestia-media
cargo test -p hestia-stream
```

When updating the baseline, pin the new revision and reference tags, recheck the changed matrix rows and keep older results dated. The [CI workflow][ci] describes the wider automated suite.


[73]: https://github.com/Open-Pantheon/hestia/issues/73
[h]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/README.md
[hui]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/apps/hestia-app/ui/pages.slint
[video]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/docs/VIDEO.md
[hset]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-core/src/settings.rs
[hrec]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-stream/src/video.rs
[hpad]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-frontend/src/gamepad.rs
[htouch]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-frontend/src/stream_input.rs
[hvirtual]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-frontend/src/virtual_pad.rs
[hbit]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-stream/src/bitrate.rs
[hquic]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/docs/QUIC-VALIDATION.md
[hlaunch]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-frontend/src/controller/launch.rs
[hprofiles]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-frontend/src/controller/profiles.rs
[hfocus]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/apps/hestia-app/tests/tv_quit_focus.rs
[hmenu]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-frontend/src/pad_menu.rs
[hlayout]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/apps/hestia-app/tests/direct_video_layout.rs
[hpacing]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-media/src/pacing.rs
[hfifo]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-media/src/audio_fifo.rs
[hplatform]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-frontend/src/platform/input.rs
[hdiag]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-core/src/diagnosis.rs
[road]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/docs/ROADMAP.md
[hcancel]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/apps/hestia-app/tests/session_launch.rs
[ci]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/.github/workflows/ci.yml
[rotate]: https://github.com/Open-Pantheon/hestia/commit/3add71182444c69380606e7745a12b2f867d2dd2
[control]: https://github.com/Open-Pantheon/hestia/commit/8d1dfe2785dd5764485e6bc23cfbaca4a11b3535
[focusfix]: https://github.com/Open-Pantheon/hestia/commit/c11edf653c927c0db667f64baa3bc74302ab7c09
[menufix]: https://github.com/Open-Pantheon/hestia/commit/6c5f402cc46673b34aa86ec2ab4999e00c3c1503
[bars]: https://github.com/Open-Pantheon/hestia/commit/7899360897ae0112ed53b1ba0f4a8a1c7860edc3
[realtek]: https://github.com/Open-Pantheon/hestia/commit/33078eb836f85f166541bce5349e7a08a407e6a2
[backlog]: https://github.com/Open-Pantheon/hestia/commit/3112a3fe629b5d3ca53aa9776f35acbc77ffd2bd
[tail]: https://github.com/Open-Pantheon/hestia/commit/3c6bb524797911e9cede587d2297344d43804cf9
[balanced]: https://github.com/Open-Pantheon/hestia/commit/3b9b493f77fc5806f5e78ecc428b749911f53b0b
[qt]: https://github.com/moonlight-stream/moonlight-qt/releases/tag/v6.2.0
[qread]: https://github.com/moonlight-stream/moonlight-qt/blob/v6.2.0/README.md
[qset]: https://github.com/moonlight-stream/moonlight-qt/blob/v6.2.0/app/gui/SettingsView.qml
[qpad]: https://github.com/moonlight-stream/moonlight-qt/blob/v6.2.0/app/streaming/input/gamepad.cpp
[qpc]: https://github.com/moonlight-stream/moonlight-qt/blob/v6.2.0/app/gui/PcView.qml
[qapp]: https://github.com/moonlight-stream/moonlight-qt/blob/v6.2.0/app/gui/AppView.qml
[ma]: https://github.com/moonlight-stream/moonlight-android/releases/tag/v12.2
[mset]: https://github.com/moonlight-stream/moonlight-android/blob/v12.2/app/src/main/res/xml/preferences.xml
[mpad]: https://github.com/moonlight-stream/moonlight-android/blob/v12.2/app/src/main/java/com/limelight/binding/input/ControllerHandler.java
[mgame]: https://github.com/moonlight-stream/moonlight-android/blob/v12.2/app/src/main/java/com/limelight/Game.java
[mapp]: https://github.com/moonlight-stream/moonlight-android/blob/v12.2/app/src/main/java/com/limelight/AppView.java
[mpc]: https://github.com/moonlight-stream/moonlight-android/blob/v12.2/app/src/main/java/com/limelight/PcView.java
[ar]: https://github.com/ClassicOldSong/moonlight-android/releases/tag/v20.2.6
[aread]: https://github.com/ClassicOldSong/moonlight-android/blob/v20.2.6/README.md
[aset]: https://github.com/ClassicOldSong/moonlight-android/blob/v20.2.6/app/src/main/res/xml/preferences.xml
[apad]: https://github.com/ClassicOldSong/moonlight-android/blob/v20.2.6/app/src/main/java/com/limelight/binding/input/ControllerHandler.java
[agame]: https://github.com/ClassicOldSong/moonlight-android/blob/v20.2.6/app/src/main/java/com/limelight/Game.java
[aapp]: https://github.com/ClassicOldSong/moonlight-android/blob/v20.2.6/app/src/main/java/com/limelight/AppView.java
[apc]: https://github.com/ClassicOldSong/moonlight-android/blob/v20.2.6/app/src/main/java/com/limelight/PcView.java
[qkeys]: https://github.com/moonlight-stream/moonlight-docs/wiki/Setup-Guide
[hdesktop]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/apps/hestia-app/src/desktop_input.rs
[hstreamui]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/apps/hestia-app/ui/stream.slint
[hinhibit]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/apps/hestia-app/src/wl_inhibit.rs
[houtput]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-media/src/wayland_output.rs
[hgamescope]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/apps/hestia-app/src/desktop_input/game_mode.rs
[hkeys]: https://github.com/Open-Pantheon/hestia/blob/b492f6783a7cceb596e16ab54f34cdff560c2d82/crates/hestia-core/src/shortcuts.rs
[hwin]: https://github.com/Open-Pantheon/hestia/blob/973f1efe1fc644478599f4a01de597747554b7cf/README.md
[hwininput]: https://github.com/Open-Pantheon/hestia/blob/973f1efe1fc644478599f4a01de597747554b7cf/apps/hestia-app/src/desktop_input.rs
[hwinpads]: https://github.com/Open-Pantheon/hestia/blob/973f1efe1fc644478599f4a01de597747554b7cf/crates/hestia-frontend/src/windows_pads.rs
[hwindec]: https://github.com/Open-Pantheon/hestia/blob/973f1efe1fc644478599f4a01de597747554b7cf/crates/hestia-ffmpeg-sys/shim/hestia-ffmpeg-win.c
