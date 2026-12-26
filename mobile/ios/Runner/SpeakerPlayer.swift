import AVFoundation

/// Plays the computer's sound, on whatever the phone is using: its speaker or
/// headphones. How much sound to keep waiting is decided in Dart, by
/// PlayoutPacer, from the position each `write` returns.
final class SpeakerPlayer {
  /// Shared with the audio thread, which must never find the player gone.
  private final class Waiting {
    private let lock = NSLock()
    private var samples: [Float] = []
    private var next = 0
    private var played = 0

    /// Left and right taking turns. Returns the samples per channel played.
    func add(_ pcm: Data) -> Int {
      let more = pcm.withUnsafeBytes { bytes in
        stride(from: 0, to: bytes.count - 1, by: 2).map {
          Float(Int16(littleEndian: bytes.loadUnaligned(fromByteOffset: $0, as: Int16.self))) / 32768
        }
      }
      lock.lock()
      defer { lock.unlock() }
      samples.removeFirst(next)
      next = 0
      samples += more
      return played
    }

    func fill(_ out: UnsafeMutableAudioBufferListPointer, frames: Int) {
      lock.lock()
      defer { lock.unlock() }
      let ready = min(frames, (samples.count - next) / 2)
      for (channel, buffer) in out.enumerated() {
        guard let data = buffer.mData?.assumingMemoryBound(to: Float.self) else { continue }
        for frame in 0..<frames {
          data[frame] = frame < ready ? samples[next + frame * 2 + min(channel, 1)] : 0
        }
      }
      next += ready * 2
      played += ready
    }
  }

  /// The least sound, in ms, that has to be waiting to play without gaps.
  let floorMs = 40

  private let engine = AVAudioEngine()
  private let waiting = Waiting()
  private var lastStart = Date()

  init(sampleRate: Double) throws {
    guard let format = AVAudioFormat(standardFormatWithSampleRate: sampleRate, channels: 2) else {
      throw NSError(domain: "OpenMic", code: 1)
    }
    let waiting = self.waiting
    let source = AVAudioSourceNode(format: format) { _, _, frames, out in
      waiting.fill(UnsafeMutableAudioBufferListPointer(out), frames: Int(frames))
      return noErr
    }
    engine.attach(source)
    engine.connect(source, to: engine.mainMixerNode, format: format)
    try engine.start()
  }

  /// Never waits. Returns the samples per channel played so far.
  func write(_ pcm: Data) -> Int {
    // iOS stops it when headphones change, or for a call.
    if !engine.isRunning, Date().timeIntervalSince(lastStart) > 0.5 {
      lastStart = Date()
      try? engine.start()
    }
    return waiting.add(pcm)
  }

  func stop() {
    engine.stop()
  }
}
