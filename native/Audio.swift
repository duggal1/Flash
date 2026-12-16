import AVFoundation
import Foundation

/// One duplex graph per input route. Playback remains in the same graph as
/// capture so system voice processing has the correct echo reference.
final class Audio {
    private var engine = AVAudioEngine()
    private var player = AVAudioPlayerNode()
    private let format = AVAudioFormat(standardFormatWithSampleRate: 16000, channels: 1)!
    private var input: AVAudioSinkNode?
    private var listening: Bool { input != nil }
    private var queued = 0
    private var generation = 0

    init() { attachPlayer() }

    private func attachPlayer() {
        engine.attach(player)
        engine.connect(player, to: engine.mainMixerNode, format: format)
    }

    private func closeCapture() {
        flash_input_close()
        if let input {
            engine.disconnectNodeInput(input)
            engine.detach(input)
            self.input = nil
        }
        if queued == 0 { engine.stop() }
    }

    func mic(_ on: Bool) -> Any {
        closeCapture()
        guard on else { return true }
        let permission = AVCaptureDevice.authorizationStatus(for: .audio)
        guard permission == .authorized else {
            if permission == .notDetermined {
                AVCaptureDevice.requestAccess(for: .audio) { allowed in
                    if allowed { flash_mic_allowed() }
                }
            }
            return ["failure": "Allow microphone access in System Settings."]
        }
        // A stopped graph may still advertise the previous Bluetooth format.
        silence()
        engine = AVAudioEngine()
        player = AVAudioPlayerNode()
        attachPlayer()
        let source = engine.inputNode
        do { try source.setVoiceProcessingEnabled(true) }
        catch { NSLog("Flash voice processing unavailable: %@", error.localizedDescription) }
        let hardware = source.outputFormat(forBus: 0)
        guard hardware.commonFormat == .pcmFormatFloat32, hardware.channelCount > 0,
              (8000...96000).contains(hardware.sampleRate),
              let sink = flash_input_create(Int32(hardware.sampleRate)) else {
            return ["failure": "No supported microphone format available."]
        }
        input = sink
        engine.attach(sink)
        engine.connect(source, to: sink, format: hardware)
        engine.prepare()
        do {
            try engine.start()
            return true
        } catch {
            closeCapture()
            return ["failure": error.localizedDescription]
        }
    }

    func silence(){
        generation += 1
        player.stop()
        queued = 0
        if !listening { engine.stop() }
    }
    func play(_ ptr:UnsafePointer<Float>,_ count:Int)->Bool{
        if !engine.isRunning && queued>0 { silence() }
        guard queued<3,let buffer = AVAudioPCMBuffer(pcmFormat:format,frameCapacity:AVAudioFrameCount(count)),
              let channel = buffer.floatChannelData?[0] else{return false}
        channel.update(from:ptr,count:count)
        buffer.frameLength = AVAudioFrameCount(count)
        if !engine.isRunning{do{try engine.start()}catch{return false}}
        let token = generation
        queued += 1
        player.scheduleBuffer(buffer,completionCallbackType:.dataPlayedBack){[weak self] _ in
            DispatchQueue.main.async{
                guard let self = self,token==self.generation else{return}
                self.queued -= 1
                if self.queued==0 && !self.listening{self.player.stop();self.engine.stop()}
            }
        }
        if !player.isPlaying{player.play()}
        return true
    }
}
