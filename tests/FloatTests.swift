import AppKit

typealias Object = [String:Any]
private var decision: (Int64,Int32)?
private var canceled: Int64?
func flash_answer(_ grant:Int64,_ yes:Int32) {decision=(grant,yes)}
func flash_cancel(_ task:Int64) {canceled=task}
func flash_stop() {fatalError("Unexpected global stop")}
func flash_toggle() {fatalError("Unexpected mic event")}
func flash_open() {fatalError("Unexpected settings event")}

@main struct FloatTests {
    static func main() {
        for w in 1...29 {
            for h in 1...13 {
                for radius in [0,1,3,35] {
                    var field = [UInt8](repeating:135,count:w*h)
                    GlassLight.soften(&field,width:w,height:h,radius:radius)
                    precondition(field.allSatisfy { $0 == 135 })
                }
            }
        }
        var impulse = [UInt8](repeating:0,count:15*15)
        impulse[112] = 255
        GlassLight.soften(&impulse,width:15,height:15,radius:2)
        precondition(impulse == Array(impulse.reversed()) && impulse[112] > impulse[110] && impulse[110] > 0)
        var line = Line()
        for n in 1...100 {
            let words = (1...n).map(String.init)
            line.set(words.joined(separator:" "), keep:24)
            precondition(line.words.map(\.text) == Array(words.suffix(24)))
        }
        _ = NSApplication.shared
        let model = FloatModel()
        model.motion = false
        let view = FloatView(model:model)
        let ctx = CGContext(data:nil,width:444,height:860,bitsPerComponent:8,bytesPerRow:0,space:CGColorSpaceCreateDeviceRGB(),bitmapInfo:CGImageAlphaInfo.premultipliedLast.rawValue)!
        NSGraphicsContext.current = NSGraphicsContext(cgContext:ctx,flipped:true)
        func draw(){view.draw(view.bounds)}
        func button(_ name:String)->NSButton? {
            view.subviews.compactMap { $0 as? NSButton }.first { $0.accessibilityLabel()==name }
        }
        draw()
        precondition(model.regions.count==1 && model.regions["pill"]!.width==68)
        model.event(["kind":"mic","value":true])
        model.event(["kind":"level","value":0.75])
        model.event(["kind":"partial","value":line.text])
        precondition(model.level==0.75)
        draw()
        precondition(model.regions["pill"]!.height==68 && model.regions["pill"]!.width<=384)
        for id in 1...6 {
            model.event(["kind":"begin","id":id,"value":["goal":"Job \(id)"]])
        }
        draw()
        precondition(model.regions.count==7)
        let first = model.regions["card6"]!, second = model.regions["card5"]!
        precondition(first.maxY < second.minY)
        let cancel = button("Stop task 5")!
        precondition(cancel.sendAction(cancel.action,to:cancel.target))
        precondition(canceled==5)
        model.event(["kind":"review","id":2,"value":["grant":31,"preview":"Change setting"]])
        draw()
        let approve = button("Approve")!
        precondition(approve.sendAction(approve.action,to:approve.target))
        precondition(decision?.0==31 && decision?.1==1)
        model.event(["kind":"dismiss","id":2,"value":31])
        model.below = false
        draw()
        precondition(button("Approve")==nil && model.regions["card6"]!.maxY < model.regions["pill"]!.minY)
        print("PASS custom blur, live line, six cards, gap, stop, approval identity, dismissal and reversed stack")
    }
}
