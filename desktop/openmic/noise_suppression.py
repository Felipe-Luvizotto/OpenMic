"""Real-time spectral noise suppression for the received PCM stream.

Background noise (a fan, hiss, traffic) is steady while speech comes and
goes, so the quietest level each frequency band reached over the last few
seconds is a good estimate of the noise in it — even in the middle of a
sentence, and without ever mistaking a long vowel for noise. Each band is
then turned down according to how little it stands out from that estimate.

Frames are processed with weighted overlap-add using a Hann window, whose 50%
overlap sums to a constant, so changing gains between frames doesn't click.
"""

import numpy as np

# Smoothing of the power spectrum the minimum is searched in.
_POWER_SMOOTHING = 0.85
# The minimum covers this many blocks of this many frames (10 ms each): 4 s,
# longer than anyone holds a note mid-sentence.
_BLOCKS = 8
_BLOCK_FRAMES = 50
# The minimum of a fluctuating signal sits below its average; scale it back.
_MINIMUM_BIAS = 2.2
# Until a pause has been heard the "minimum" may well be speech, so trust in
# the estimate builds up over the first second.
_LEARNING_FRAMES = 100
# How much the signal-to-noise estimate leans on the previous frame. High
# values are what keeps the residue from turning into "musical" warbling.
_SNR_SMOOTHING = 0.96
# Noise is turned down by 20 dB rather than muted: total silence between
# words sounds like the call dropped.
_GAIN_FLOOR = 0.1


class NoiseSuppressor:
    """Frame-by-frame spectral noise reduction over a mono int16 stream."""

    def __init__(self, frame_size: int = 960):
        self._frame_size = frame_size
        self._hop = frame_size // 2
        # Periodic Hann: unlike np.hanning it overlaps to exactly 1.0.
        phase = 2 * np.pi * np.arange(frame_size) / frame_size
        self._window = (0.5 - 0.5 * np.cos(phase)).astype(np.float32)
        self.enabled = True
        self.reset()

    def reset(self) -> None:
        """Drop all buffered samples and the learned noise.

        Call between sessions (server stop/start) so noise learned from a
        previous connection doesn't bias the start of the next one.
        """
        bins = self._frame_size // 2 + 1
        self._input = np.zeros(0, dtype=np.float32)
        self._ola = np.zeros(self._frame_size, dtype=np.float32)
        self._frames = 0
        self._power = np.zeros(bins)
        self._block_min = np.full(bins, np.inf)
        self._minima = np.full((_BLOCKS, bins), np.inf)
        self._speech_power = np.zeros(bins)

    def process(self, pcm: bytes) -> bytes:
        """Feed in PCM16 bytes; returns the processed bytes ready so far.

        Because frames are analysed with 50% overlap, output lags input by
        half a frame — a chunk may return fewer processed bytes than were
        fed in (or none yet, while the first frame fills). Nothing is lost:
        unprocessed samples stay buffered for the next call.
        """
        if not self.enabled:
            return pcm

        incoming = np.frombuffer(pcm, dtype=np.int16).astype(np.float32)
        self._input = np.concatenate([self._input, incoming])

        out_frames = []
        while len(self._input) >= self._frame_size:
            frame = self._input[: self._frame_size]
            self._input = self._input[self._hop :]

            self._ola[: self._frame_size] += self._process_frame(frame)
            out_frames.append(self._ola[: self._hop].copy())
            self._ola = np.concatenate(
                [self._ola[self._hop :], np.zeros(self._hop, dtype=np.float32)]
            )

        if not out_frames:
            return b""
        out = np.concatenate(out_frames)
        return out.clip(-32768, 32767).astype(np.int16).tobytes()

    def _process_frame(self, frame: np.ndarray) -> np.ndarray:
        spectrum = np.fft.rfft(frame * self._window)
        power = np.abs(spectrum) ** 2
        noise = np.maximum(self._track_noise(power), 1e-6)

        # Decision-directed estimate (Ephraim & Malah): mostly what the
        # previous frame turned out to contain, partly what this one shows.
        excess = np.maximum(power / noise - 1.0, 0.0)
        snr = _SNR_SMOOTHING * self._speech_power / noise + (1.0 - _SNR_SMOOTHING) * excess
        gain = np.maximum(snr / (1.0 + snr), _GAIN_FLOOR)
        # An onset would otherwise be held back by the quiet before it.
        gain = np.where(excess > 20.0, np.maximum(gain, excess / (1.0 + excess)), gain)
        self._speech_power = (gain**2) * power
        return np.fft.irfft(spectrum * gain, n=self._frame_size).astype(np.float32)

    def _track_noise(self, power: np.ndarray) -> np.ndarray:
        if self._frames == 0:
            self._power = power
        else:
            self._power = _POWER_SMOOTHING * self._power + (1.0 - _POWER_SMOOTHING) * power
        self._block_min = np.minimum(self._block_min, self._power)
        minimum = np.minimum(self._block_min, self._minima.min(axis=0))
        self._frames += 1
        if self._frames % _BLOCK_FRAMES == 0:
            self._minima = np.roll(self._minima, 1, axis=0)
            self._minima[0] = self._block_min
            self._block_min = self._power.copy()
        return minimum * _MINIMUM_BIAS * min(1.0, self._frames / _LEARNING_FRAMES)
