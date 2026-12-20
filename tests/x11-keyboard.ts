import { dlopen, FFIType } from 'bun:ffi';

// WebDriver's synthesized keys can bypass GTK accelerators. Send real X events
// under the smoke test's Xvfb so the shortcut is tested with iframe focus.
export function pressReadingSizeShortcut(key: '+' | '-') {
  pressX11Keys(key === '+' ? ['Control_L', 'Shift_L', 'equal'] : ['Control_L', 'minus']);
}

export function pressX11Keys(chord: string[]) {
  const { ptr, i32, u32, u64 } = FFIType;
  const x11 = dlopen('libX11.so.6', {
    XOpenDisplay: { args: [ptr], returns: ptr },
    XCloseDisplay: { args: [ptr], returns: i32 },
    XStringToKeysym: { args: [ptr], returns: u64 },
    XKeysymToKeycode: { args: [ptr, u64], returns: u32 },
    XSync: { args: [ptr, i32], returns: i32 },
  });
  const xtest = dlopen('libXtst.so.6', {
    XTestFakeKeyEvent: { args: [ptr, u32, i32, u64], returns: i32 },
  });
  const display = x11.symbols.XOpenDisplay(null);
  if (!display) throw new Error('Could not open the smoke test X display');
  try {
    const codes = chord.map((name) => x11.symbols.XKeysymToKeycode(display,
      x11.symbols.XStringToKeysym(Buffer.from(`${name}\0`))));
    if (codes.some((code) => !code)) throw new Error('Could not map the native shortcut');
    for (const code of codes) xtest.symbols.XTestFakeKeyEvent(display, code, 1, 0);
    for (const code of codes.reverse()) xtest.symbols.XTestFakeKeyEvent(display, code, 0, 0);
    x11.symbols.XSync(display, 0);
  } finally {
    x11.symbols.XCloseDisplay(display);
    xtest.close();
    x11.close();
  }
}
