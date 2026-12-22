"""UDP server that receives PCM audio from the phone and plays it into the virtual sink."""

import asyncio
import logging
import struct
import time as _time
from typing import Callable, Optional

import numpy as np

from . import protocol
from .audio_system import create_output
from .jitter_buffer import JitterBuffer, PlayoutKind
from .opus_codec import OpusDecoder, _OPUS_AVAILABLE
from .pairing import PairingStore, verify_pairing
from .rnnoise import create_suppressor
from .stream_stats import StreamSnapshot, StreamStatsCollector

_log = logging.getLogger(__name__)

# How long an address stays cleared to send audio after its last packet. Long
# enough to survive a brief WiFi stall, short enough that a released DHCP
# lease can't be inherited mid-call.
AUDIO_SOURCE_TTL = 60.0

# UDP doesn't tell the phone whether anyone is listening, so tell it.
KEEPALIVE_INTERVAL = 2.0

MAX_CONCEALED_FRAMES = 5  # 100 ms

# One-byte tags so the jitter buffer can carry either codec.
_RAW_PCM = b"P"
_OPUS = b"O"


class AudioBridge:
    """Turns received audio packets into a steady stream for the virtual sink.

    The network thread only files packets into the jitter buffer; decoding and
    processing happen in ``render``, on the output thread, at the moment the
    audio is needed. Nothing queues up in between, so the only delay is the
    one the jitter buffer decided on.
    """

    def __init__(self):
        self._output = None
        self._opus_decoder: Optional[OpusDecoder] = None
        self._gain: float = 1.0
        self._noise_suppressor = create_suppressor(frame_size=protocol.OPUS_FRAME_SAMPLES)
        # Processed PCM not yet handed to the output: Opus frames are 20 ms
        # and the output asks for less than that at a time.
        self._ready = b""
        self._jitter = JitterBuffer()
        self._stream_stats = StreamStatsCollector(frame_ms=protocol.OPUS_FRAME_SIZE_MS)
        self._concealed_run = 0
        self._last_pcm_frame_len = protocol.OPUS_FRAME_SAMPLES * protocol.SAMPLE_WIDTH
        self._level = 0.0
        # Called (from the output thread) if the audio server goes away.
        self.on_output_error: Optional[Callable[[str], None]] = None

    def start_output(self) -> None:
        if _OPUS_AVAILABLE:
            self._opus_decoder = OpusDecoder()
            _log.info("Opus decoder ready")
        else:
            _log.warning("Opus decoder unavailable — only raw PCM will work")
        output = create_output(protocol.SAMPLE_RATE, self.render, on_error=self._output_failed)
        output.start()
        self._output = output

    def _output_failed(self, message: str) -> None:
        if self.on_output_error is not None:
            self.on_output_error(message)

    @property
    def gain(self) -> float:
        return self._gain

    @gain.setter
    def gain(self, value: float) -> None:
        # Clamp between 0.0 and 5.0 (0% to 500%)
        self._gain = max(0.0, min(5.0, value))
        _log.debug("Gain set to %.2f", self._gain)

    @property
    def noise_suppression_enabled(self) -> bool:
        return self._noise_suppressor.enabled

    @noise_suppression_enabled.setter
    def noise_suppression_enabled(self, value: bool) -> None:
        self._noise_suppressor.enabled = value
        _log.debug("Noise suppression %s", "enabled" if value else "disabled")

    def set_voice_only(self, voice_only: bool) -> None:
        """Whether noise reduction removes all but speech, or steady noise only."""
        suppressor = create_suppressor(protocol.OPUS_FRAME_SAMPLES, voice_only)
        suppressor.enabled = self.noise_suppression_enabled
        # The output thread picks the new one up on its next frame.
        self._noise_suppressor = suppressor

    @property
    def level(self) -> float:
        """Peak of the audio being played right now, 0.0 to 1.0."""
        return self._level

    def stats(self) -> StreamSnapshot:
        """Current stream quality. Called from the UI thread once a second."""
        jitter_stats = self._jitter.stats
        return self._stream_stats.snapshot(
            lost=jitter_stats.lost,
            duplicates=jitter_stats.duplicates,
            reordered=jitter_stats.reordered,
            loss_percent=jitter_stats.loss_percent,
            buffer_ms=self._jitter.pending * protocol.OPUS_FRAME_SIZE_MS,
        )

    def begin_stream(self) -> None:
        """A phone just (re)connected: its sequence counter starts over."""
        self._jitter.reset()

    def push_pcm(self, sequence: int, pcm: bytes) -> None:
        """File a raw PCM16 frame (legacy path, no codec involved)."""
        self._stream_stats.record_packet(len(pcm))
        self._jitter.push(sequence, _RAW_PCM + pcm)

    def push_opus(self, sequence: int, opus_data: bytes) -> None:
        """File one Opus frame."""
        if self._opus_decoder is None:
            _log.debug("Opus frame received but decoder unavailable")
            return
        self._stream_stats.record_packet(len(opus_data))
        self._jitter.push(sequence, _OPUS + opus_data)

    def render(self, needed: int) -> bytes:
        """Exactly ``needed`` bytes of audio. Output thread only."""
        while len(self._ready) < needed:
            pcm = self._next_pcm()
            if pcm is None:
                # No stream: hand over what is left, padded with silence.
                chunk = self._ready.ljust(needed, b"\x00")
                self._ready = b""
                break
            self._ready += self._noise_suppressor.process(pcm)
        else:
            chunk, self._ready = self._ready[:needed], self._ready[needed:]
        return self._finish(chunk)

    def _next_pcm(self) -> Optional[bytes]:
        """The next frame of audio, or None while there is no stream."""
        slot = self._jitter.pop()
        if slot.kind is PlayoutKind.IDLE:
            return None
        if slot.kind is PlayoutKind.FRAME:
            pcm = self._decode(slot.payload)
            if pcm is not None:
                self._concealed_run = 0
                if slot.merge_with is not None:
                    following = self._decode(slot.merge_with)
                    if following is not None:
                        pcm = crossfade(pcm, following)
                return pcm
        return self._conceal()

    def _decode(self, tagged: bytes) -> Optional[bytes]:
        kind, payload = tagged[:1], tagged[1:]
        if kind == _RAW_PCM:
            # Phones only ever send whole samples; an odd tail is corruption.
            pcm = payload[: len(payload) // 2 * 2]
            if not pcm:
                return None
            self._last_pcm_frame_len = len(pcm)
            return pcm
        if self._opus_decoder is None:
            return None
        try:
            return self._opus_decoder.decode(payload)
        except Exception:
            # A corrupt/hostile Opus frame raises an opuslib exception; treat
            # it like a frame that never arrived.
            _log.debug("Concealing undecodable Opus frame")
            return None

    def _conceal(self) -> bytes:
        self._concealed_run += 1
        # libopus extrapolates convincingly for a few frames and turns into a
        # drone after that.
        if self._opus_decoder is not None and self._concealed_run <= MAX_CONCEALED_FRAMES:
            try:
                pcm = self._opus_decoder.decode_lost()
                if pcm:
                    return pcm
            except Exception:
                _log.debug("Concealment failed, playing silence")
        return b"\x00" * self._last_pcm_frame_len

    def _finish(self, chunk: bytes) -> bytes:
        """Apply gain and measure the result."""
        samples = np.frombuffer(chunk, dtype=np.int16)
        gain = self._gain
        if gain != 1.0:
            scaled = (samples.astype(np.float32) * gain).clip(-32768.0, 32767.0)
            samples = scaled.astype(np.int16)
            chunk = samples.tobytes()
        peak = float(np.abs(samples.astype(np.int32)).max()) / 32768.0 if len(samples) else 0.0
        # Jump up instantly, fall back over ~200 ms, so the UI can sample this
        # at its own pace without missing a syllable.
        self._level = max(peak, self._level * 0.85)
        return chunk

    def stop_output(self) -> None:
        if self._output is not None:
            self._output.stop()
            self._output = None
        self._ready = b""
        self._concealed_run = 0
        self._level = 0.0
        self._noise_suppressor.reset()
        self._jitter.reset()
        self._stream_stats.reset()


def crossfade(first: bytes, second: bytes) -> bytes:
    """Blend two consecutive frames into the duration of one."""
    a = np.frombuffer(first, dtype=np.int16).astype(np.float32)
    b = np.frombuffer(second, dtype=np.int16).astype(np.float32)
    length = min(len(a), len(b))
    fade_in = np.linspace(0.0, 1.0, length, dtype=np.float32)
    # Starts exactly like ``first`` and ends exactly like ``second``, so both
    # neighbours still join up without a click.
    mixed = a[:length] * (1.0 - fade_in) + b[len(b) - length :] * fade_in
    return mixed.astype(np.int16).tobytes()


class _MicServerProtocol(asyncio.DatagramProtocol):
    def __init__(
        self,
        bridge: AudioBridge,
        on_hello: Optional[Callable[[tuple, str, int, bytes, bytes], None]],
        on_bye: Optional[Callable[[tuple], None]],
        on_pairing_request: Optional[Callable[[tuple, str], None]],
        store: Optional[PairingStore] = None,
    ):
        self._bridge = bridge
        self._on_hello = on_hello
        self._on_bye = on_bye
        self._on_pairing_request = on_pairing_request
        self.transport = None
        self._store = store if store is not None else PairingStore()
        self._pending_pairing: dict = {}  # addr -> {"pin": str, "device_name": str, "ts": float}
        self._pair_ttl = 60.0  # seconds a challenge stays valid before expiring
        # Addresses cleared to send audio, with the time we last heard from
        # them. Pairing only authenticates HELLO; without this table any host
        # on the LAN could push audio straight into the virtual microphone by
        # sending an AUDIO datagram to the port, no credentials involved.
        self._audio_sources: dict[tuple, float] = {}
        self._source_device_id = b""
        self._unauthorized_audio = 0
        self._replaced: set[tuple] = set()

    def connection_made(self, transport):
        self.transport = transport

    def datagram_received(self, data: bytes, addr) -> None:
        try:
            unpacked = protocol.unpack(data)
            if unpacked is None:
                return
            packet_type, payload = unpacked

            if packet_type == protocol.HELLO:
                self._handle_hello(addr, payload)
            elif packet_type == protocol.AUDIO:
                sequence, pcm = payload
                if self._accept_audio_from(addr):
                    self._bridge.push_pcm(sequence, pcm)
            elif packet_type == protocol.AUDIO_OPUS:
                sequence, opus_data = payload
                if self._accept_audio_from(addr):
                    self._bridge.push_opus(sequence, opus_data)
            elif packet_type == protocol.BYE:
                # Only the phone we are listening to can end the session.
                if self._audio_sources.pop(addr, None) is not None and self._on_bye:
                    self._on_bye(addr)
            elif packet_type == protocol.PAIR_RESP:
                self._handle_pair_response(addr, payload)
            elif packet_type == protocol.PAIR_CHAL:
                # Shouldn't receive this on desktop, but handle gracefully
                _log.debug("Unexpected PAIR_CHAL from %s", addr)
        except (ValueError, TypeError, KeyError, IndexError, struct.error) as exc:
            # Includes struct.error (short AUDIO/OPUS frames) and broad runtime
            # failures from the Opus decoder on a corrupted frame. Without this
            # a single hostile datagram would escape to asyncio and spam a full
            # stack trace per packet (log-flood). The loop survives regardless;
            # we just drop cleanly instead.
            _log.debug("Dropping malformed datagram from %s: %s", addr, exc)
            return

    def _accept_audio_from(self, addr) -> bool:
        """Whether this address completed a HELLO/pairing handshake recently.

        Phones re-bind to a new source port on every reconnect (and DHCP can
        move them to a new IP), so entries expire instead of living forever —
        a stale one would keep accepting audio from whatever now holds that
        address.
        """
        last_seen = self._audio_sources.get(addr)
        now = _time.monotonic()
        if (
            last_seen is None
            or last_seen + AUDIO_SOURCE_TTL < now
            # Unpaired from the desktop while it was streaming.
            or self._store.get(self._source_device_id) is None
        ):
            self._audio_sources.pop(addr, None)
            self._unauthorized_audio += 1
            # A phone that still thinks it is on air — this app restarted, or
            # its WiFi was away for longer than the TTL — has to be told to
            # connect again. About once a second, at 50 packets a second.
            if self._unauthorized_audio % 50 == 1:
                reason = protocol.BYE_REPLACED if addr in self._replaced else None
                self.transport.sendto(protocol.pack_bye(reason), addr)
            # One line per burst, not per packet: an unauthorized sender
            # streaming 50 packets a second would otherwise flood the log.
            if self._unauthorized_audio % 100 == 1:
                _log.warning(
                    "Ignoring audio from unauthenticated source %s (%d dropped so far)",
                    addr[0],
                    self._unauthorized_audio,
                )
            return False
        self._audio_sources[addr] = now
        return True

    def _authorize_audio_source(self, addr, device_id: bytes) -> None:
        # One microphone, one source: the phone that connected last takes
        # over. Two phones interleaving their sequence numbers would only
        # produce noise.
        if device_id != self._source_device_id:
            self._replaced = set(self._audio_sources) - {addr}
            for old in self._replaced:
                self.transport.sendto(protocol.pack_bye(protocol.BYE_REPLACED), old)
        self._audio_sources.clear()
        self._audio_sources[addr] = _time.monotonic()
        self._source_device_id = device_id
        self._bridge.begin_stream()

    def send_keepalive(self) -> None:
        for addr in self._audio_sources:
            self.transport.sendto(protocol.pack_keepalive(), addr)

    def say_goodbye(self) -> None:
        """Tell the phone this end is going away, so it starts looking for it."""
        for addr in self._audio_sources:
            self.transport.sendto(protocol.pack_bye(), addr)

    def _handle_hello(self, addr, payload) -> None:
        # payload is (version, device_id, auth_token, name)
        version, device_id, auth_token, name = payload

        if device_id is not None and auth_token is not None:
            # Paired HELLO - verify credentials
            if verify_pairing(device_id, auth_token, self._store):
                stored_name = self._store.get_name(device_id) or name
                _log.info("Trusted device connected: %s (%s)", stored_name, addr[0])
                self._authorize_audio_source(addr, device_id)
                if self._on_hello:
                    self._on_hello(addr, stored_name, version, device_id, auth_token)
                # Reply so the phone's connect handshake resolves. pack_hello has
                # no credentials, so the phone starts streaming immediately and
                # does not re-save (or reset) its stored creds.
                self.transport.sendto(protocol.pack_hello(stored_name), addr)
                return
            else:
                _log.warning("Invalid auth token from %s (%s)", name, addr[0])
                # Fall through to new device pairing

        # New/unpaired device - send pairing challenge
        pin = protocol.generate_pin()
        self._pending_pairing[addr] = {"pin": pin, "device_name": name, "ts": _time.monotonic()}
        challenge = protocol.pack_pair_challenge(pin)
        self.transport.sendto(challenge, addr)
        _log.info("Pairing challenge sent to %s (%s): PIN=%s", name, addr[0], pin)

        if self._on_pairing_request:
            self._on_pairing_request(addr, pin)

    def _handle_pair_response(self, addr, pin_payload) -> None:
        pending = self._pending_pairing.pop(addr, None)
        if not pending:
            _log.warning("PAIR_RESP from unknown addr: %s", addr)
            return

        # Reject expired challenges: the PIN shown on the desktop is only valid
        # for a short window, and cleaning up here caps memory for never-
        # answered pairing requests.
        if pending["ts"] + self._pair_ttl < _time.monotonic():
            _log.info("Expired pairing challenge from %s (%s)", pending["device_name"], addr[0])
            return

        # Require the echoed PIN to match the one we sent. Every client in this
        # codebase (mobile) echoes it, so a missing/empty payload is rejected
        # too — otherwise a bare [PAIR_RESP] byte would silently pair.
        if pin_payload != pending["pin"]:
            _log.warning(
                "PIN mismatch from %s (%s): got %r",
                pending["device_name"],
                addr[0],
                pin_payload,
            )
            return

        # Generate device credentials
        device_id = protocol.generate_device_id()
        auth_token = protocol.generate_auth_token()

        # Store credentials
        self._store.add(device_id, auth_token, pending["device_name"])

        # Send ACK with credentials
        ack = protocol.pack_pair_ack(device_id, auth_token)
        self.transport.sendto(ack, addr)
        self._authorize_audio_source(addr, device_id)
        _log.info("Device paired successfully: %s (%s)", pending["device_name"], addr[0])

        # Notify UI
        if self._on_hello:
            self._on_hello(addr, pending["device_name"], protocol.PROTOCOL_VERSION, device_id, auth_token)


async def run_server(
    host: str,
    port: int,
    bridge: AudioBridge,
    on_hello: Optional[Callable[[tuple, str, int, bytes, bytes], None]] = None,
    on_bye: Optional[Callable[[tuple], None]] = None,
    on_pairing_request: Optional[Callable[[tuple, str], None]] = None,
    store: Optional[PairingStore] = None,
):
    loop = asyncio.get_running_loop()
    transport, _ = await loop.create_datagram_endpoint(
        lambda: _MicServerProtocol(bridge, on_hello, on_bye, on_pairing_request, store),
        local_addr=(host, port),
    )
    return transport