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
        // One request is one card, named by what the person said and never by a number.
        model.event(["kind":"begin","id":7,"value":["goal":"open chrome and scroll"]])
        precondition(model.cards.count==1 && model.cards[0].title=="open chrome and scroll")
        model.event(["kind":"title","id":7,"value":"open chrome and scroll down"])
        model.event(["kind":"status","id":7,"value":"Opening Google Chrome"])
        precondition(model.cards[0].title=="open chrome and scroll down" && model.doing=="Opening Google Chrome")
        model.event(["kind":"begin","id":8,"value":["goal":"talking to somebody else"]])
        model.event(["kind":"drop","id":8,"value":""])
        precondition(model.cards.count==1)
        model.event(["kind":"begin","id":9,"value":["goal":"Already finished"]])
        model.event(["kind":"end","id":9,"value":"Done"])
        precondition(model.visible.isEmpty)
        model.showTaskDeck = true
        precondition(model.visible.contains { $0.id == 9 })
        for id in 1...4 {
            model.event(["kind":"begin","id":id,"value":["goal":"Old \(id)"]])
        }
        precondition(!model.cards.contains { $0.id == 9 } && model.running == 5)
        model.showTaskDeck = false
        draw()
        precondition(model.regions.count == 1 && model.visible.isEmpty && model.doing == "Working")
        model.event(["kind":"review","id":7,"value":["grant":11,"preview":"Confirm?"]])
        draw()
        precondition(model.visible.map(\.id) == [7] && button("Yes") != nil)
        model.event(["kind":"dismiss","id":7,"value":11])
        model.showTaskDeck = true
        for id in 1...4 {
            model.event(["kind":"delta","id":id,"value":"Answer \(id)"])
            model.event(["kind":"end","id":id,"value":"Done"])
        }
        draw()
        // Work in progress stays. Only the newest finished cards join it, three in all.
        precondition(Set(model.visible.map(\.id))==[4,3,7] && model.regions.count==4)
        let first = model.regions["card4"]!, second = model.regions["card3"]!
        precondition(first.maxY < second.minY)
        let cancel = button("Stop this")!
        precondition(cancel.sendAction(cancel.action,to:cancel.target))
        precondition(canceled==7)
        model.event(["kind":"review","id":7,"value":["grant":31,"preview":"Should I press Send in Mail?"]])
        draw()
        precondition(model.visible[0].id==7 && model.doing=="Needs you")
        let approve = button("Yes")!
        precondition(approve.sendAction(approve.action,to:approve.target))
        precondition(decision?.0==31 && decision?.1==1)
        model.event(["kind":"dismiss","id":7,"value":31])
        model.below = false
        draw()
        precondition(button("Yes")==nil && model.regions["card4"]!.maxY < model.regions["pill"]!.minY)
        print("PASS custom blur, live line, one card per request, three at most, stop, question, dismissal and reversed stack")
    }
}
