# Phase 7: the demo

A small code editor for a folder, built on NucleantZed as an outside app
would be. It is the counterpart of NucleantMonaco's `MonacoIDE`, and it is
where the language API is seen working. Done when it opens a folder, edits
and saves files, and shows completions, a snippet, a problem and a hover
that come from Swift.

## 7.1 A package of its own

`Examples/ZedIDE/`, with its own `Package.swift`, depending on NucleantZed
by path (`../..`) and on NucleantUI the way NucleantZed does. Nothing of
it is a target in the library's manifest.

## 7.2 What it is

- **Files:** a sidebar with the folder's text files, and a field for a new
  one.
- **Tabs:** one per open file, a dot while it has unsaved changes.
- **The editor:** `ZedEditorView`, filling the rest.
- **Menu commands:** save, save all, revert, close tab, font bigger and
  smaller.
- **Problems:** a strip under the editor listing the current file's
  diagnostics; clicking one goes to it.
- **Status bar:** the caret's line and column, the language, the count of
  problems.

With no folder given it opens a sample project it writes to Application
Support, as MonacoIDE does: a few Python, Swift and Markdown files.

## 7.3 The model

`@MainActor @Observable final class Workspace`: the folder, its files, the
open tabs, which one is active, which have unsaved changes. It holds the
`ZedEditor`. Views take it as a plain `let`. A file on disk and an open
tab are small structs inside it.

## 7.4 What it supplies to Zed

Written in the demo, to show the API and not to be a language server:

- **Completions:** the words already in the file, plus a keyword list per
  language.
- **Snippets:** a handful per language (`def`, `class`, `for`, `if`,
  `func`, `struct`).
- **Diagnostics:** a small checker run a moment after each edit: a line
  over 100 columns (a warning), trailing whitespace (a hint), `TODO` (an
  information), unbalanced brackets (an error).
- **Hover:** over a word defined in the file (`def name`, `func name`),
  the line that defines it.
- **Code action:** on a trailing-whitespace hint, "remove trailing
  whitespace".

## 7.5 Done when

- `swift run ZedIDE` in `Examples/ZedIDE` opens the sample project.
- A file is edited, saved, and is changed on disk.
- Each of 7.4's five is seen once, as a picture read back from the window
  or by a person.
- The repo's README shows the few lines it takes to put an editor in a
  view, says what is not done, and says what the licence means.
