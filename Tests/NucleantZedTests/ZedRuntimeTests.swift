//
//  ZedRuntimeTests.swift
//  NucleantZedTests
//
//  The Rust library, linked and running in this process.
//

import Testing
import NucleantZedCore
@testable import NucleantZed

@MainActor
@Suite(.serialized)
struct ZedRuntimeTests {

    @Test func theLibraryIsThePinnedZed() {
        #expect(String(cString: nzed_zed_version()) == "1.30.2")
        #expect(ZedRuntime.zedVersion == "1.30.2")
    }

    @Test func theRuntimeStartsOnce() {
        #expect(ZedRuntime.start())
        #expect(ZedRuntime.state == .running)
        #expect(ZedRuntime.start())
    }
}
