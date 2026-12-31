import AudioToolbox
import AVFoundation
import CoreAudio
import Foundation

/// One duplex voice-processing unit carries the microphone and Flash's own speech. Because
/// Flash's speech leaves through the same unit, Apple's echo canceller removes it from the
/// microphone, and its noise suppressor removes steady room noise. Only the microphone is
/// captured. The Mac's other sound is never read here.
///
/// Speech is rendered by a small AVAudioEngine in realtime manual mode (player and tempo), pulled
/// from the unit's render callback. With the microphone off, the same renderer plays through a
/// plain output unit, so muting never closes the voice.
final class Audio {
    /// Capture runs at the device's own rate: voice processing refuses any other. The
    /// recognizer resamples.
    private var micRate: Double = 48000
    private static let outRate: Double = 48000

    private let renderer = AVAudioEngine()
    private let player = AVAudioPlayerNode()
    /// Faster or slower speech at the same pitch. Bypassed at normal speed.
    private let tempo = AVAudioUnitTimePitch()
    var speed: Float = 1 { didSet { tempo.rate = min(2, max(0.6, speed)); tempo.bypass = tempo.rate == 1 } }
    private let format = AVAudioFormat(standardFormatWithSampleRate: 24000, channels: 1)!
    private var render: AVAudioEngineManualRenderingBlock?

    /// Guards the unit, the counters and the state below. Never taken on the audio thread.
    private let lock = NSLock()
    /// The voice-processing duplex unit, or the plain speaker when the microphone is off.
    private var unit: AudioUnit?
    private var capturing = false
    private var wantMic = false
    /// True when the echo canceller runs.
    private(set) var cancelling = false
    private var ahead = 0
    /// Loudest sample rendered to the speaker since the last read. Diagnostics only.
    var loudest: Float = 0
    private var generation = 0
    private var recording: AVAudioFile?
    private var listeners: [(AudioObjectPropertySelector, AudioObjectPropertyListenerBlock)] = []
    private var rebuilding = false
    private var failures: [Double] = []
    private var retryPending = false
    private var watchdog: DispatchSourceTimer?
    private let control = DispatchQueue(label: "studio.flash.audio", qos: .userInteractive)
    /// Preallocated capture buffer for the input callback. 4096 frames covers any IO cycle.
    private let capture = UnsafeMutablePointer<Float>.allocate(capacity: 4096)

    init() {
        renderer.attach(player)
        renderer.attach(tempo)
        tempo.bypass = true
        let out = AVAudioFormat(standardFormatWithSampleRate: Self.outRate, channels: 1)!
        do {
            try renderer.enableManualRenderingMode(.realtime, format: out, maximumFrameCount: 4096)
            renderer.connect(player, to: tempo, format: format)
            renderer.connect(tempo, to: renderer.mainMixerNode, format: format)
            renderer.connect(renderer.mainMixerNode, to: renderer.outputNode, format: out)
            try renderer.start()
            render = renderer.manualRenderingBlock
        } catch {
            NSLog("Flash speech renderer: \(error)")
        }
        // Default devices change when headphones connect. Rebuild on the new pair.
        for selector in [kAudioHardwarePropertyDefaultInputDevice, kAudioHardwarePropertyDefaultOutputDevice] {
            var address = AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
            let block: AudioObjectPropertyListenerBlock = { [weak self] _, _ in self?.rebuild(reason: "device") }
            if AudioObjectAddPropertyListenerBlock(AudioObjectID(kAudioObjectSystemObject), &address, control, block) == noErr {
                listeners.append((selector, block))
            }
        }
    }

    // MARK: Microphone

    /// Opens or closes the microphone. Opening asks macOS once when it has not been asked.
    func mic(_ on: Bool) -> Any {
        lock.lock()
        wantMic = on
        if on, capturing, unit != nil { lock.unlock(); return ["echo": cancelling] }
        lock.unlock()
        if on {
            let permission = AVCaptureDevice.authorizationStatus(for: .audio)
            guard permission == .authorized else {
                if permission == .notDetermined {
                    AVCaptureDevice.requestAccess(for: .audio) { if $0 { flash_mic_allowed() } }
                    return ["waiting": true]
                }
                lock.lock(); wantMic = false; lock.unlock()
                return ["failure": "Allow microphone access in System Settings.", "permission": "microphone"]
            }
        }
        return control.sync { () -> Any in
            lock.lock(); defer { lock.unlock() }
            return open(capture: on)
        }
    }

    /// Builds the unit for the wanted state. Called with the lock held, on the control queue.
    private func open(capture on: Bool) -> Any {
        close()
        guard on else {
            // Speech still plays when the microphone is off.
            if let made = make(voice: false) { unit = made }
            return true
        }
        micRate = Self.inputRate()
        guard flash_input_open(Int32(micRate)) else { return ["failure": "Could not start the microphone queue."] }
        capturing = true
        if let made = make(voice: true) {
            unit = made
            let timer = DispatchSource.makeTimerSource(queue: control)
            timer.schedule(deadline: .now() + 2, repeating: 1, leeway: .milliseconds(100))
            timer.setEventHandler { [weak self] in
                if flash_input_stalled() { self?.rebuild(reason: "stalled") }
            }
            watchdog = timer
            timer.resume()
            cancelling = true
            return ["echo": true]
        }
        capturing = false
        flash_input_close()
        if let made = make(voice: false) { unit = made }
        return ["failure": "Voice processing failed. Microphone capture is off."]
    }

    private func close() {
        watchdog?.cancel()
        watchdog = nil
        if let unit {
            AudioUnitRemovePropertyListenerWithUserData(unit, kAudioOutputUnitProperty_IsRunning, Audio.running, Unmanaged.passUnretained(self).toOpaque())
            AudioOutputUnitStop(unit)
            AudioUnitUninitialize(unit)
            AudioComponentInstanceDispose(unit)
        }
        unit = nil
        // The IO thread has finished its last cycle, so the ring can go.
        if capturing { flash_input_close() }
        capturing = false
        cancelling = false
    }

    /// Makes a connected microphone of that kind the Mac's input and returns its name once macOS reports it.
    static func pick(_ kind: String) -> String? {
        func value<T>(_ id: AudioObjectID, _ selector: AudioObjectPropertySelector, _ start: T) -> T? {
            var address = AudioObjectPropertyAddress(mSelector: selector, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
            var out = start, size = UInt32(MemoryLayout<T>.size)
            return withUnsafeMutablePointer(to: &out) { AudioObjectGetPropertyData(id, &address, 0, nil, &size, $0) } == noErr ? out : nil
        }
        let system = AudioObjectID(kAudioObjectSystemObject)
        var all = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDevices, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        var size = UInt32(0)
        guard AudioObjectGetPropertyDataSize(system, &all, 0, nil, &size) == noErr else { return nil }
        var devices = [AudioObjectID](repeating: 0, count: Int(size) / MemoryLayout<AudioObjectID>.size)
        guard AudioObjectGetPropertyData(system, &all, 0, nil, &size, &devices) == noErr else { return nil }
        for device in devices {
            var streams = AudioObjectPropertyAddress(mSelector: kAudioDevicePropertyStreams, mScope: kAudioObjectPropertyScopeInput, mElement: kAudioObjectPropertyElementMain)
            var bytes = UInt32(0)
            guard AudioObjectGetPropertyDataSize(device, &streams, 0, nil, &bytes) == noErr, bytes > 0 else { continue }
            let transport = value(device, kAudioDevicePropertyTransportType, UInt32(0)) ?? 0
            let name = value(device, kAudioObjectPropertyName, "" as CFString) as String? ?? ""
            let worn = ["headset", "headphone", "airpods", "buds", "earphone"].contains { name.lowercased().contains($0) }
            let fits = kind == "built-in" ? transport == kAudioDeviceTransportTypeBuiltIn && !worn
                : worn || transport == kAudioDeviceTransportTypeBluetooth || transport == kAudioDeviceTransportTypeBluetoothLE
            guard fits else { continue }
            var wanted = device
            var input = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultInputDevice, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
            guard AudioObjectSetPropertyData(system, &input, 0, nil, UInt32(MemoryLayout<AudioObjectID>.size), &wanted) == noErr else { return nil }
            for _ in 0..<20 {
                if value(system, kAudioHardwarePropertyDefaultInputDevice, AudioObjectID(0)) == device { return name }
                usleep(20_000)
            }
            return nil
        }
        return nil
    }

    private static func inputRate() -> Double {
        var device = AudioObjectID(0), size = UInt32(MemoryLayout<AudioObjectID>.size)
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyDefaultInputDevice, mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        guard AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, 0, nil, &size, &device) == noErr else { return 48000 }
        var rate = Float64(0)
        size = UInt32(MemoryLayout<Float64>.size)
        address.mSelector = kAudioDevicePropertyNominalSampleRate
        guard AudioObjectGetPropertyData(device, &address, 0, nil, &size, &rate) == noErr, (8000...96000).contains(rate) else { return 48000 }
        return rate
    }

    private func make(voice: Bool) -> AudioUnit? {
        var description = AudioComponentDescription(
            componentType: kAudioUnitType_Output,
            componentSubType: voice ? kAudioUnitSubType_VoiceProcessingIO : kAudioUnitSubType_DefaultOutput,
            componentManufacturer: kAudioUnitManufacturer_Apple, componentFlags: 0, componentFlagsMask: 0)
        guard let component = AudioComponentFindNext(nil, &description) else { return nil }
        var made: AudioUnit?
        guard AudioComponentInstanceNew(component, &made) == noErr, let au = made else { return nil }
        var ok = true
        func set<T>(_ property: AudioUnitPropertyID, _ scope: AudioUnitScope, _ bus: AudioUnitElement, _ value: T, required: Bool = true) {
            guard ok else { return }
            let status = withUnsafeBytes(of: value) { bytes in
                AudioUnitSetProperty(au, property, scope, bus, bytes.baseAddress!, UInt32(bytes.count))
            }
            if required && status != noErr { ok = false }
        }
        if voice {
            set(kAudioOutputUnitProperty_EnableIO, kAudioUnitScope_Input, 1, UInt32(1))
            set(kAudioOutputUnitProperty_EnableIO, kAudioUnitScope_Output, 0, UInt32(1))
            set(kAudioUnitProperty_StreamFormat, kAudioUnitScope_Output, 1, Self.mono(micRate))
        }
        if voice {
            set(kAUVoiceIOProperty_BypassVoiceProcessing, kAudioUnitScope_Global, 0, UInt32(0))
            // Optional controls must never erase a failed format or routing request.
            set(kAUVoiceIOProperty_OtherAudioDuckingConfiguration, kAudioUnitScope_Global, 0,
                AUVoiceIOOtherAudioDuckingConfiguration(mEnableAdvancedDucking: false, mDuckingLevel: .min), required: false)
            set(kAUVoiceIOProperty_VoiceProcessingEnableAGC, kAudioUnitScope_Global, 0, UInt32(1), required: false)
        }
        let me = Unmanaged.passUnretained(self).toOpaque()
        set(kAudioUnitProperty_StreamFormat, kAudioUnitScope_Input, 0, Self.mono(Self.outRate))
        set(kAudioUnitProperty_SetRenderCallback, kAudioUnitScope_Input, 0, AURenderCallbackStruct(inputProc: { ref, _, _, _, frames, data in
            Unmanaged<Audio>.fromOpaque(ref).takeUnretainedValue().speak(frames, data)
        }, inputProcRefCon: me))
        if voice {
            set(kAudioOutputUnitProperty_SetInputCallback, kAudioUnitScope_Global, 0, AURenderCallbackStruct(inputProc: { ref, flags, time, _, frames, _ in
                Unmanaged<Audio>.fromOpaque(ref).takeUnretainedValue().hear(flags, time, frames)
            }, inputProcRefCon: me))
        }
        if ok { ok = AudioUnitInitialize(au) == noErr }
        if ok && voice {
            var bypass = UInt32(1), size = UInt32(MemoryLayout<UInt32>.size)
            ok = AudioUnitGetProperty(au, kAUVoiceIOProperty_BypassVoiceProcessing,
                                      kAudioUnitScope_Global, 0, &bypass, &size) == noErr && bypass == 0
        }
        if ok, AudioOutputUnitStart(au) == noErr {
            watch(au)
            return au
        }
        AudioUnitUninitialize(au)
        AudioComponentInstanceDispose(au)
        return nil
    }

    private static func mono(_ rate: Double) -> AudioStreamBasicDescription {
        AudioStreamBasicDescription(mSampleRate: rate, mFormatID: kAudioFormatLinearPCM,
                                    mFormatFlags: kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked | kAudioFormatFlagIsNonInterleaved,
                                    mBytesPerPacket: 4, mFramesPerPacket: 1, mBytesPerFrame: 4, mChannelsPerFrame: 1,
                                    mBitsPerChannel: 32, mReserved: 0)
    }

    /// macOS can stop a unit on its own, for example when a device goes away. Bring it back.
    private func watch(_ au: AudioUnit) {
        // Never query the unit inside its own listener: it holds the unit's lock.
        AudioUnitAddPropertyListener(au, kAudioOutputUnitProperty_IsRunning, Audio.running, Unmanaged.passUnretained(self).toOpaque())
    }

    private static let running: AudioUnitPropertyListenerProc = { ref, _, _, _, _ in
        Unmanaged<Audio>.fromOpaque(ref).takeUnretainedValue().rebuild(reason: "stopped")
    }

    /// Reopens the wanted state after a device change or an unexpected stop. Debounced, and
    /// never during a deliberate close.
    private func retry(after delay: Double) {
        guard !retryPending else { return }
        retryPending = true
        control.asyncAfter(deadline: .now() + delay) { [weak self] in
            self?.retryPending = false
            self?.rebuild(reason: "retry")
        }
    }

    private func rebuild(reason: String) {
        control.asyncAfter(deadline: .now() + 0.15) { [weak self] in
            guard let self else { return }
            self.lock.lock()
            defer { self.lock.unlock() }
            guard !self.rebuilding else { return }
            if reason == "stalled", !self.wantMic || !self.capturing || !flash_input_stalled() { return }
            if reason == "retry", !self.wantMic || self.capturing { return }
            if reason == "stopped", let unit = self.unit {
                var running = UInt32(0), size = UInt32(4)
                AudioUnitGetProperty(unit, kAudioOutputUnitProperty_IsRunning, kAudioUnitScope_Global, 0, &running, &size)
                if running != 0 { return }
            }
            let now = ProcessInfo.processInfo.systemUptime
            self.failures.removeAll { now - $0 >= 10 }
            // A device that keeps failing gets a calmer retry, never a dead microphone.
            if self.failures.count >= 6 {
                self.retry(after: 1)
                return
            }
            self.failures.append(now)
            self.rebuilding = true
            let wanted = self.wantMic
            let result = self.open(capture: wanted)
            self.rebuilding = false
            if wanted { flash_mic_rebuilt(self.capturing, self.cancelling) }
            if wanted, result is [String: Any], (result as? [String: Any])?["failure"] != nil {
                self.retry(after: 1)
            }
        }
    }

    // MARK: Realtime callbacks

    private func hear(_ flags: UnsafeMutablePointer<AudioUnitRenderActionFlags>, _ time: UnsafePointer<AudioTimeStamp>, _ frames: UInt32) -> OSStatus {
        guard let unit = unit, frames <= 4096 else {
            flash_input_push(capture, 1, 0)
            return noErr
        }
        var list = AudioBufferList(mNumberBuffers: 1, mBuffers: AudioBuffer(mNumberChannels: 1, mDataByteSize: frames * 4, mData: capture))
        let status = AudioUnitRender(unit, flags, time, 1, frames, &list)
        if status == noErr { flash_input_push(capture, frames, 1) }
        else { flash_input_push(capture, 1, 0) }
        return status
    }

    private func speak(_ frames: UInt32, _ data: UnsafeMutablePointer<AudioBufferList>?) -> OSStatus {
        guard let data else { return noErr }
        let buffers = UnsafeMutableAudioBufferListPointer(data)
        var error = noErr
        // Leave the playhead in place until recognition confirms an interruption
        // or the short acoustic hold expires. Room noise cannot discard a word.
        if !flash_holding(), let render, render(frames, data, &error) == .success {
            // Peak of what actually left for the speaker, for tests and diagnostics.
            if let samples = buffers.first?.mData?.assumingMemoryBound(to: Float.self) {
                for i in 0..<Int(frames) where abs(samples[i]) > loudest { loudest = abs(samples[i]) }
            }
            return noErr
        }
        for buffer in buffers { if let bytes = buffer.mData { memset(bytes, 0, Int(buffer.mDataByteSize)) } }
        return noErr
    }

    // MARK: Speech

    func silence() {
        lock.lock()
        generation += 1
        ahead = 0
        flash_playback(0)
        lock.unlock()
        player.stop()
    }
    /// Queues speech from any thread, all of it. Returns the seconds still to play, or -1.
    func play(_ ptr: UnsafePointer<Float>, _ count: Int) -> Double {
        guard render != nil else { return -1 }
        lock.lock()
        let missing = unit == nil
        lock.unlock()
        if missing {
            // First speech before the microphone opened, or after a failure. Never wait on the
            // control queue while holding the lock: it takes the lock itself.
            control.sync { lock.lock(); _ = open(capture: wantMic); lock.unlock() }
        }
        lock.lock()
        defer { lock.unlock() }
        if unit == nil { return -1 }
        if count > 0 {
            guard let buffer = AVAudioPCMBuffer(pcmFormat: format, frameCapacity: AVAudioFrameCount(count)),
                  let channel = buffer.floatChannelData?[0] else { return -1 }
            channel.update(from: ptr, count: count)
            buffer.frameLength = AVAudioFrameCount(count)
            let token = generation
            ahead += count
            player.scheduleBuffer(buffer, completionCallbackType: .dataConsumed) { [weak self] _ in
                guard let self else { return }
                // Never wait for the device lock on a player callback. Teardown
                // can already hold it while waiting for audio I/O to stop.
                self.control.async {
                    self.lock.lock()
                    if token == self.generation { self.ahead -= count }
                    self.lock.unlock()
                }
            }
            if !player.isPlaying { player.play() }
        }
        let seconds = Double(ahead) / 24000 / Double(tempo.bypass ? 1 : tempo.rate)
        flash_playback(seconds)
        return seconds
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
