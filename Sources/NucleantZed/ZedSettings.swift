//
//  ZedSettings.swift
//  NucleantZed
//
//  The handful of Zed's settings an app that hosts the editor tends to
//  want, and a way through for the rest.
//

import Foundation

/// Zed's settings, for every editor in the app.
///
/// ```swift
/// ZedRuntime.settings = ZedSettings(fontSize: 13, softWrap: true)
/// ```
///
/// What is `nil` is left at Zed's default. Zed has many more settings than
/// these: `json` takes any of them, as a Zed settings file writes them.
public struct ZedSettings: Sendable, Equatable {

    /// How the theme is chosen.
    public enum Appearance: String, Sendable {
        /// The light theme in a light window, the dark one in a dark one.
        case system
        case light
        case dark
    }

    /// The size of the text, in points.
    public var fontSize: Double?
    /// The font of the text, by family name.
    public var fontFamily: String?
    /// How many columns a tab is.
    public var tabSize: Int?
    /// Whether lines too long for the view continue on the next row.
    public var softWrap: Bool?
    /// Whether the gutter shows line numbers.
    public var lineNumbers: Bool?
    /// Whether the map of the whole file is shown beside the scrollbar.
    public var minimap: Bool?
    public var appearance: Appearance?
    /// The themes, by Zed's names for them ("One Light", "Ayu Dark").
    public var lightTheme: String?
    public var darkTheme: String?
    /// More settings, as the JSON object a Zed settings file holds. A key
    /// set above wins over the same key here.
    public var json: String?

    public init(
        fontSize: Double? = nil,
        fontFamily: String? = nil,
        tabSize: Int? = nil,
        softWrap: Bool? = nil,
        lineNumbers: Bool? = nil,
        minimap: Bool? = nil,
        appearance: Appearance? = nil,
        lightTheme: String? = nil,
        darkTheme: String? = nil,
        json: String? = nil
    ) {
        self.fontSize = fontSize
        self.fontFamily = fontFamily
        self.tabSize = tabSize
        self.softWrap = softWrap
        self.lineNumbers = lineNumbers
        self.minimap = minimap
        self.appearance = appearance
        self.lightTheme = lightTheme
        self.darkTheme = darkTheme
        self.json = json
    }

    /// The settings as Zed reads them: `nil` when `json` is not a JSON
    /// object.
    var encoded: String? {
        var settings: [String: Any] = [:]
        if let json {
            guard let data = json.data(using: .utf8),
                  let object = try? JSONSerialization.jsonObject(with: data) as? [String: Any]
            else { return nil }
            settings = object
        }
        if let fontSize { settings["buffer_font_size"] = fontSize }
        if let fontFamily { settings["buffer_font_family"] = fontFamily }
        if let tabSize { settings["tab_size"] = tabSize }
        if let softWrap { settings["soft_wrap"] = softWrap ? "editor_width" : "none" }
        if let lineNumbers {
            var gutter = settings["gutter"] as? [String: Any] ?? [:]
            gutter["line_numbers"] = lineNumbers
            settings["gutter"] = gutter
        }
        if let minimap {
            var map = settings["minimap"] as? [String: Any] ?? [:]
            map["show"] = minimap ? "always" : "never"
            settings["minimap"] = map
        }
        if appearance != nil || lightTheme != nil || darkTheme != nil {
            var theme = settings["theme"] as? [String: Any] ?? [:]
            theme["mode"] = (appearance ?? .system).rawValue
            theme["light"] = lightTheme ?? theme["light"] ?? "One Light"
            theme["dark"] = darkTheme ?? theme["dark"] ?? "One Dark"
            settings["theme"] = theme
        }
        guard let data = try? JSONSerialization.data(withJSONObject: settings, options: [.sortedKeys]) else {
            return nil
        }
        return String(data: data, encoding: .utf8)
    }
}
