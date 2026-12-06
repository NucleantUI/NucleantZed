//
//  ZedEditorBase+MacOS.swift
//  NucleantZed
//
//  One GPUI window with Zed's editor in it, and the glue between it and a
//  `TextureView`:
//
//    * Frames. The window is on no screen. When it has something new to
//      show it says so (`frame_wanted`); at the next turn of the run loop it
//      is let draw (`nzed_window_frame`), and hands the frame over as an
//      IOSurface that is valid only until the callback returns. The frame is
//      copied into the view's texture right there, GPU to GPU
//      (`ViewTexture.write(ioSurface:)`, which returns once the copy has
//      finished).
//    * Size. The window is the texture's size, in points, at the texture's
//      scale.
//    * Input. `TextureView` passes pointer and key input over the view; it
//      is turned into GPUI's events here.
//    * Documents. Each open `ZedDocument` is a buffer and an editor in the
//      window, by id. What the window reports about them goes to the
//      document, and then to the model through closures bound once,
//      generically, by `attach(to:)`.
//    * Life. The window is made with the base, so an editor can be filled,
//      and typed into, before any view shows it; it is laid out, but no
//      pixel is drawn, until one does.
//
//  C callbacks reach this object through an unretained pointer: the window
//  never outlives it (`isolated deinit` destroys the window, which stops
//  every callback).
//

#if os(macOS)
import AppKit
import NucleantUI
import NucleantZedCore
import ZedApi

@MainActor
public final class ZedEditorBase {

    public let options: ZedEditorOptions

    /// The window, or `nil` when the runtime could not be started.
    private var handle: OpaquePointer?

    /// Whether there is an editor behind this: false when GPUI could not be
    /// started (`ZedRuntime.state` says why).
    public var isOpen: Bool { handle != nil }

    public convenience init(options: ZedEditorOptions = ZedEditorOptions()) {
        self.init(options: options, content: .editor)
    }

    @_spi(Checks)
    public init(options: ZedEditorOptions = ZedEditorOptions(), content: ZedWindowContent) {
        self.options = options
        guard ZedRuntime.start() else { return }
        var callbacks = ZedEditorBase.callbacks
        callbacks.userdata = Unmanaged.passUnretained(self).toOpaque()
        handle = nzed_window_create(size.width, size.height, scale, content.rawValue, &callbacks)
        if let handle {
            // Nothing shows it yet.
            nzed_window_set_shown(handle, 0)
            nzed_window_set_dark(handle, isDark ? 1 : 0)
        } else {
            print("NucleantZed: making an editor's window failed")
        }
    }

    isolated deinit {
        for document in documents.values {
            document.detach(text: copyText(document))
        }
        if let handle { nzed_window_destroy(handle) }
    }

    // MARK: - Model binding

    private var handlers: ZedHandlers?

    /// Route the editor's reports to `model`'s handlers. Once per base.
    func attach<Model: ZedEditorModel>(to model: Model) {
        guard handlers == nil else { return }
        handlers = ZedHandlers(model)
    }

    // MARK: - Appearance

    /// Whether the editor is dark or light. Zed's settings name a theme for
    /// each (`ZedSettings`); `ZedEditorView` sets this from the view's
    /// colour scheme.
    public var isDark = true {
        didSet {
            guard isDark != oldValue, let handle else { return }
            nzed_window_set_dark(handle, isDark ? 1 : 0)
        }
    }

    // MARK: - Documents

    /// The open documents, by their id in the window.
    private var documents: [UInt64: ZedDocument] = [:]

    /// The document shown.
    private(set) var shownDocument: ZedDocument?

    func open(_ document: ZedDocument) {
        guard let handle, document.base == nil else { return }
        let id = document.textToOpenWith.withCString { text in
            withOptionalCString(document.requestedLanguage) { language in
                document.name.withCString { name in
                    nzed_document_create(handle, text, language, name)
                }
            }
        }
        guard id != 0 else { return }
        document.attach(to: self, id: id)
        documents[id] = document
        if document.isReadOnly { nzed_document_set_read_only(handle, id, 1) }
        // The window shows the first document made.
        if shownDocument == nil { shownDocument = document }
    }

    func close(_ document: ZedDocument) {
        guard let handle, document.base === self else { return }
        let id = document.documentID
        document.detach(text: copyText(document))
        documents[id] = nil
        nzed_document_close(handle, id)
        if shownDocument === document { shownDocument = nil }
    }

    func show(_ document: ZedDocument) {
        guard let handle, document.base === self else { return }
        nzed_document_show(handle, document.documentID)
        shownDocument = document
    }

    func copyText(_ document: ZedDocument) -> String? {
        guard let handle, document.base === self,
              let text = nzed_document_copy_text(handle, document.documentID)
        else { return nil }
        defer { nzed_string_free(text) }
        return String(cString: text)
    }

    func setText(_ document: ZedDocument, _ text: String) {
        guard let handle, document.base === self else { return }
        text.withCString { nzed_document_set_text(handle, document.documentID, $0) }
    }

    func setLanguage(_ document: ZedDocument, _ language: String) {
        guard let handle, document.base === self else { return }
        language.withCString { nzed_document_set_language(handle, document.documentID, $0, nil) }
    }

    func setReadOnly(_ document: ZedDocument, _ readOnly: Bool) {
        guard let handle, document.base === self else { return }
        nzed_document_set_read_only(handle, document.documentID, readOnly ? 1 : 0)
    }

    func select(_ document: ZedDocument, head: ZedPosition, anchor: ZedPosition) {
        guard let handle, document.base === self else { return }
        nzed_document_select(
            handle, document.documentID,
            UInt32(clamping: head.line), UInt32(clamping: head.column),
            UInt32(clamping: anchor.line), UInt32(clamping: anchor.column)
        )
    }

    func perform(_ command: EditCommand) {
        send(ZedKeyMap.key(for: command), held: false)
    }

    private func withOptionalCString<R>(_ string: String?, _ body: (UnsafePointer<CChar>?) -> R) -> R {
        guard let string else { return body(nil) }
        return string.withCString { body($0) }
    }

    // What the window reports. Never from inside a call into it.

    fileprivate func documentChanged(id: UInt64, version: UInt64) {
        guard let document = documents[id] else { return }
        document.version = Int(clamping: version)
        handlers?.documentDidChange(document)
    }

    fileprivate func selectionChanged(id: UInt64, head: ZedPosition, anchor: ZedPosition) {
        guard let document = documents[id] else { return }
        let selection = ZedRange(start: min(head, anchor), end: max(head, anchor))
        guard document.cursor != head || document.selection != selection else { return }
        document.cursor = head
        document.selection = selection
        handlers?.selectionDidChange(document)
    }

    fileprivate func languageChanged(id: UInt64, language: String) {
        guard let document = documents[id] else { return }
        document.language = language.isEmpty ? nil : language
        handlers?.languageDidChange(document)
    }

    // MARK: - The view's texture

    /// The texture frames are written into: `nil` while no view shows this
    /// editor.
    public private(set) var texture: ViewTexture<NucleantRenderNode>?

    /// The window's size in points and its scale: the view's, once a view
    /// shows it.
    private var size = Size(width: 800, height: 600)
    private var scale: Double = 1

    func textureDidChange(_ texture: ViewTexture<NucleantRenderNode>) {
        let shown = self.texture == nil
        self.texture = texture
        size = texture.size
        scale = texture.scale
        guard let handle else { return }
        nzed_window_set_size(handle, size.width, size.height, scale)
        if shown {
            // The new texture holds nothing yet: this asks for a frame
            // whether or not the editor changed.
            nzed_window_set_shown(handle, 1)
        }
    }

    func textureDidDisappear(_ texture: ViewTexture<NucleantRenderNode>) {
        guard self.texture === texture else { return }
        self.texture = nil
        if let handle { nzed_window_set_shown(handle, 0) }
    }

    // MARK: - Frames

    public private(set) var statistics = ZedFrameStatistics()

    /// A turn of the run loop that draws is already on its way.
    private var frameScheduled = false
    /// When the last frame was drawn, in `systemUptime`'s seconds.
    private var lastFrameTime: TimeInterval = 0

    /// The window has something new. Called from the middle of a GPUI
    /// update, so nothing is drawn here: a turn of the run loop is.
    fileprivate func frameWanted() {
        guard !frameScheduled else { return }
        frameScheduled = true
        // No sooner than the frame rate allows after the last one.
        let interval = 1 / Double(min(max(options.frameRate, 1), 120))
        let wait = lastFrameTime + interval - ProcessInfo.processInfo.systemUptime
        if wait > 0.0005 {
            DispatchQueue.main.asyncAfter(deadline: .now() + wait) { [weak self] in
                MainActor.assumeIsolated { self?.drawFrame() }
            }
        } else {
            DispatchQueue.main.async { [weak self] in
                MainActor.assumeIsolated { self?.drawFrame() }
            }
        }
    }

    /// Lets the window lay itself out and, when a view shows it, draw: it
    /// hands the frame to `frame(surface:)` from inside this.
    private func drawFrame() {
        frameScheduled = false
        guard let handle else { return }
        lastFrameTime = ProcessInfo.processInfo.systemUptime
        nzed_window_frame(handle)
    }

    /// A frame, from inside `nzed_window_frame`. The surface is the window's
    /// again once this returns.
    fileprivate func frame(surface: UnsafeMutableRawPointer) {
        guard let texture else { return }
        let start = ProcessInfo.processInfo.systemUptime
        guard texture.write(ioSurface: surface) else { return }
        let elapsed = ProcessInfo.processInfo.systemUptime - start
        statistics.frames += 1
        statistics.totalCopyTime += elapsed
        statistics.longestCopyTime = max(statistics.longestCopyTime, elapsed)
    }

    // MARK: - Input

    /// The last pointer position over the view, in points: where wheel
    /// events land.
    private var pointer = Point(x: 0, y: 0)

    /// Consecutive presses close together in time and place are one multi-
    /// click (a double click selects a word, a triple a line), as AppKit
    /// counts them.
    private var clickCount = 1
    private var lastClick: (time: TimeInterval, point: Point)?

    func handle(_ event: TextureInputEvent) {
        guard let handle else { return }
        switch event {
        case .pointerMoved(let point):
            pointer = point
            nzed_window_mouse_move(handle, point.x, point.y, ZedKeyMap.heldNow, 0)
        case .pointerExited:
            nzed_window_mouse_exit(handle, ZedKeyMap.heldNow)
            NSCursor.arrow.set()
        case .pointerDown(let point):
            pointer = point
            let now = ProcessInfo.processInfo.systemUptime
            if let last = lastClick,
               now - last.time <= NSEvent.doubleClickInterval,
               abs(last.point.x - point.x) <= 4, abs(last.point.y - point.y) <= 4 {
                clickCount += 1
            } else {
                clickCount = 1
            }
            lastClick = (now, point)
            nzed_window_mouse_down(handle, point.x, point.y, ZedKeyMap.heldNow, Int32(clickCount))
        case .pointerDragged(let point):
            pointer = point
            nzed_window_mouse_move(handle, point.x, point.y, ZedKeyMap.heldNow, 1)
        case .pointerUp(let point, _):
            pointer = point
            nzed_window_mouse_up(handle, point.x, point.y, ZedKeyMap.heldNow, Int32(clickCount))
        case .scroll(let dx, let dy):
            nzed_window_scroll(handle, pointer.x, pointer.y, dx, dy, ZedKeyMap.heldNow)
        case .keyDown(let keyCode, let characters, let held):
            send(ZedKeyMap.key(keyCode: keyCode, characters: characters, modifiers: held),
                 held: NSApp?.currentEvent.map { $0.type == .keyDown && $0.isARepeat } ?? false)
        case .keyUp(let keyCode, let characters, let held):
            let key = ZedKeyMap.key(keyCode: keyCode, characters: characters, modifiers: held)
            key.name.withCString { nzed_window_key_up(handle, $0, key.modifiers) }
        case .focusChanged(let focused):
            nzed_window_set_active(handle, focused ? 1 : 0)
        case .edit(let command):
            perform(command)
        }
    }

    /// Presses `key`, and says whether anything took it.
    @discardableResult
    private func send(_ key: ZedKeyMap.Key, held: Bool) -> Bool {
        guard let handle, !key.name.isEmpty else { return false }
        return key.name.withCString { name in
            withOptionalCString(key.typed) { typed in
                nzed_window_key_down(handle, name, typed, key.modifiers, held ? 1 : 0) != 0
            }
        }
    }

    // MARK: - C callbacks

    /// The callback table every window shares; each gets its own `userdata`.
    private static var callbacks: nzed_window_callbacks {
        var callbacks = nzed_window_callbacks()
        callbacks.frame_wanted = { userdata in
            let base = ZedEditorBase.from(userdata)
            MainActor.assumeIsolated { base.frameWanted() }
        }
        callbacks.frame = { userdata, surface, _, _ in
            guard let surface else { return }
            let base = ZedEditorBase.from(userdata)
            MainActor.assumeIsolated { base.frame(surface: surface) }
        }
        callbacks.document_changed = { userdata, document, version in
            let base = ZedEditorBase.from(userdata)
            MainActor.assumeIsolated { base.documentChanged(id: document, version: version) }
        }
        callbacks.selection_changed = { userdata, document, line, column, anchorLine, anchorColumn in
            let base = ZedEditorBase.from(userdata)
            MainActor.assumeIsolated {
                base.selectionChanged(
                    id: document,
                    head: ZedPosition(line: Int(line), column: Int(column)),
                    anchor: ZedPosition(line: Int(anchorLine), column: Int(anchorColumn))
                )
            }
        }
        callbacks.language_changed = { userdata, document, language in
            guard let language else { return }
            let base = ZedEditorBase.from(userdata)
            let name = String(cString: language)
            MainActor.assumeIsolated { base.languageChanged(id: document, language: name) }
        }
        return callbacks
    }

    private nonisolated static func from(_ userdata: UnsafeMutableRawPointer?) -> ZedEditorBase {
        Unmanaged<ZedEditorBase>.fromOpaque(userdata!).takeUnretainedValue()
    }
}
#endif
