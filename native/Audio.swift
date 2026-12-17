import AVFoundation
import Foundation

/// One microphone and one speaker, each on its own plain engine. The microphone opens once and
/// stays open until the person mutes it. No echo canceller: macOS stops that engine by itself
/// within a fraction of a second of reopening. The recognizer ignores Flash's own voice instead.
final class Audio {
    private var microphone: AVAudioEngine?
    private var watch: NSObjectProtocol?
    private var retry: Timer?
    private let speaker = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    /// Faster or slower speech at the same pitch. Bypassed at normal speed.
    private let tempo = AVAudioUnitTimePitch()
    var speed: Float = 1 { didSet { tempo.rate = min(2, max(0.6, speed)); tempo.bypass = tempo.rate == 1 } }
    private let format = AVAudioFormat(standardFormatWithSampleRate: 24000, channels: 1)!
    /// Playback never touches the main thread. This guards the counters below.
    private let lock = NSLock()
    /// Samples handed to the player that it has not yet taken.
    private var ahead = 0
    private var generation = 0
    private var recording: AVAudioFile?

    init() {
        speaker.attach(player)
        speaker.attach(tempo)
        tempo.bypass = true
        speaker.connect(player, to: tempo, format: format)
        speaker.connect(tempo, to: speaker.mainMixerNode, format: format)
    }

    func mic(_ on: Bool) -> Any {
        if on, microphone?.isRunning == true { return true }
        if let watch { NotificationCenter.default.removeObserver(watch) }
        watch = nil
        retry?.invalidate()
        retry = nil
        flash_input_close()
        microphone?.stop()
        microphone = nil
        guard on else { return true }
        let permission = AVCaptureDevice.authorizationStatus(for: .audio)
        guard permission == .authorized else {
            if permission == .notDetermined {
                AVCaptureDevice.requestAccess(for: .audio) { if $0 { flash_mic_allowed() } }
                return ["waiting": true]
            }
            return ["failure": "Allow microphone access in System Settings."]
        }
        let engine = AVAudioEngine(), hardware = engine.inputNode.outputFormat(forBus: 0)
        guard hardware.commonFormat == .pcmFormatFloat32, hardware.channelCount > 0,
              (8000...96000).contains(hardware.sampleRate),
              let sink = flash_input_create(Int32(hardware.sampleRate)) else {
            return ["failure": "No supported microphone format available."]
        }
        engine.attach(sink)
        engine.connect(engine.inputNode, to: sink, format: hardware)
        engine.prepare()
        do { try engine.start() } catch {
            flash_input_close()
            return ["failure": error.localizedDescription]
        }
        microphone = engine
        // macOS stops the engine when the input device changes. Open the new one.
        watch = NotificationCenter.default.addObserver(forName: .AVAudioEngineConfigurationChange, object: engine, queue: .main) { [weak self] _ in
            if self?.microphone?.isRunning == false { self?.reopen() }
        }
        return true
    }
    /// The person never asked for silence, so keep trying until a device answers.
    private func reopen() {
        var none: Float = 0
        flash_sample(&none, 0, 48000)
        guard mic(true) is [String: Any] else { return }
        let waiting = Timer.scheduledTimer(withTimeInterval: 1, repeats: false) { [weak self] _ in self?.reopen() }
        retry = waiting
    }

    func silence() {
        lock.lock()
        generation += 1
        ahead = 0
        lock.unlock()
        player.stop()
    }
    /// Queues speech from any thread, all of it: the player keeps the whole reply, so a busy
    /// moment elsewhere can never starve it. Returns the seconds still to play, or -1.
    func play(_ ptr: UnsafePointer<Float>, _ count: Int) -> Double {
        lock.lock()
        defer { lock.unlock() }
        if !speaker.isRunning {
            player.stop()
            ahead = 0
            do { try speaker.start() } catch { return -1 }
        }
        if count > 0 {
            guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(count)),
                  let channel = buffer.floatChannelData?[0] else { return -1 }
            channel.update(from: ptr, count: count)
            buffer.frameLength = AVAudioFrameCount(count)
            let token = generation
            ahead += count
            player.scheduleBuffer(buffer, completionCallbackType: .dataConsumed) { [weak self] _ in
                guard let self else { return }
                self.lock.lock()
                if token == self.generation { self.ahead -= count }
                self.lock.unlock()
            }
            if !player.isPlaying { player.play() }
        }
        return Double(ahead) / 24000 / Double(tempo.bypass ? 1 : tempo.rate)
    }
    /// Test builds keep exactly what was played, to listen to and transcribe afterwards.
    func record(_ path: String) -> Any {
        lock.lock()
        defer { lock.unlock() }
        player.removeTap(onBus: 0)
        recording = nil
        guard !path.isEmpty else { return true }
        do { recording = try AVAudioFile(forWriting: URL(fileURLWithPath: path), settings: format.settings) } catch { return ["failure": error.localizedDescription] }
        player.installTap(onBus: 0, bufferSize: 2400, format: format) { [weak self] buffer, _ in try? self?.recording?.write(from: buffer) }
        return true
    }
}
