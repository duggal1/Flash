import AudioToolbox
import CoreAudio
import Foundation

/// Everything the Mac plays except Flash itself: videos, music, calls. Heard straight from the
/// system, so Flash can tell the Mac's sound apart from the person, and can write it down.
/// Nothing is recorded or kept here: each block goes to the recogniser and is gone.
final class Room {
    private var tap = AudioObjectID(kAudioObjectUnknown)
    private var device = AudioObjectID(kAudioObjectUnknown)
    private var proc: AudioDeviceIOProcID?
    private let queue = DispatchQueue(label: "studio.flash.room", qos: .userInitiated)
    private var mono = [Float](repeating: 0, count: 16384)

    func start() -> Any {
        guard tap == AudioObjectID(kAudioObjectUnknown) else { return true }
        guard #available(macOS 14.2, *) else { return ["failure": "Hearing the Mac's own sound needs macOS 14.2 or later."] }
        var address = AudioObjectPropertyAddress(mSelector: kAudioHardwarePropertyTranslatePIDToProcessObject,
                                                 mScope: kAudioObjectPropertyScopeGlobal, mElement: kAudioObjectPropertyElementMain)
        var pid = getpid(), own = AudioObjectID(kAudioObjectUnknown)
        var size = UInt32(MemoryLayout<AudioObjectID>.size)
        AudioObjectGetPropertyData(AudioObjectID(kAudioObjectSystemObject), &address, UInt32(MemoryLayout<pid_t>.size), &pid, &size, &own)
        let description = CATapDescription(monoGlobalTapButExcludeProcesses: own == AudioObjectID(kAudioObjectUnknown) ? [] : [own])
        description.uuid = UUID()
        description.isPrivate = true
        description.muteBehavior = .unmuted
        var made = AudioObjectID(kAudioObjectUnknown)
        guard AudioHardwareCreateProcessTap(description, &made) == noErr else { return ["failure": "macOS would not share the Mac's sound."] }
        tap = made
        let aggregate: [String: Any] = [
            kAudioAggregateDeviceNameKey: "Flash hears the Mac",
            kAudioAggregateDeviceUIDKey: UUID().uuidString,
            kAudioAggregateDeviceIsPrivateKey: true,
            kAudioAggregateDeviceIsStackedKey: false,
            kAudioAggregateDeviceTapAutoStartKey: true,
            kAudioAggregateDeviceTapListKey: [[kAudioSubTapUIDKey: description.uuid.uuidString, kAudioSubTapDriftCompensationKey: true]],
        ]
        var joined = AudioObjectID(kAudioObjectUnknown)
        guard AudioHardwareCreateAggregateDevice(aggregate as CFDictionary, &joined) == noErr else {
            stop()
            return ["failure": "macOS would not share the Mac's sound."]
        }
        device = joined
        var format = AudioStreamBasicDescription()
        address.mSelector = kAudioTapPropertyFormat
        size = UInt32(MemoryLayout<AudioStreamBasicDescription>.size)
        AudioObjectGetPropertyData(tap, &address, 0, nil, &size, &format)
        let rate = Int32(format.mSampleRate > 0 ? format.mSampleRate : 48000)
        let status = AudioDeviceCreateIOProcIDWithBlock(&proc, device, queue) { [weak self] _, input, _, _, _ in
            guard let self else { return }
            for buffer in UnsafeMutableAudioBufferListPointer(UnsafeMutablePointer(mutating: input)) {
                guard let data = buffer.mData else { continue }
                let channels = max(1, Int(buffer.mNumberChannels))
                let frames = min(Int(buffer.mDataByteSize) / (4 * channels), self.mono.count)
                let samples = data.assumingMemoryBound(to: Float.self)
                if channels == 1 {
                    flash_sound(samples, frames, rate)
                } else {
                    for i in 0..<frames {
                        var sum: Float = 0
                        for c in 0..<channels { sum += samples[i * channels + c] }
                        self.mono[i] = sum / Float(channels)
                    }
                    self.mono.withUnsafeBufferPointer { flash_sound($0.baseAddress, frames, rate) }
                }
                break
            }
        }
        guard status == noErr, let proc, AudioDeviceStart(device, proc) == noErr else {
            stop()
            return ["failure": "macOS would not share the Mac's sound."]
        }
        return true
    }

    func stop() {
        if let proc {
            AudioDeviceStop(device, proc)
            AudioDeviceDestroyIOProcID(device, proc)
        }
        proc = nil
        if device != AudioObjectID(kAudioObjectUnknown) { AudioHardwareDestroyAggregateDevice(device) }
        device = AudioObjectID(kAudioObjectUnknown)
        if tap != AudioObjectID(kAudioObjectUnknown), #available(macOS 14.2, *) { AudioHardwareDestroyProcessTap(tap) }
        tap = AudioObjectID(kAudioObjectUnknown)
    }
}
