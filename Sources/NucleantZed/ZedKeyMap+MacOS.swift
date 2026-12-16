//
//  ZedKeyMap+MacOS.swift
//  NucleantZed
//
//  A key press as the view reports it (a virtual key code, the characters
//  typed, the modifiers held) to a key as Zed's key maps name it.
//
//  Zed names a key by what it types with nothing held ("a", "1", "["), or by
//  a word ("enter", "left", "f5"). The keys that have a word have fixed
//  codes. For the rest the name depends on the keyboard's layout: while a
//  real key event is being handled AppKit has it (`NSApp.currentEvent`), and
//  can say what the key types without its modifiers. A press that comes from
//  somewhere else (a test, a script) has no event; the US layout answers
//  then.
//

#if os(macOS)
import AppKit
import NucleantUI
import NucleantZedCore

@MainActor
final class ZedKeyMap {

    /// A key press, as `nzed_window_key_down` takes it.
    struct Key: Equatable {
        /// The key's name.
        var name: String
        /// What the press types, if anything.
        var typed: String?
        /// `NZED_MODIFIER_` bits.
        var modifiers: UInt32
    }

    static func key(keyCode: UInt16, characters: String?, modifiers held: EventModifiers) -> Key {
        var modifiers = bits(held)
        let commanded = held.contains(.command) || held.contains(.control)

        if let name = named[keyCode] {
            let typed: String? = switch name {
            case "space": " "
            case "enter": "\n"
            case "tab":   "\t"
            default:      nil
            }
            return Key(name: name, typed: commanded ? nil : typed, modifiers: modifiers)
        }

        // What the key types alone, and with shift.
        let (plain, shifted) = layoutCharacters(keyCode: keyCode)
        var name = plain
        if held.contains(.shift), shifted != plain, shifted.lowercased() != plain {
            // Shift turned the key into another character ("1" into "!"):
            // Zed names the press by that character, with no shift.
            name = shifted
            modifiers &= ~UInt32(NZED_MODIFIER_SHIFT)
        }
        if name.isEmpty {
            name = characters?.lowercased() ?? ""
        }

        // The text the press types: not for a command, and not the function
        // keys, which AppKit reports as characters in U+F700–U+F8FF.
        var typed: String?
        if !commanded, let characters, !characters.isEmpty,
           characters.unicodeScalars.allSatisfy({ $0.value >= 0x20 && $0.value != 0x7F && !(0xF700...0xF8FF).contains($0.value) }) {
            typed = characters
        }
        return Key(name: name, typed: typed, modifiers: modifiers)
    }

    /// The keystroke an Edit menu command stands for.
    static func key(for command: EditCommand) -> Key {
        let command_ = UInt32(NZED_MODIFIER_COMMAND)
        return switch command {
        case .undo:      Key(name: "z", typed: nil, modifiers: command_)
        case .redo:      Key(name: "z", typed: nil, modifiers: command_ | UInt32(NZED_MODIFIER_SHIFT))
        case .cut:       Key(name: "x", typed: nil, modifiers: command_)
        case .copy:      Key(name: "c", typed: nil, modifiers: command_)
        case .paste:     Key(name: "v", typed: nil, modifiers: command_)
        case .selectAll: Key(name: "a", typed: nil, modifiers: command_)
        }
    }

    static func bits(_ held: EventModifiers) -> UInt32 {
        var bits: UInt32 = 0
        if held.contains(.shift)   { bits |= UInt32(NZED_MODIFIER_SHIFT) }
        if held.contains(.control) { bits |= UInt32(NZED_MODIFIER_CONTROL) }
        if held.contains(.option)  { bits |= UInt32(NZED_MODIFIER_OPTION) }
        if held.contains(.command) { bits |= UInt32(NZED_MODIFIER_COMMAND) }
        return bits
    }

    /// The modifiers held now: for pointer events, which carry none.
    static var heldNow: UInt32 {
        let flags = NSEvent.modifierFlags
        var bits: UInt32 = 0
        if flags.contains(.shift)   { bits |= UInt32(NZED_MODIFIER_SHIFT) }
        if flags.contains(.control) { bits |= UInt32(NZED_MODIFIER_CONTROL) }
        if flags.contains(.option)  { bits |= UInt32(NZED_MODIFIER_OPTION) }
        if flags.contains(.command) { bits |= UInt32(NZED_MODIFIER_COMMAND) }
        if flags.contains(.function) { bits |= UInt32(NZED_MODIFIER_FUNCTION) }
        return bits
    }

    /// What the key types with nothing held, and with shift: from the event
    /// being handled when it is this key's, from the US layout otherwise.
    private static func layoutCharacters(keyCode: UInt16) -> (plain: String, shifted: String) {
        if let event = NSApp?.currentEvent,
           event.type == .keyDown || event.type == .keyUp,
           event.keyCode == keyCode,
           let plain = event.characters(byApplyingModifiers: []), !plain.isEmpty {
            return (plain.lowercased(), event.characters(byApplyingModifiers: .shift) ?? plain)
        }
        if let (plain, shifted) = unitedStates[keyCode] {
            return (plain, shifted)
        }
        return ("", "")
    }

    /// The keys Zed has a word for, by virtual key code (kVK_*).
    private static let named: [UInt16: String] = [
        0x24: "enter", 0x4C: "enter", 0x30: "tab", 0x31: "space", 0x33: "backspace",
        0x35: "escape", 0x75: "delete",
        0x7B: "left", 0x7C: "right", 0x7D: "down", 0x7E: "up",
        0x73: "home", 0x77: "end", 0x74: "pageup", 0x79: "pagedown",
        0x7A: "f1", 0x78: "f2", 0x63: "f3", 0x76: "f4", 0x60: "f5", 0x61: "f6",
        0x62: "f7", 0x64: "f8", 0x65: "f9", 0x6D: "f10", 0x67: "f11", 0x6F: "f12",
    ]

    /// The US layout: what each key types alone, and with shift.
    private static let unitedStates: [UInt16: (String, String)] = [
        0x00: ("a", "A"), 0x0B: ("b", "B"), 0x08: ("c", "C"), 0x02: ("d", "D"), 0x0E: ("e", "E"),
        0x03: ("f", "F"), 0x05: ("g", "G"), 0x04: ("h", "H"), 0x22: ("i", "I"), 0x26: ("j", "J"),
        0x28: ("k", "K"), 0x25: ("l", "L"), 0x2E: ("m", "M"), 0x2D: ("n", "N"), 0x1F: ("o", "O"),
        0x23: ("p", "P"), 0x0C: ("q", "Q"), 0x0F: ("r", "R"), 0x01: ("s", "S"), 0x11: ("t", "T"),
        0x20: ("u", "U"), 0x09: ("v", "V"), 0x0D: ("w", "W"), 0x07: ("x", "X"), 0x10: ("y", "Y"),
        0x06: ("z", "Z"),
        0x1D: ("0", ")"), 0x12: ("1", "!"), 0x13: ("2", "@"), 0x14: ("3", "#"), 0x15: ("4", "$"),
        0x17: ("5", "%"), 0x16: ("6", "^"), 0x1A: ("7", "&"), 0x1C: ("8", "*"), 0x19: ("9", "("),
        0x29: (";", ":"), 0x18: ("=", "+"), 0x2B: (",", "<"), 0x1B: ("-", "_"), 0x2F: (".", ">"),
        0x2C: ("/", "?"), 0x32: ("`", "~"), 0x21: ("[", "{"), 0x2A: ("\\", "|"), 0x1E: ("]", "}"),
        0x27: ("'", "\""),
    ]
}
#endif
