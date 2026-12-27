import AVFoundation
import XCTest

@testable import Runner

class RunnerTests: XCTestCase {

  /// 20 ms of sound every 20 ms, as they come from the computer.
  func testPlaysAtTheRightPace() throws {
    try AVAudioSession.sharedInstance().setCategory(.playback)
    try AVAudioSession.sharedInstance().setActive(true)
    let player = try SpeakerPlayer(sampleRate: 48000)
    defer { player.stop() }
    let frame = Data(count: 960 * 4)

    var played = 0
    var sent = 0
    let start = Date()
    while Date().timeIntervalSince(start) < 4 {
      while Double(sent) * 0.02 < Date().timeIntervalSince(start) + 0.1 {
        played = player.write(frame)
        sent += 1
      }
      Thread.sleep(forTimeInterval: 0.005)
    }
    XCTAssertGreaterThan(played, 48000 * 3)
    XCTAssertLessThanOrEqual(played, sent * 960)

    // Whatever was waiting is played, and nothing more is counted.
    Thread.sleep(forTimeInterval: 1)
    XCTAssertEqual(player.write(Data()), sent * 960)
  }
}
