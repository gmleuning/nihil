# nihil

A small tabbed text editor for Windows, modelled on Windows Notepad. It keeps what Notepad does well (a bare window, tabs, never losing unsaved text, and its way of showing Markdown) and fixes the few things that get in the way: Markdown that renders oddly, settings that cannot be changed, a find and replace that cannot handle line breaks, and a session you cannot see.

This README is a specification for an app that does not exist yet. It describes how the app must behave, not how it is built. No design choices are left open at the moment.

Decided so far (December 16, 2026):

- The name is nihil.
- Open and save dialogs show `.txt` and `.md` together.
- Every tab is a real file in a session folder split into `open` and `shut`, kept forever. `shut` is a flat dump and is never sorted.
- nihil opens on a start page that lists the session folder; it replaces the old session manager window.
- Markdown is shown the way Notepad shows it.
- New notes are `.md` files called "Untitled" until their first line is written, then named by its first words. You rename a note by typing over its name above its text.
- A file opened from elsewhere gets a working copy in `open` that holds its unsaved changes.
- nihil reads the session folder when it starts, not while it runs.
- The session folder's location is a setting, and Google Drive is an acceptable place for it. On first start, nihil asks where to put it.
- nihil is not meant for big files. Anything over 10 megabytes opens with a warning and an offer to open it in Windows Notepad instead.
- Find works across all open tabs; replace works in the current tab only.
- No spell check.
- Every action has a keyboard shortcut, and every shortcut can be changed.
- The settings file is written in TOML.
- nihil is a native Windows app built on RichEdit, the text control Notepad itself uses, and written in Rust (section 12).
- nihil can be chosen as the default app for `.txt` and `.md` files and appears in Windows' Default apps list and Open with menu (section 6.1).
- The status bar shows a word count or a character count, whichever you choose. It counts only the text you read, not Markdown marks.
- Notepad's formatting toolbar stays. Its styles menu lists H1, H2, H3, H4, Quote and Body, plus any styles you add, and every style has a shortcut (section 7.3).
- Headings can be folded to hide the section under them, from the first version (section 7.4).

---

## 1. Why this exists

Windows Notepad is the everyday scratchpad: quick notes, pasted text, drafts, lists, half-finished paragraphs. Three things make it work:

1. **The interface is almost nothing.** A text area, tabs, a menu, a status bar.
2. **Tabs.** Many notes open side by side in one window.
3. **Unsaved text survives.** Close the window, restart the computer, and every tab comes back with its contents. Years of notes without a single loss.

It also matters that it is light: it opens instantly and does not take much memory.

What gets in the way:

- Its Markdown display is a little off. Headings render too large, and there is no way to change how anything looks.
- Its settings are a fixed panel. You can change what Microsoft exposes and nothing else.
- Find and replace cannot find or replace line breaks.

The goal is not a better Notepad with more features. It is the same Notepad with those three problems removed, and if anything with less in it.

## 2. What Windows Notepad does now (checked December 2026)

This section records the current behaviour of Windows 11 Notepad so the specification below is built on fact. Sources are listed at the end.

**Engine.** Microsoft's math-in-office blog (February 2022) says the Windows 11 Notepad "uses RichEdit", the text control built into Windows, and that "large file performance needs more improvement."

**Tabs.** Notepad has had tabs since 2023. New files open as tabs in the same window by default.

**Session restore.** Since late 2023, Notepad "will automatically restore previously open tabs as well as unsaved content and edits across those open tabs" and lets you close the window "without any interrupting dialogs" (Microsoft's own announcement). A setting chooses between continuing the previous session and starting a new one. Closing a single tab that holds unsaved changes still asks whether to save or discard. Microsoft does not document where or how the session is stored. Community answers on Microsoft's question-and-answer site place it in opaque `.bin` files in `TabState` and `WindowState` folders inside the Notepad package's `LocalState` folder. Nothing official describes how it behaves after a crash or power loss.

**Markdown.** Since spring 2025 Notepad has "lightweight formatting" built on Markdown: headings, bold, italic, links and lists, later strikethrough and nested lists (Notepad version 11.2512.10.0, January 2026), and tables added through the toolbar according to later reporting. A toggle in the View menu and the status bar switches between the formatted view and the raw syntax. Formatting is on by default and can be switched off entirely. Formatted text is kept only if the file is saved as `.md`. Microsoft publishes no list of the syntax it supports; its own question-and-answer site says to test it by trying the toolbar. Reviewers found that "clear formatting" leaves escape characters behind and that pasting carries formatting into some tabs and not others. I found no setting that changes heading size or any other style: the only Markdown setting is on or off.

**Settings.** The settings panel covers theme (light, dark or follow the system), font family, style and size, word wrap, whether to continue the previous session, spell check, autocorrect, formatting on or off, and the artificial intelligence features (Write, Rewrite, Summarize), which need a Microsoft account. Settings live inside the app's own panel; there is no file you can read or edit.

**Find and replace.** The dialog offers match case and wrap around. It has no regular expressions and no way to type a line break or tab into the search or replacement.

**Memory.** Windows Central reported in January 2026 a Task Manager screenshot showing the Windows 11 Notepad at about 52 megabytes against about 2 megabytes for the old Notepad; the figure came from a developer and was not independently checked. In July 2026 Microsoft acknowledged that Windows 11's own apps use a lot of memory and tied a fix to its interface framework, without naming Notepad.

## 3. Design principles

1. **Do less.** Every feature has to earn its place against the cost of being there. When in doubt, leave it out.
2. **Stay light.** Fast to open, small in memory, no background processes when closed.
3. **Never lose text.** Text typed into the app is on disk within a second or two, whatever happens next.
4. **The file is what you typed.** The app never rewrites, escapes or reformats the characters in a file. Markdown display is a way of looking at the text, never a change to it.
5. **Everything changeable is in one readable file.** No hidden settings, no registry entries, no account.
6. **Nothing leaves the computer.** No network access, no telemetry, no sign-in, no artificial intelligence features, no update checks unless asked.
7. **Free.** No paid tier, no subscription, nothing held back.

## 4. Window and tabs

- One window holds any number of tabs. A second window is possible (as in Notepad) but tabs are the normal way of working.
- Opening a file from Explorer or the command line adds a tab to the existing window rather than starting a new copy of the app. If the file is already open, that tab is brought forward instead of opening it twice.
- A tab shows the file name. For a new note, which is itself a file in the session folder (section 5), it shows that file's name without the date part, so tabs stay readable.
- A tab holding a file from elsewhere on disk shows a mark when it has changes not yet saved to that file. Notes in the session folder need no mark, because they are saved as you type (section 5).
- Tabs can be reordered by dragging. Right-click a tab and choose another open tab under **Show side by side with** to pair them in one window; the two editors appear in left and right panes. Ctrl+Alt+V pairs the active tab with the next tab, or unpairs it. The pair is saved with the session, and **Stop showing side by side** returns to one editor. Drag a tab beyond its window to detach it into a new window; the old window remains open, showing the start page if that was its last tab.
- **Keyboard shortcuts for everything.** Every action in nihil can be done from the keyboard: every menu item, every button (including the start page and each of its actions), every find and replace option, switching Markdown display, opening the settings file, and moving, shutting and reopening tabs. No action is reachable only with the mouse.
- Notepad's own shortcuts are the defaults, so nothing has to be relearned: Ctrl+N new tab, Ctrl+W close tab, Ctrl+Tab and Ctrl+Shift+Tab to move between tabs, Ctrl+S, Ctrl+Shift+S, Ctrl+F, Ctrl+H, Ctrl+G, Ctrl+Z and Ctrl+Y, Ctrl+plus and Ctrl+minus for zoom.
- Every shortcut can be changed, removed or added in the settings file (section 9). An action can have more than one shortcut. If two actions are given the same shortcut, nihil says which ones clash when the settings file is saved and keeps the last working shortcuts for both.
- The status bar shows line and column, a count, encoding and line-ending style, as Notepad does, and can be hidden.
- **Word or character count.** The count in the status bar shows either words or characters, as you choose. The choice is a setting, and an action with its own shortcut switches between them; clicking the count does the same. The count can also be turned off. When text is selected, the count is for the selection. Words are runs of text between spaces and line breaks, so Korean is counted by its spaced word units. Markdown marks (such as `#`, `**`, `>` and link addresses) are not counted, in either view: the count is of the text you would read in the formatted view. In a tab shown as plain text, every character counts.
- **Open and save dialogs** show `.txt` and `.md` files together by default, so neither type has to be picked from a list first. Other types remain available through "All files".
- **Start page.** nihil opens on a start page in the main window, not on a note. It also shows when the last tab closes, and from the logo at the left of the tab strip, the button beside the settings gear, or Ctrl+Shift+M. It lists every note in the session folder in two groups: open (in tab order) and shut (most recently shut first), with when each was last edited and, for a working copy, the file it belongs to. Clicking an open note goes to its tab; the X beside it shuts it (moves it to `shut`). Clicking a shut note reopens it; the bin beside it deletes it for good, after asking. It also has New note and Open folder. It is a view of the session folder, not a separate store: whatever it shows is what is on disk. From the keyboard: arrows to choose, Enter to open, Delete to shut, Shift+Delete to delete, Ctrl+E for the folder, Escape back to the last tab.

## 5. Never losing text: the session folder

This is the most important part of the app and the part that must be most carefully built and tested.

### 5.1 Every tab is a file

nihil works like Obsidian in one respect: there is no hidden session store. Every note is an ordinary file, created and saved automatically in a session folder.

- The session folder has two subfolders, `open` and `shut`.
- `open` holds one file for each tab currently open. Looking at it in Explorer shows the open tabs as files.
- `shut` holds every note whose tab has been closed. It is a flat dump: nihil never sorts it into subfolders.
- Pressing Ctrl+N creates a new file in `open` at once, before anything is typed. A note never exists only in memory.
- **New notes are `.md` files**, so they open in Markdown display.
- **New notes are called `Untitled.md`** (`Untitled 2.md` and so on if that is taken) until their first line is written. Then they take their name from that line, for example `shopping list.md`: its first words, cut to a set length (a setting), with characters that Windows does not allow in file names left out. This happens once, when the first line is first written (after a pause in typing, never on every key); after that the name stays put while you edit. There is no date in the name. Notes named by date and time by earlier versions keep their names; one that is still only a date and time is treated as untitled.
- **The note's name sits above its text, as in Obsidian.** Opening a new tab focuses the name and selects “Untitled”, ready to type a title; press Enter or click away to commit the rename, or Escape to restore the old name. A name Windows can't use (empty, with `< > : " / \ | ? *`, ending in a dot or space, or a device name such as CON) or one another note in `open` or `shut` already has turns red, the status bar says why, and the file keeps its old name. For a file from elsewhere the name is shown but can't be changed there; use Save as. Ctrl+S on a note writes it at once and does not rename it. (For a file from elsewhere, Ctrl+S saves the original instead; section 5.5.)
- Closing a tab moves its file from `open` to `shut`. Nothing asks whether to save, because nothing is lost.
- Reopening a shut note (from the start page, or Ctrl+Shift+T for the most recently shut) moves it back to `open`.
- Notes are never deleted automatically. They can stay forever; plain text is small enough that years of notes take negligible space, and every note ever written stays recoverable. Deleting is something you do yourself, on the start page or in Explorer.
- One small index file in the session folder records tab order, which tab was active, cursor and scroll positions, which headings are folded, and window size and position. If the index is lost or damaged, nihil rebuilds the session from the files in `open` (one tab per file, ordered by last edit), so the index is a convenience, never the only copy of anything.

### 5.2 When it is written

- Changes are written to the note's file after a short pause in typing (for example one second), and in any case at least every few seconds during continuous typing. Both intervals are in the settings file.
- Closing the window, closing a tab, switching tabs and Windows shutting down all force an immediate write.
- Writing never blocks typing. A slow disk or a large file must not cause a visible pause.

### 5.3 How it is written, so that a crash or power loss cannot corrupt it

- Each write goes to a temporary file beside the note, is flushed to disk, and then replaces the note in one step (write, flush, rename). A crash in the middle leaves the previous version intact.
- On start, a leftover temporary file newer than its note is offered as the recovered version rather than discarded.
- If the last step fails (another program is holding the note, for example), the temporary file is kept until a later try succeeds, so the newest text is on disk either way.
- A crash is recorded in `crash.log` beside the settings file: the time, the build and the place in the code, never any text from a note.
- If a note cannot be read on start, nihil opens everything else, says which note could not be opened, and leaves the file where it is.

### 5.4 Where the session folder lives

- **On first start, nihil asks.** Before the first window opens, it asks where to put the session folder. It suggests a folder in your user profile and, if Google Drive for desktop is installed, a folder in Google Drive, and lets you pick any other folder. Nothing is created until you answer. The answer is written to the settings file.
- The location is set in the settings file and can be changed at any time. Changing it takes effect at the next start; nihil does not move existing notes itself.
- The location may be inside Google Drive (through Google Drive for desktop), so that notes follow you between computers. In that case a note changed on another computer is treated like any file changed on disk (section 5.6), and nihil never overwrites the other computer's version. Google Drive can keep files online only until they are opened, so nihil must wait for a file to arrive rather than treat it as missing.
- It must not be inside Windows' own temporary folder. Storage Sense, once switched on, "will clean up unnecessary temporary files" there (Microsoft's support page), which would delete notes meant to last forever.
- If the session folder is on a drive that is missing at start (for example a cloud drive that has not mounted yet), nihil waits briefly, then opens read-only with a clear notice rather than starting an empty session.

### 5.5 Files that live elsewhere

A tab can also hold a file from anywhere on disk (opened from Explorer or the open dialog). That file is saved where it lives, with Ctrl+S, using the same safe write, flush, rename method and keeping its encoding and line endings (section 6).

- **Working copy in `open`.** Opening such a file puts a working copy of it in `open`, named after the original file (with a number added if that name is taken). The working copy is written as you type, exactly like a note, so unsaved changes to the original are never lost. The original itself is only changed when you save.
- The index records which original each working copy belongs to, so the tab shows the original's name and path.
- Closing the tab moves the working copy to `shut`, like any note. Nothing asks whether to save the original first, because the working copy holds every change; if the original was not saved, the start page says so for that shut note.
- Files that trigger the large-file warning (section 5.6) and are opened in nihil anyway get no working copy.

### 5.6 Edge cases that must be handled

- **Many tabs.** Hundreds of restored tabs must not slow the start. Only the active tab's text is loaded at start; the others load when first shown. Memory grows with what is open and viewed, not with how many tabs exist.
- **Very large files.** nihil is not meant for big files. Above 10 megabytes (the default, changeable in the settings file), nihil does not open the file straight away. It shows a warning with the file's size and three choices: open it in nihil anyway, open it in Windows Notepad instead, or cancel. If opened in nihil, the file is never copied into the session folder (the file itself is the copy), and Markdown display and word wrap are off for that tab. Even then the window must not freeze.
- **A file changed on disk.** If a file open in a tab is changed by another program and the tab has no unsaved changes, the tab reloads silently and says so in the status bar. If the tab does have unsaved changes, nothing is overwritten: the app shows a notice offering to reload (discarding the tab's changes), keep the tab's version, or open the disk version in a new tab to compare.
- **A note changed on disk while it is being edited.** nihil compares the note's file with what it last read or wrote just before every write, and does not write over a change it has not seen; it asks, as above. When there is no time to ask (the tab or nihil is closing), the tab's text goes to `name (this tab's version).md` and both versions are kept.
- **A file emptied on disk.** If another program leaves the file empty, nihil asks before it empties the tab, even if the tab has no changes of its own.
- **The file was moved, renamed or deleted.** The tab keeps its text, is marked as having no file on disk, and saving asks where to save.
- **The file is on a drive that is not available** (unplugged disk, offline cloud drive, network folder). The tab keeps its text and its file path, and saving retries or asks for a new location.
- **Two windows editing the same session.** Each window owns its own tabs; the index records which window each tab belongs to so that neither overwrites the other.
- **Changes made in Explorer.** nihil reads the session folder when it starts and does not watch it while running. A file you add to `open` becomes a tab at the next start; a file you move from `open` to `shut` stays shut at the next start. While nihil is running, a note that is open in a tab and is changed by another program is handled as a file changed on disk (above). If you delete the file of a note that is open in a tab, nihil keeps the tab's text and writes the file again at the next save, so the note is not lost. nihil never overwrites or deletes a note because of what it finds in the folder.
- **Two copies of the app started at once.** The second copy hands its files to the first and exits, so there is only ever one writer to the session folder.
- **Windows restarting for updates.** The app writes everything when Windows signals shutdown and asks to be restarted with the session, as Notepad does.

## 6. Files, encodings and line endings

- New notes are saved as UTF-8 without a byte order mark unless the settings file says otherwise.
- Existing files keep their encoding, byte order mark and line-ending style (Windows carriage return plus line feed, or Unix line feed) exactly as found. The status bar shows both and lets you change them for a tab.
- Files whose encoding cannot be detected open as UTF-8 with a notice, and are never silently converted.
- Korean and other text entered through an input method editor must work correctly everywhere text is typed, including the find and replace boxes, with the composing syllable shown in place.
- A note is never restyled while a syllable is being composed; the styling waits until it is finished. Restyling selects text, and an unfinished syllable replaces whatever is selected.
- Pasting always inserts plain text. (Notepad's paste sometimes carries formatting; nihil never does.)
- Mixed scripts, right-to-left text and long lines without breaks display correctly.

### 6.1 Default app and Open with

nihil must be easy to find and choose in Windows, as Notepad is. Windows only lists an app as a possible default if the app registers itself; a program that is simply copied to a folder does not appear in Settings > Apps > Default apps, which is the usual reason a program cannot be found there.

- **nihil registers itself with Windows** when it is installed, and again from a "Register with Windows" action (with its own shortcut, like every action) in case the program is moved or the registration is lost. Registration is per user, so it needs no administrator rights.
- **What it registers**, following Microsoft's documentation for Default Programs and Open with:
  - its own file type entries (program identifiers) for `.txt`, `.md` and `.markdown`, each with nihil's icon and the command that opens the file in nihil;
  - its "capabilities": a name, a description and the list of file types it can open, recorded under the user's registered applications. Without the description, Windows leaves an app out of the Default apps list;
  - an entry under each of those file types' Open with lists, so nihil appears in Explorer's Open with menu;
  - an entry for `nihil.exe` with its supported file types and friendly name, so it shows by name in the Open with dialog.
- **The file types are a setting.** `.txt`, `.md` and `.markdown` are the defaults; others (for example `.log` or `.ini`) can be added and are registered at the next "Register with Windows".
- **nihil never makes itself the default on its own.** Since Windows 8 apps cannot change a user's defaults; the choice is yours, in Settings or with "Always use this app" in Open with. nihil offers an "Open Default apps" action that opens Windows Settings directly at nihil's own page there.
- **Uninstalling removes every registry entry nihil wrote**, and nothing else. A file type whose default was nihil goes back to Windows choosing.
- **Opening from Explorer** with nihil as the default adds a tab to the running window (section 4) and makes a working copy in `open` (section 5.5).

## 7. Markdown

### 7.1 Follow Notepad's model

nihil shows Markdown the way Notepad does:

- A **formatted view**, in which you type and edit directly, with headings, emphasis, lists, links and tables shown as such and the marks (`#`, `**` and so on) out of sight.
- A **syntax view**, which shows the raw characters.
- A switch between the two in the View menu and in the status bar, per tab.
- Markdown display applies to `.md` files and to any other extensions listed in the settings file. Plain `.txt` files are shown as plain text unless switched for that tab. Markdown display can be turned off entirely.
- Links open with Ctrl+click, as in Notepad.

### 7.2 What nihil does differently

- **Heading sizes are set in the settings file**, each level separately, and can all be set to the size of body text. The default should be modest, not Notepad's oversized first-level heading. Every other visual property of the formatted view (weight, colour, spacing) is likewise set in the settings file.
- **The file is always plain, standard Markdown.** Editing in the formatted view must never insert escape characters or rewrite syntax the user did not ask to change. (Notepad's "clear formatting" leaves backslashes behind, according to gHacks' testing.) Switching to the syntax view and back must not change a single character.
- **Supported syntax is listed and tested**, not left to be discovered: headings, bold, italic, strikethrough, links, inline code and code blocks, block quotes, ordered and unordered lists with nesting, task-list checkboxes, tables, horizontal rules.
- **Unsupported syntax is left alone.** Footnotes, Obsidian's `[[wiki links]]`, callouts and front matter are shown as plain text in both views and never altered, so nihil never breaks a file that Obsidian or Typora also opens.
- **Pasting is plain text**, always.
- Large files fall back to plain display (section 5.6).

An editable formatted view is the hardest part of nihil to build well, and it is the main reason for the technology choice (section 12).

### 7.3 Formatting toolbar and styles

- **Notepad's formatting toolbar is kept**, with the same kind of controls: a styles menu, bold, italic, bulleted and numbered lists, link, and clear formatting. (Notepad's own styles menu lists Title, Subtitle, Heading, Subheading, Section, Subsection and Body, according to Windows Central.) The toolbar can be hidden; that is a setting. Clear formatting removes Markdown marks without leaving escape characters behind (section 7.2).
- **The styles menu lists H1, H2, H3, H4, Quote and Body**, in that order, then any styles you add. A style applies to the paragraph the cursor is in, or to every paragraph in the selection. Body removes heading and quote marks.
- **A style is a name and the Markdown it writes** at the start of the line: H1 to H4 write `#` to `####`, Quote writes `>`, Body writes nothing. Because the file is always plain Markdown, a style can only be something Markdown can store. You can add styles such as H5, H6, a bulleted, numbered or task list, or a code block, with your own name and place in the menu. You cannot add a look that Markdown has no way to write, such as a coloured paragraph, because it would be lost on saving. How each Markdown element looks is set separately in the settings file (section 9).
- Styles are listed in the settings file, the six built-in ones included, so any of them can be renamed, reordered or removed:

  ```toml
  [[styles]]
  name = "H5"
  markdown = "#####"
  shortcut = ["Ctrl+Alt+5"]
  ```

- **Every style has a shortcut**, which can be changed like any other (section 4). Proposed defaults: Ctrl+Alt+1 to Ctrl+Alt+4 for H1 to H4, Ctrl+Alt+Q for Quote and Ctrl+Alt+0 for Body. They avoid Notepad's own shortcuts (Ctrl+0 resets zoom). On keyboard layouts where Ctrl+Alt acts as AltGr and types characters (many European layouts), these defaults would need changing.

### 7.4 Collapsible headings

An arrow beside each heading in the formatted view hides everything under it, up to the next heading of the same or a higher level. Folding changes only what is shown. The file is not touched.

How it works and what it must handle:

- **RichEdit can already hide text.** Since RichEdit 3.0, a run of characters can be marked hidden, and is then "not displayed" (Microsoft's CHARFORMAT2 documentation). A fold marks the section hidden and unfolding clears the mark, so no second text control or second copy of the text is needed.
- **Folding must not count as an edit.** Hiding text is a formatting change, which RichEdit would otherwise put on the undo list. RichEdit's Text Object Model can suspend undo while a fold is applied (`ITextDocument::Undo` with `tomFalse`, then `tomTrue`). Autosave must ignore folds too.
- **Find and go to line** must search folded text and unfold a section when the match or line is inside it. This applies to find across all tabs as well.
- **Moving the cursor, selecting and copying across a fold** need a defined behaviour and tests. The Microsoft pages I read do not say how RichEdit treats a cursor or selection that reaches hidden text, so this is checked in a small prototype before the rest of folding is built.
- **Editing a folded heading** (changing its level, deleting it, typing on it) changes what the fold covers. Editing a heading line unfolds its section.
- **Folds survive a restart** by being recorded per note in the session index (section 5.1).
- **Shortcuts** for fold or unfold the current section, fold all and unfold all, changeable like any other.
- Folding works in the formatted view only. The syntax view always shows everything, and files shown as plain text have no folding.

Folding is part of the first version. It is a moderate piece of work: much smaller than the editable formatted view (section 7.2), with no change to how files are saved, but it touches find, go to line, undo, cursor movement and the session index, and most of the effort is in testing those edge cases.

## 8. Find and replace

- One find bar (Ctrl+F) and one replace bar (Ctrl+H), shown at the top or bottom of the text without a floating dialog covering it.
- Options: match case, whole word, wrap around, and regular expressions. Each is a toggle and is remembered.
- **Line breaks and tabs.** Even without regular expressions, `\n` in the search or replacement means a line break and `\t` means a tab, so joining lines or splitting a list works without learning regular expressions. A literal backslash is typed as `\\`. This escape behaviour can be switched off in the settings file for anyone who searches for backslashes often.
- `\n` matches a line break whatever the file's line-ending style, and a line break inserted by a replacement uses the file's own style, so replacing never mixes line-ending styles in one file.
- With regular expressions on, patterns can span several lines, and the replacement can use captured groups (`$1` or `\1`).
- Pressing Shift+Enter in the find box inserts a real line break, so a multi-line search can also be pasted or typed directly.
- Before "replace all", the bar shows the number of matches. "Replace all" is one undo step.
- **Find across all tabs** (its own shortcut, for example Ctrl+Shift+F) searches every open tab with the same options, and lists each match with its tab and line; choosing a match goes to it. It does not search `shut`.
- **Replace works in the current tab only.** There is no replace across tabs.

## 9. Settings

- All settings live in one plain-text file that can be opened in the app itself (a menu item opens it in a tab).
- The file is complete: every setting is present with its default value and a short comment explaining it, so nothing has to be looked up. A fresh copy can be generated at any time.
- Saving the settings file applies the changes at once, without restarting. If the file has an error, the app keeps the last working settings, shows where the error is, and does not discard your edits to the file.
- There is no separate settings screen to keep in step with the file. (Whether to have one is not an open question; the file is the settings.)
- Settings that should exist from the start:
  - font family, size and line height, for body text and for code;
  - colours for light and dark mode, and whether to follow the Windows setting;
  - Markdown display on or off per extension, heading sizes per level, and other Markdown styles;
  - word wrap, tab width, and whether Tab inserts spaces;
  - default encoding and line-ending style for new notes;
  - autosave timing, location of the session folder, size above which a file triggers the large-file warning;
  - whether opening a file adds a tab or a new window;
  - status bar shown or hidden, and whether its count shows words, characters or nothing;
  - formatting toolbar shown or hidden, and the styles menu: each style's name, the Markdown it writes, and its shortcuts;
  - how many characters of the first line go into a new note's name;
  - which file types nihil registers with Windows (section 6.1);
  - find and replace escape behaviour;
  - keyboard shortcuts: every action is listed by name with its shortcuts, including actions that have none by default, so any of them can be given one.
- **The file is TOML** (`settings.toml`). TOML was chosen because it has real lists, so an action can have several shortcuts (`find = ["Ctrl+F", "F3"]`); nested sections, so heading sizes and per-extension Markdown rules sit under their own headings (`[markdown.headings]`); true numbers and on/off values; and comments. It also has a written specification, so when the file has a mistake nihil can name the exact line and what is wrong with it. It still reads almost like INI for simple lines, so it stays easy to edit by hand in nihil itself.

## 10. Performance and memory targets

These are proposed numbers to measure against, not promises. The old Notepad (about 2 megabytes) and the current one (reported at about 52 megabytes) are the reference points.

- **Start:** the window appears with text visible in under a quarter of a second on a typical laptop, with a restored session of 20 tabs.
- **Memory:** under about 20 megabytes with one empty tab; the total should grow roughly in proportion to the text actually loaded, not the number of tabs.
- **Typing:** no perceptible delay between key press and character, including in Markdown tabs and with a find bar open.
- **Large files:** a 10 megabyte text file opens and scrolls without the window freezing. Larger files are offered to Windows Notepad (section 5.6), so speed with them is not a goal.
- **Idle:** no processor use while nothing is happening; no background process left running after the window closes.

The memory target is one of the reasons nihil is built on RichEdit (section 12).

## 11. Not part of this app

- Artificial intelligence features of any kind.
- Accounts, cloud sync, sharing, telemetry, automatic update checks.
- Rich text, fonts per word, colours per word, images, embedded files.
- A file tree, vault, project or workspace. Obsidian already does that.
- Plugins or extensions.
- Printing beyond what Windows provides (may be added later only if missed).
- Any paid feature.
- Editing big files. Anything over 10 megabytes is offered to Windows Notepad.
- Spell check.
- Replace across tabs or across the session folder.
- Searching or organising `shut`. It is a dump; the start page and Explorer are the ways into it.

If a feature request does not fix one of the three problems in section 1 or protect the three things worth keeping, the default answer is no.

## 12. Technology: RichEdit and Rust

nihil is a native Windows app built on RichEdit, the text control built into Windows that Notepad itself uses, and written in Rust.

**Why.** Two requirements narrowed the choice more than anything else: the memory target (section 10) and Notepad's editable formatted view for Markdown (section 7). RichEdit is the closest route to Notepad's own behaviour, including formatted editing, and it is light and fast to start. Its known weak point is speed with large files (Microsoft's own blog says Notepad's "large file performance needs more improvement"); since files over 10 megabytes are offered to Windows Notepad, that weakness falls mostly outside what nihil has to do.

**Alternatives set aside.** Scintilla (the text engine behind Notepad++) is strongest with large files, which nihil no longer needs, and it cannot hide Markdown marks well, so its formatted view would be weaker than Notepad's. A web view (Tauri, on Windows' own WebView2) gives the easiest polished formatted view but uses as much memory as the current Notepad or more.

**Language: Rust.** Rust calls RichEdit and the rest of Windows through Microsoft's own Rust bindings (the `windows` crate). It gives memory use and start time close to C++, which keeps the memory target (section 10) within reach, and its compiler rules out whole classes of memory errors that cause crashes, which matters for an app whose first promise is never losing text. The cost is that there are fewer worked examples of RichEdit from Rust than from C++, so the RichEdit layer will need more of its own groundwork. C++ (the most code to write by hand) and C# with .NET (quickest to build, but its memory use and start time put the memory target at risk) were set aside.

**What this asks of the build.**

- **The Markdown layer is nihil's own code.** RichEdit knows bold, sizes and colours, not Markdown. nihil reads the Markdown, applies formatting for display, and writes plain Markdown back. This layer is where Notepad's escape characters and rewritten syntax come from, so it is the part to build most carefully.
- **The file on disk is always the Markdown text, never RichEdit's own format.** Formatting exists only on screen; nothing in RTF or any other rich format is ever saved.
- **Round-trip tests.** For every piece of syntax nihil supports (section 7), a test opens a file, shows it in formatted view, saves it without edits, and checks that the bytes are identical to the original. The same test runs for every syntax nihil does not support, which must come back untouched. These tests guard the promise that nihil never rewrites your syntax.
- **Large-file check at the 10 megabyte limit.** The performance targets (section 10) are measured with RichEdit at 10 megabytes, since that is the largest file nihil opens without a warning.

## Sources checked

- Microsoft, Math in Office blog: Windows 11 Notepad uses RichEdit (February 2022): https://devblogs.microsoft.com/math-in-office/windows-11-notepad/
- Microsoft Support: Manage drive space with Storage Sense: https://support.microsoft.com/en-us/help/5000679

- Microsoft, Windows Insider blog: tabs in Notepad (January 2023): https://blogs.windows.com/windows-insider/2023/01/19/tabs-in-notepad-begins-rolling-out-to-windows-insiders/
- Microsoft, Windows Insider blog: session state and autosave (August 2023): https://blogs.windows.com/windows-insider/2023/08/31/new-updates-for-snipping-tool-and-notepad-for-windows-insiders/
- Microsoft, Windows Insider blog: text formatting in Notepad (May 2025): https://blogs.windows.com/windows-insider/2025/05/30/text-formatting-in-notepad-begin-rolling-out-to-windows-insiders/
- Microsoft question-and-answer site: Markdown syntax in Notepad (December 2025 to June 2026): https://learn.microsoft.com/en-au/answers/questions/5648396/markdown-syntax-in-windows-notepad
- Microsoft question-and-answer site: Notepad session data location: https://learn.microsoft.com/en-us/answers/questions/3873612/windows-11-notepad-session-data-location
- gHacks: a closer look at Notepad's formatting options (July 2025): https://www.ghacks.net/2025/07/09/we-take-a-closer-look-at-notepads-formatting-options/
- Windows Forum: strikethrough and nested lists, version 11.2512.10.0 (January 2026): https://windowsforum.com/news/notepad-gains-markdown-strikethrough-nested-lists-and-streaming-ai-insiders.398097/
- Windows Central: Notepad features and settings (August 2024): https://www.windowscentral.com/software-apps/windows-11/10-features-you-probably-didnt-know-about-notepad-for-windows-11
- Techdows: find and replace in Notepad (November 2026): https://techdows.com/how-to-find-and-replace-text-in-notepad-on-windows-11.html
- Windows Central: legacy Notepad alternative and memory comparison (January 2026): https://www.windowscentral.com/microsoft/windows/legacy-notepad-github-alternative
- PCWorld: Microsoft on Windows 11 app memory use (July 2026): https://www.pcworld.com/article/3199779/microsoft-admits-its-windows-11-apps-hog-ram-a-fix-is-coming.html
- Microsoft Learn: Default Programs (registering capabilities, and why an app without a description is left out of the list): https://learn.microsoft.com/windows/win32/shell/default-programs
- Microsoft Learn: How to include an application in the Open with dialog box: https://learn.microsoft.com/windows/win32/shell/how-to-include-an-application-on-the-open-with-dialog-box
- Microsoft Learn: Application registration (the Applications key and supported file types): https://learn.microsoft.com/windows/win32/shell/app-registration
- Microsoft Learn: Managing default applications ("as of Windows 8 ... applications cannot change per-user default settings"): https://learn.microsoft.com/windows/win32/shell/vista-managing-defaults
- Microsoft Learn: Launch the Default Apps settings page (opening Settings at one app's page): https://learn.microsoft.com/windows/apps/develop/launch/launch-default-apps-settings
- Windows Central: getting started with Markdown in Notepad (the styles menu's entries): https://www.windowscentral.com/microsoft/windows-11/how-to-get-started-with-markdown-in-notepad-app-for-windows-11
- Microsoft Learn: CHARFORMAT2 structure (hidden text, RichEdit 3.0 and later): https://learn.microsoft.com/windows/win32/api/richedit/ns-richedit-charformat2w
- Microsoft Learn: ITextDocument::Undo (suspending and resuming undo): https://learn.microsoft.com/windows/win32/api/tom/nf-tom-itextdocument-undo
