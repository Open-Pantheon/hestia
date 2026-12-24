import assert from "node:assert/strict";
import test from "node:test";
import { createPairedPlayout } from "./paired-playout.mjs";

const PACKET_US = 5_000;
const START_BUFFER = 0.25;

async function openPlayout(t) {
    const submitted = [];
    const scheduled = [];
    const clock = { now: 0 };
    let output;
    class AudioContext {
        sampleRate = 48_000;
        sinkId = { type: "none" };
        get currentTime() { return clock.now; }
        async resume() {}
        async close() {}
        createAnalyser() { return { connect() {} }; }
        createBufferSource() {
            return { connect() {}, start(time) { scheduled.push(Math.round((time - START_BUFFER) * 1000)); } };
        }
        createBuffer(_channels, frames, sampleRate) {
            return { duration: frames / sampleRate, copyToChannel() {} };
        }
    }
    class AudioDecoder {
        state = "configured";
        decodeQueueSize = 0;
        constructor(callbacks) { output = callbacks.output; }
        configure() {}
        decode({ timestamp }) { submitted.push(timestamp); }
        close() { this.state = "closed"; }
    }
    class EncodedAudioChunk {
        constructor({ timestamp }) { this.timestamp = timestamp; }
    }
    Object.assign(globalThis, {
        AudioContext, AudioDecoder, EncodedAudioChunk,
        requestAnimationFrame: () => 1, cancelAnimationFrame: () => {},
    });
    const playout = await createPairedPlayout({ getContext: () => ({}) }, false, false);
    t.after(() => playout.close());
    let decoded = 0;
    return {
        submitted, scheduled, clock,
        send: timestampUs => playout.audio(timestampUs, Uint8Array.of(1)),
        // Chromium numbers its output continuously from the first packet.
        decode() {
            output({
                timestamp: submitted[0] + decoded++ * PACKET_US,
                numberOfChannels: 2, numberOfFrames: 240, copyTo() {}, close() {},
            });
        },
    };
}

test("keeps audio on the source timeline after lost packets", async t => {
    const { send, decode, scheduled } = await openPlayout(t);
    for (const timestamp of [0, 5_000, 105_000, 110_000]) {
        send(timestamp);
        decode();
    }
    assert.deepEqual(scheduled, [0, 5, 105, 110]);
});

test("keeps expired packets out of the decoder queue", async t => {
    const { send, submitted, clock } = await openPlayout(t);
    send(0);
    clock.now = START_BUFFER + 0.101;
    for (let timestamp = 5_000; timestamp < 400_000; timestamp += PACKET_US) send(timestamp);
    assert.equal(submitted[1], 105_000);
    assert.equal(submitted.length, 32);
});
