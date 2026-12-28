# Summon QuickRef

While QuickRef is running, press **Control+Option+Space** on macOS or **Ctrl+Alt+Space** on Linux/X11. From another app, this brings QuickRef forward and focuses a fresh search across all installed docsets. Type immediately, then press Enter to open a result or Esc to dismiss the picker. When QuickRef already has focus, the same shortcut hides the app on macOS or minimizes its window on X11 without navigating away from the current page.

On **macOS**, **⌘W** or the red close button closes the window without quitting. Click QuickRef in the Dock or choose **File → Show QuickRef** (**⌘N**) to reopen it. **Control+Option+Space** also reopens it with the search field focused. **⌘Q** quits and releases the shortcut. On **Linux**, closing the last window quits QuickRef.

The shortcut does not launch a stopped copy. To skip registration, set `QUICKREF_DISABLE_GLOBAL_SHORTCUT=1` in QuickRef's launch environment before starting it.

## macOS menus

Use **⌘,** for Settings, **⌘M** to minimize, **⌘H** to hide QuickRef, **⌥⌘H** to hide other apps, and **⌃⌘F** to toggle full screen. The Edit menu targets the focused text field. **View → Command Palette…** (**⇧⌘P**) and **Help → QuickRef Help** (**⇧⌘/**) list QuickRef commands and shortcuts.

## If nothing happens

- The shortcut is fixed. Another app, a system shortcut or another copy of QuickRef may already own it. Registration errors are reported on standard error and do not prevent startup. Free the shortcut and restart QuickRef, or focus the window yourself and use **⌘L** / **Ctrl+L**.
- Window managers can deny focus or leave a minimized window in the background. Check QuickRef's window for the open picker.
- **Wayland:** QuickRef does not register a global shortcut on its native Wayland backend. An X11 grab through XWayland is not a reliable desktop-wide shortcut either. You can bind a compositor action to focus the running app, then press **Ctrl+L**. For example, in the Sway config:

  ```text
  bindsym Ctrl+Mod1+space [app_id="^quickref$"] focus
  ```

  This binding only focuses the native Wayland window. It does not clear the query or open the picker by itself.
