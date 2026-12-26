import 'dart:async';

import 'package:flutter_test/flutter_test.dart';

import 'fake_clipboard.dart';

/// Every test in this folder runs with the fake clipboard in place.
Future<void> testExecutable(FutureOr<void> Function() testMain) async {
  setUp(installClipboard);
  tearDown(removeClipboard);
  await testMain();
}
