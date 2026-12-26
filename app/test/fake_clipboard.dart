import 'package:caney/testing.dart';

TestDesktopFiles? _current;

/// The clipboard of a test: caney's stand-in, so that nothing a test copies reaches the system's clipboard, and what
/// the app wrote is read from it.
TestDesktopFiles get clipboard => _current!;

/// Puts the stand-in in place; a test that makes its own binding (an integration test) calls this itself.
void installClipboard() => _current ??= TestDesktopFiles();

/// Takes the stand-in away.
void removeClipboard() {
  _current?.dispose();
  _current = null;
}
