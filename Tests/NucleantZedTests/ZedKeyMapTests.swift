//
//  ZedKeyMapTests.swift
//  NucleantZedTests
//
//  Key presses as the view reports them, named as Zed's key maps name them.
//  With no key event being handled, the US layout answers.
//

import Testing
import NucleantUI
import NucleantZedCore
@testable import NucleantZed

@MainActor
struct ZedKeyMapTests {

    private let shift = UInt32(NZED_MODIFIER_SHIFT)
    private let command = UInt32(NZED_MODIFIER_COMMAND)
    private let option = UInt32(NZED_MODIFIER_OPTION)

    @Test func aLetterIsItsOwnName() {
        #expect(ZedKeyMap.key(keyCode: 0x00, characters: "a", modifiers: [])
            == ZedKeyMap.Key(name: "a", typed: "a", modifiers: 0))
    }

    @Test func aShiftedLetterKeepsItsNameAndItsShift() {
        #expect(ZedKeyMap.key(keyCode: 0x00, characters: "A", modifiers: [.shift])
            == ZedKeyMap.Key(name: "a", typed: "A", modifiers: shift))
    }

    @Test func aShiftedSymbolIsNamedByWhatItTypes() {
        #expect(ZedKeyMap.key(keyCode: 0x12, characters: "!", modifiers: [.shift])
            == ZedKeyMap.Key(name: "!", typed: "!", modifiers: 0))
        #expect(ZedKeyMap.key(keyCode: 0x21, characters: "{", modifiers: [.shift])
            == ZedKeyMap.Key(name: "{", typed: "{", modifiers: 0))
    }

    @Test func aCommandTypesNothing() {
        #expect(ZedKeyMap.key(keyCode: 0x01, characters: "s", modifiers: [.command])
            == ZedKeyMap.Key(name: "s", typed: nil, modifiers: command))
        #expect(ZedKeyMap.key(keyCode: 0x06, characters: "z", modifiers: [.command, .shift])
            == ZedKeyMap.Key(name: "z", typed: nil, modifiers: command | shift))
    }

    @Test func optionTypesWhatTheKeyboardSays() {
        #expect(ZedKeyMap.key(keyCode: 0x00, characters: "å", modifiers: [.option])
            == ZedKeyMap.Key(name: "a", typed: "å", modifiers: option))
    }

    @Test func theKeysWithAWord() {
        #expect(ZedKeyMap.key(keyCode: 0x24, characters: "\r", modifiers: []).name == "enter")
        #expect(ZedKeyMap.key(keyCode: 0x30, characters: "\t", modifiers: []).name == "tab")
        #expect(ZedKeyMap.key(keyCode: 0x31, characters: " ", modifiers: [])
            == ZedKeyMap.Key(name: "space", typed: " ", modifiers: 0))
        #expect(ZedKeyMap.key(keyCode: 0x33, characters: "\u{7F}", modifiers: [])
            == ZedKeyMap.Key(name: "backspace", typed: nil, modifiers: 0))
        // AppKit reports the arrows as private-use characters: not typed.
        #expect(ZedKeyMap.key(keyCode: 0x7B, characters: "\u{F702}", modifiers: [])
            == ZedKeyMap.Key(name: "left", typed: nil, modifiers: 0))
        #expect(ZedKeyMap.key(keyCode: 0x7A, characters: "\u{F704}", modifiers: []).name == "f1")
    }

    @Test func editCommandsAreTheirKeystrokes() {
        #expect(ZedKeyMap.key(for: .undo) == ZedKeyMap.Key(name: "z", typed: nil, modifiers: command))
        #expect(ZedKeyMap.key(for: .redo) == ZedKeyMap.Key(name: "z", typed: nil, modifiers: command | shift))
        #expect(ZedKeyMap.key(for: .selectAll).name == "a")
    }
}
