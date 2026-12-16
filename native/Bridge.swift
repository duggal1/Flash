import AppKit
import ApplicationServices
import AVFoundation
import Foundation

typealias Object = [String:Any]
func mainThread<T>(_ f:()->T)->T {
    if Thread.isMainThread{return f()}
    return DispatchQueue.main.sync(execute:f)
}
private func error(_ message:String)->Object { ["failure":message] }
private func attr(_ e:AXUIElement,_ key:String)->CFTypeRef?{
    var value:CFTypeRef?
    guard AXUIElementCopyAttributeValue(e,key as CFString,&value) == .success else{return nil}
    return value
}
private func element(_ e:AXUIElement,_ key:String)->AXUIElement?{
    guard let v = attr(e,key),CFGetTypeID(v)==AXUIElementGetTypeID() else{return nil}
    return (v as! AXUIElement)
}
private func text(_ e:AXUIElement,_ k:String)->String {attr(e,k) as? String ?? ""}
private func bounds(_ e:AXUIElement)->CGRect?{
    var p = CGPoint.zero, s = CGSize.zero
    guard let a = attr(e,"AXPosition"),let b = attr(e,"AXSize"),
          CFGetTypeID(a)==AXValueGetTypeID(),CFGetTypeID(b)==AXValueGetTypeID(),
          AXValueGetValue(a as! AXValue,.cgPoint,&p),AXValueGetValue(b as! AXValue,.cgSize,&s),
          s.width>0,s.height>0 else{return nil}
    return CGRect(origin:p,size:s)
}
private func safe(_ e:AXUIElement)->Bool{
    !text(e,"AXSubrole").contains("Secure") && attr(e,"AXProtectedContent") as? Bool != true &&
    attr(e,"AXEnabled") as? Bool != false && attr(e,"AXHidden") as? Bool != true
}
private func label(_ e:AXUIElement)->String{
    for k in ["AXTitle","AXDescription","AXPlaceholderValue"] {
        let s = text(e,k)
        if !s.isEmpty{return String(s.prefix(96))}
    }
    return ""
}
private struct Node{
    let e:AXUIElement
    let role:String
    let name:String
    let rect:CGRect
    let original:String?
}
private struct Snapshot{
    let app:NSRunningApplication
    let window:AXUIElement
    let title:String
    let nodes:[Node]
    let generation:Int
    let time:TimeInterval
}


// Pure URL construction is also used by the headless acceptance harness.
private func destination(_ kind:String,_ value:String)->URL? {
        let sites = ["wikipedia":"https://www.wikipedia.org/","chatgpt":"https://chatgpt.com/","google docs":"https://docs.google.com/","google drive":"https://drive.google.com/","youtube":"https://www.youtube.com/","github":"https://github.com/","git hub":"https://github.com/","gmail":"https://mail.google.com/mail/u/0/#inbox","google":"https://www.google.com/","x":"https://x.com/","twitter":"https://x.com/","x messages":"https://x.com/messages","twitter messages":"https://x.com/messages"]
        let bases = ["chrome":"https://www.google.com/search","youtube":"https://www.youtube.com/results","github":"https://github.com/search","google":"https://www.google.com/search","gmail":"https://mail.google.com/mail/u/0/"]
        guard let address = kind=="web" ? sites[value] : bases[kind],
              var parts = URLComponents(string:address),value.count<=1024 else{return nil}
        if kind=="gmail"{parts.fragment = "search/"+value}
        else if kind != "web" {parts.queryItems = [URLQueryItem(name:kind=="youtube" ? "search_query" : "q",value:value)]}
        return parts.url
}

private final class Desktop:NSObject{
    static let shared = Desktop()
    let audio = Audio()
    private let beacon = Beacon()
    private let numbers = NumberHints()
    private let pill = Capsule()
    private let helper = AccessHelper()
    private var previous:NSRunningApplication?
    private var scenes = [String:Snapshot]()
    private var generation = 0
    private var monitor:Any?
    private var shortcut:Any?
    override init(){
        super.init()
        let workspace = NSWorkspace.shared
        previous = workspace.frontmostApplication
        workspace.notificationCenter.addObserver(self,selector:#selector(changed(_:)),name:NSWorkspace.didActivateApplicationNotification,object:nil)
        monitor = NSEvent.addGlobalMonitorForEvents(matching:[.leftMouseDown,.rightMouseDown,.keyDown,.scrollWheel]){[weak self] event in
            self?.generation += 1
            self?.beacon.hide();self?.numbers.clear()
            if event.type == .keyDown {
                if event.keyCode==53{flash_stop()}
                if event.keyCode==3 && event.modifierFlags.intersection(.deviceIndependentFlagsMask)==[.command,.option]{flash_open()}
            }
        }
    }
    @objc func changed(_ n:Notification){
        if let app = n.userInfo?[NSWorkspace.applicationUserInfoKey] as? NSRunningApplication,
           app.processIdentifier != getpid(), app.activationPolicy == .regular{
            previous = app
            generation += 1
            beacon.hide();numbers.clear()
        }
    }
    private func scene(_ name:String)->Any {
        guard AXIsProcessTrusted() else{return error("Enable Accessibility for desktop guidance.")}
        let front = NSWorkspace.shared.frontmostApplication
        let matches = NSWorkspace.shared.runningApplications.filter {
            guard $0.activationPolicy == .regular else { return false }
            if ["chrome", "google chrome"].contains(name.lowercased()) {
                return $0.bundleIdentifier == "com.google.Chrome"
            }
            return $0.localizedName?.caseInsensitiveCompare(name) == .orderedSame
        }
        if !name.isEmpty && matches.count != 1 {return error("Open a unique window of "+name+" first.")}
        let target = name.isEmpty ? (front?.processIdentifier == getpid() ? previous : front) : matches.first
        guard let app = target,
              app.processIdentifier != getpid(),!app.isTerminated else{return error("Switch to a destination window, then return to Flash.")}
        let root = AXUIElementCreateApplication(app.processIdentifier)
        AXUIElementSetMessagingTimeout(root,0.12)
        guard let window = element(root,"AXFocusedWindow"),let frame = bounds(window) else{return error("No accessible external window.")}
        let start = ProcessInfo.processInfo.systemUptime
        var queue = [window],nodes = [Node](),i = 0, clipped = false
        let roles:Set<String> = ["AXStaticText","AXHeading","AXButton","AXLink","AXCheckBox","AXScrollArea","AXTextField","AXTextArea","AXRadioButton","AXPopUpButton","AXComboBox","AXMenuButton","AXTabGroup"]
        while i<queue.count && i<600 && nodes.count<96 && ProcessInfo.processInfo.systemUptime-start<0.55{
            let e = queue[i];i += 1
            let role = text(e,"AXRole")
            guard safe(e) else{continue}
            if roles.contains(role),let rect = bounds(e),frame.contains(CGPoint(x:rect.midX,y:rect.midY)){
                let editable = ["AXTextArea","AXTextField"].contains(role)
                nodes.append(Node(e:e,role:role,name:role=="AXStaticText" ? String(text(e,"AXValue").prefix(120)) : label(e),rect:rect,original:editable ? attr(e,"AXValue") as? String : nil))
            }
            if let children = attr(e,"AXChildren") as? [AXUIElement]{
                if children.count > 650 - queue.count { clipped = true }
                queue.append(contentsOf:children.prefix(650-queue.count))
            }
        }
        let ticket = UUID().uuidString,title = String(text(window,"AXTitle").prefix(110))
        scenes = scenes.filter{start-$0.value.time<140}
        if scenes.count>32,let oldest = scenes.min(by:{$0.value.time<$1.value.time}){scenes.removeValue(forKey:oldest.key)}
        scenes[ticket] = Snapshot(app:app,window:window,title:title,nodes:nodes,generation:generation,time:start)
        let targets:[Object] = nodes.enumerated().map{["id":$0.offset+1,"label":$0.element.name,"role":$0.element.role]}
        return ["ticket":ticket,"app":app.localizedName ?? "Unknown","window":title,"targets":targets,"complete":!clipped && i == queue.count] as Object
    }
    private func result(_ note:String,_ verified:Bool=false)->Object{["note":note,"verified":verified]}
    private func apply(_ a:Object,_ ticket:String)->Any{
        let op = a["op"] as? String ?? ""
        if op=="open",let name = a["app"] as? String{
            let paths = ["/Applications","/System/Applications","/System/Applications/Utilities","/System/Library/CoreServices",NSHomeDirectory()+"/Applications"]
            let apps = paths.map{URL(fileURLWithPath:$0).appendingPathComponent(name+".app")}.filter{Bundle(url:$0)?.bundleIdentifier != nil}
            guard apps.count==1 else{return error("Choose a unique installed app name.")}
            let ok = NSWorkspace.shared.open(apps[0])
            return result(ok ? "Launch requested" : "Launch failed",ok && NSWorkspace.shared.frontmostApplication?.bundleURL==apps[0])
        }
        guard let s = scenes.removeValue(forKey:ticket),s.generation==generation,
              ProcessInfo.processInfo.systemUptime-s.time<140,!s.app.isTerminated,AXIsProcessTrusted(),
              let current = element(AXUIElementCreateApplication(s.app.processIdentifier),"AXFocusedWindow"),
              CFEqual(current,s.window),String(text(current,"AXTitle").prefix(110))==s.title,
              let frame = bounds(current) else{return error("Window changed. No input sent.")}
        if op=="tile",let side = a["side"] as? String,let primary = NSScreen.screens.first{
            let flip = primary.frame.maxY
            guard let screen = NSScreen.screens.first(where:{$0.frame.contains(CGPoint(x:frame.midX,y:flip-frame.midY))}) else{return error("Display changed")}
            let area = screen.visibleFrame
            let width = side=="full" ? area.width : floor((area.width-8)/2)
            var p = CGPoint(x:side=="right" ? area.maxX-width : area.minX,y:flip-area.maxY)
            var size = CGSize(width:width,height:area.height)
            guard let pos = AXValueCreate(.cgPoint,&p),let dim = AXValueCreate(.cgSize,&size) else{return error("Invalid layout")}
            let moved = AXUIElementSetAttributeValue(current,"AXPosition" as CFString,pos)
            let resized = AXUIElementSetAttributeValue(current,"AXSize" as CFString,dim)
            let ok = moved == .success && resized == .success && bounds(current)==CGRect(origin:p,size:size)
            if let actual = bounds(current), moved == .success || resized == .success {
                beacon.show(actual,gesture:"open")
            }
            return result(ok ? "Window bounds verified" : "Check window bounds",ok)
        }
        guard let id = a["id"] as? Int,id>0,id<=s.nodes.count else{return error("Unknown target")}
        let node = s.nodes[id-1],e = node.e
        guard safe(e),(node.role=="AXStaticText" ? String(text(e,"AXValue").prefix(120)) : label(e))==node.name,text(e,"AXRole")==node.role,bounds(e)==node.rect,
              let owner = element(e,"AXWindow"),CFEqual(owner,current) else{return error("Target changed. Nothing sent.")}
        switch op {
        case "focus":
            guard ["AXTextField","AXTextArea","AXComboBox"].contains(node.role) else{return error("Choose a text field.")}
            let set = AXUIElementSetAttributeValue(e,"AXFocused" as CFString,kCFBooleanTrue)
            let ok = set == .success && attr(e,"AXFocused") as? Bool == true
            if ok { beacon.show(node.rect,gesture:"arrow") }
            return result(ok ? "Field focused" : "Focus unconfirmed",ok)
        case "point":
            s.app.activate(options:[])
            beacon.show(node.rect,gesture:"arrow")
            return result("Target highlighted",true)
        case "insert":
            guard let value = a["text"] as? String,let before = node.original,before.isEmpty,
                  attr(e,"AXValue") as? String == before else{return error("Select an empty, nonsecure field. Existing text was preserved.")}
            let wrote = AXUIElementSetAttributeValue(e,"AXValue" as CFString,value as CFString)
            let ok = wrote == .success && text(e,"AXValue")==value
            if ok{beacon.show(node.rect,gesture:"arrow")}
            return result(ok ? "Draft verified, unsent" : "Check the field before retrying",ok)
        case "press":
            let old = attr(e,"AXValue") as? NSNumber
            guard AXUIElementPerformAction(e,"AXPress" as CFString) == .success else{return error("Control did not accept AXPress")}
            beacon.show(node.rect,gesture:"point")
            let checked = node.role=="AXCheckBox" && old != nil && (attr(e,"AXValue") as? NSNumber).map{$0 != old} == true
            return result(checked ? "Checkbox changed" : "Press dispatched. Check the result.",checked)
        case "scroll":
            guard let dy = a["amount"] as? Int,let bar = element(e,"AXVerticalScrollBar"),
                  let old = attr(bar,"AXValue") as? Double else{return error("No accessible vertical scroll bar")}
            let next = max(0,min(1,old-Double(dy)*0.04))
            guard next != old else{return result("Reached edge")}
            let sent = AXUIElementSetAttributeValue(bar,"AXValue" as CFString,NSNumber(value:next))
            let after = attr(bar,"AXValue") as? Double ?? old
            let ok = sent == .success && (after-old)*(next-old)>0
            if ok{beacon.show(node.rect,gesture:"open")}
            return result(ok ? "Scroll position changed" : "Scroll unconfirmed",ok)
        default:return error("Unsupported action")
        }
    }
    // Only these HTTPS destinations accept speech. Search words are encoded as a single query.
    private func web(_ kind:String,_ value:String)->Any{
        guard let url = destination(kind,value) else {return error("Unknown destination")}
        if kind == "chrome" {
            guard let chrome = NSWorkspace.shared.urlForApplication(withBundleIdentifier: "com.google.Chrome") else {
                return error("Google Chrome is not installed.")
            }
            let options = NSWorkspace.OpenConfiguration()
            options.activates = true
            NSWorkspace.shared.open([url], withApplicationAt: chrome, configuration: options) { _, failure in
                if let failure {
                    DispatchQueue.main.async {
                        self.pill.event(["kind":"error","id":0,"value":failure.localizedDescription])
                    }
                }
            }
            return "Chrome search requested"
        }
        guard NSWorkspace.shared.open(url) else{return error("Cannot open the browser")}
        return "Opened destination"
    }
    private var focusTokens = [String:(Int,pid_t,AXUIElement,AXUIElement,TimeInterval)]()
    private func direct(_ obj:Object)->Any{
        let kind = obj["kind"] as? String ?? ""
        let value = obj["value"] as? String ?? ""
        if ["web","gmail","github","youtube","google","chrome"].contains(kind){return web(kind,value)}
        if kind=="launch"{
            guard !value.isEmpty,value.count<80,value.allSatisfy({$0.isLetter || $0.isNumber || " -".contains($0)}) else{return error("Invalid application")}
            let res = apply(["op":"open","app":value],"")
            if let r = res as? Object,let note = r["note"] as? String{return note}
            return res
        }
        guard AXIsProcessTrusted() else{return error("Say open accessibility to enable control")}
        guard let app = NSWorkspace.shared.frontmostApplication,app.processIdentifier != getpid() else{return error("Close Flash settings and try again.")}
        let pid = app.processIdentifier
        let root = AXUIElementCreateApplication(pid)
        AXUIElementSetMessagingTimeout(root,0.15)
        guard let window = element(root,"AXFocusedWindow") else{return error("No active window")}
        let e = element(root,"AXFocusedUIElement") ?? window
        guard safe(e), !text(e,"AXRole").contains("Secure") else{return error("Protected field")}
        let now = ProcessInfo.processInfo.systemUptime
        if obj["cmd"] as? String == "focus" {
            let ticket = UUID().uuidString
            focusTokens = focusTokens.filter{now-$0.value.4<45 && $0.value.0==generation}
            focusTokens[ticket] = (generation,pid,window,e,now)
            return ["name":(app.localizedName ?? "App")+" · "+String(text(window,"AXTitle").prefix(80)),"ticket":ticket]
        }
        if kind=="type"{
            guard !value.isEmpty,value.utf8.count<=8000,!value.contains("\0"),
                  ["AXTextField","AXTextArea","AXComboBox"].contains(text(e,"AXRole")),
                  !["com.apple.Terminal","com.googlecode.iterm2"].contains(app.bundleIdentifier ?? ""),
                  let before = attr(e,"AXValue") as? String,
                  let selected = attr(e,"AXSelectedTextRange"),CFGetTypeID(selected)==AXValueGetTypeID()
            else{return error("Focus an editable, nonsecure text field.")}
            var range = CFRange()
            guard AXValueGetValue(selected as! AXValue,.cfRange,&range),range.length==0,
                  range.location>=0,range.location<=before.utf16.count else{return error("Place the caret without selecting text.")}
            let expected = (before as NSString).replacingCharacters(in:NSRange(location:range.location,length:0),with:value)
            guard AXUIElementSetAttributeValue(e,"AXSelectedText" as CFString,value as CFString) == .success else{return error("This app refused dictation.")}
            return text(e,"AXValue")==expected ? "Inserted" : "Check insertion. No retry."
        }
        if kind=="terminal" {
            guard ["com.apple.Terminal","com.googlecode.iterm2"].contains(app.bundleIdentifier ?? ""),
                  let token = obj["focus"] as? String,let t = focusTokens.removeValue(forKey:token),t.0==generation,t.1==pid,
                  CFEqual(t.2,window),CFEqual(t.3,e),now-t.4<45,!value.isEmpty,value.utf8.count<=240,
                  value.utf8.allSatisfy({$0>=32 && $0<127}) else{return error("Choose a terminal and a single line of plain text.")}
            let codes = Array(value.utf16)
            for start in stride(from:0,to:codes.count,by:16){
                let chunk = Array(codes[start..<min(start+16,codes.count)])
                guard let down = CGEvent(keyboardEventSource:nil,virtualKey:0,keyDown:true),
                      let up = CGEvent(keyboardEventSource:nil,virtualKey:0,keyDown:false),
                      NSWorkspace.shared.frontmostApplication?.processIdentifier==pid else{return error("Check the partial draft.")}
                down.flags = [];up.flags = []
                chunk.withUnsafeBufferPointer{buf in
                    if let ptr = buf.baseAddress{down.keyboardSetUnicodeString(stringLength:chunk.count,unicodeString:ptr)}
                }
                down.postToPid(pid);up.postToPid(pid)
            }
            return "Terminal draft dispatched. Check the line before pressing Enter."
        }
        guard kind=="key" else{return error("Unknown input")}
        if value=="read"{
            let selection = text(e,"AXSelectedText")
            if selection.isEmpty{return error("Select text to read.")}
            return String(selection.prefix(2600))
        }
        if ["enter","delete","undo","redo"].contains(value){
            guard let token = obj["focus"] as? String,let t = focusTokens.removeValue(forKey:token),
                  t.0==generation,t.1==pid,CFEqual(t.2,window),CFEqual(t.3,e),now-t.4<45 else{return error("Focus changed. No key sent.")}
        }
        let keys:[String:(CGKeyCode,CGEventFlags)] = [
            "left":(123,[]),"right":(124,[]),"up":(126,[]),"down":(125,[]),"space":(49,[]),"tab":(48,[]),
            "escape":(53,[]),"enter":(36,[]),"delete":(51,[]),"backtab":(48,.maskShift),
            "home":(115,[]),"end":(119,[]),"page up":(116,[]),"page down":(121,[]),
            "new tab":(17,.maskCommand),"next tab":(48,.maskControl),"previous tab":(48,[.maskControl,.maskShift]),
            "back":(33,.maskCommand),"forward":(30,.maskCommand),"find":(3,.maskCommand),"address":(37,.maskCommand),
            "zoom in":(24,.maskCommand),"zoom out":(27,.maskCommand),"select all":(0,.maskCommand),"copy":(8,.maskCommand),
            "undo":(6,.maskCommand),"redo":(6,[.maskCommand,.maskShift])
        ]
        guard let (key,flags) = keys[value],
              let down = CGEvent(keyboardEventSource:nil,virtualKey:key,keyDown:true),
              let up = CGEvent(keyboardEventSource:nil,virtualKey:key,keyDown:false),
              NSWorkspace.shared.frontmostApplication?.processIdentifier==pid else{return error("Key unavailable.")}
        down.flags = flags;up.flags = flags
        down.postToPid(pid);up.postToPid(pid)
        return "Key sent"
    }
    func handle(_ obj:Object)->Any{
        switch obj["cmd"] as? String{
        case "numbers":
            let data = scene("")
            if let obj = data as? Object,let key = obj["ticket"] as? String,let saved = scenes[key]{
                let targets = saved.nodes.enumerated().filter{!["AXStaticText","AXHeading"].contains($0.element.role)}.map{($0.offset+1,$0.element.rect)}
                numbers.show(targets,accent:beacon.tint)
            }
            return data
        case "clear_numbers":numbers.clear()
        case "scene":return scene(obj["app"] as? String ?? "")
        case "focus","direct":return direct(obj)
        case "start":pill.show("Preparing voice")
        case "event":if let data = obj["event"] as? Object {pill.event(data)}
        case "settings":flash_open()
        case "close":flash_close()
        case "folder":if let path = obj["path"] as? String {return NSWorkspace.shared.open(URL(fileURLWithPath:path))}
        case "microphone":
            if let url = URL(string:"x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone"){NSWorkspace.shared.open(url)}
        case "apply":return apply(obj["action"] as? Object ?? [:],obj["ticket"] as? String ?? "")
        case "status":pill.show(obj["text"] as? String ?? "Flash")
        case "hide":pill.show("");beacon.hide();numbers.clear()
        case "silence":audio.silence()
        case "mic":return audio.mic(obj["on"] as? Bool ?? false)
        case "permissions":return ["access":AXIsProcessTrusted(),"mic":AVCaptureDevice.authorizationStatus(for:.audio) == .authorized]
        case "access":
            helper.show()
            let options = ["AXTrustedCheckOptionPrompt":true] as CFDictionary
            _ = AXIsProcessTrustedWithOptions(options)
            if let url = URL(string:"x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"){NSWorkspace.shared.open(url)}
        case "reveal":NSWorkspace.shared.activateFileViewerSelecting([Bundle.main.bundleURL])
        case "choose":
            let panel = NSOpenPanel()
            panel.canChooseDirectories = true;panel.canChooseFiles = false
            if panel.runModal() == .OK,let url = panel.url{return url.path}
            return error("No folder chosen")
        case "appearance":
            if let hex = obj["color"] as? String,let n = Int(hex.dropFirst(),radix:16){
                beacon.tint = NSColor(srgbRed:CGFloat(n>>16&255)/255,green:CGFloat(n>>8&255)/255,blue:CGFloat(n&255)/255,alpha:1)
            }
            beacon.travel = min(2,max(0,obj["motion"] as? Double ?? 1))
            pill.tint = beacon.tint
            pill.motion = beacon.travel > 0
        default:break
        }
        return true
    }
}
@_cdecl("flash_call") public func flashCall(_ ptr:UnsafePointer<CChar>)->UnsafeMutablePointer<CChar>?{
    guard let input = try? JSONSerialization.jsonObject(with:Data(String(cString:ptr).utf8)) as? Object else{return nil}
    if input["cmd"] as? String == "check_input" {
        let permission = AVCaptureDevice.authorizationStatus(for:.audio)
        var result: Object = ["accessibility":AXIsProcessTrusted(),"microphone":permission.rawValue]
        if permission == .authorized {
            let graph = Audio()
            if let error = graph.mic(true) as? Object {
                result["failure"] = error["failure"]
            } else {
                RunLoop.current.run(until: Date().addingTimeInterval(1.5))
                _ = graph.mic(false)
            }
        }
        guard let data = try? JSONSerialization.data(withJSONObject:result) else {return nil}
        return strdup(String(decoding:data,as:UTF8.self))
    }
    if input["cmd"] as? String == "web_address" {
        guard let kind = input["kind"] as? String, let value = input["value"] as? String,
              let url = destination(kind,value), let data = try? JSONEncoder().encode(url.absoluteString) else{return nil}
        return strdup(String(decoding:data,as:UTF8.self))
    }
    if input["cmd"] as? String == "event"{
        DispatchQueue.main.async{ _ = Desktop.shared.handle(input) }
        return strdup("true")
    }
    let result:Any = mainThread{ Desktop.shared.handle(input) }
    guard let data = try? JSONSerialization.data(withJSONObject:result,options:[.fragmentsAllowed]) else{return nil}
    return strdup(String(decoding:data,as:UTF8.self))
}
@_cdecl("flash_release") public func flashRelease(_ p:UnsafeMutablePointer<CChar>){free(p)}
@_cdecl("flash_play") public func flashPlay(_ p:UnsafePointer<Float>,_ count:Int)->Bool{
    mainThread{Desktop.shared.audio.play(p,count)}
}
