//
//  SampleProject.swift
//  ZedIDECore
//
//  The files ZedIDE starts with when it is given no folder: one for each
//  language it has something to say about, and one with a problem of each
//  kind its checker finds.
//

import Foundation

public struct SampleProject: Sendable {

    public struct File: Sendable {
        public var name: String
        public var text: String
    }

    public var files: [File]

    public init() {
        files = [
            File(name: "README.md", text: SampleProject.readme),
            File(name: "shapes.py", text: SampleProject.shapes),
            File(name: "problems.py", text: SampleProject.problems),
            File(name: "main.rs", text: SampleProject.main),
        ]
    }

    /// Writes the files into `folder`, making it. Files already there are
    /// left as they are.
    public func write(to folder: URL) throws {
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        for file in files {
            let url = folder.appendingPathComponent(file.name)
            guard !FileManager.default.fileExists(atPath: url.path) else { continue }
            try file.text.write(to: url, atomically: true, encoding: .utf8)
        }
    }

    static let readme = """
        # Sample project

        Made by ZedIDE on first launch. The editor is Zed's, drawn into a
        NucleantUI view; what it knows about the code comes from the app, in
        Swift.

        Things to try, in `shapes.py`:

        - Type a few letters: the list has Python's keywords and the names
          already in the file.
        - Type `for` or `class` and take the snippet. Tab goes from one place
          to fill in to the next.
        - Rest the pointer on a use of `area` or `Circle`: the line that
          defines it is shown.

        And in `problems.py`:

        - Rest the pointer on something underlined to read what the checker
          found. F8 goes to the next one. The strip under the editor lists
          them all.
        - On a line that ends in spaces, press command-period for a fix.

        Open another folder by passing it as the first argument.

        """

    static let shapes = """
        import math


        class Circle:
            def __init__(self, radius):
                self.radius = radius

            def area(self):
                return math.pi * self.radius ** 2


        class Rectangle:
            def __init__(self, width, height):
                self.width = width
                self.height = height

            def area(self):
                return self.width * self.height


        def total_area(shapes):
            return sum(shape.area() for shape in shapes)


        if __name__ == "__main__":
            shapes = [Circle(1), Rectangle(2, 3)]
            print(total_area(shapes))

        """

    /// One problem of each kind. Its trailing spaces are spelled out, so
    /// that no editor this file passes through takes them away.
    static let problems = [
        "# One of each thing ZedIDE's checker looks for.",
        "",
        "def scale(values, factor):",
        "    return [value * factor for value in values]" + "   ",
        "",
        "",
        "# TODO: say what happens to an empty list",
        "numbers = scale([1, 2, 3), 10)",
        "",
        "description = \"a line that goes on for rather longer than a hundred columns, "
            + "which is where this checker draws the line\"",
        "",
    ].joined(separator: "\n")

    static let main = """
        struct Point {
            x: f64,
            y: f64,
        }

        impl Point {
            fn distance(&self, other: &Point) -> f64 {
                let (dx, dy) = (self.x - other.x, self.y - other.y);
                (dx * dx + dy * dy).sqrt()
            }
        }

        fn main() {
            let origin = Point { x: 0.0, y: 0.0 };
            let corner = Point { x: 3.0, y: 4.0 };
            println!("{}", origin.distance(&corner));
        }

        """
}
