import 'dart:async';
import 'dart:io';
import 'dart:ui' as ui;

import 'package:caney/caney.dart';
import 'package:caney/testing.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/browsers.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/start.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';
import 'memory_store.dart';

/// A main window that keeps what was asked of it.
class _Main implements MainWindowHandle {
  @override
  final ValueNotifier<bool> shown = ValueNotifier(true);
  var raised = 0;
  @override
  MainClosing closing = MainClosing.hides;
  @override
  bool minimizeHides = false;
  @override
  String title = 'Guácara';
  @override
  void setTitle(String title) => this.title = title;

  @override
  void show() => shown.value = true;
  @override
  void hide() => shown.value = false;
  @override
  void minimize() {}
  @override
  Future<bool> raise({String? token}) async {
    raised++;
    shown.value = true;
    return true;
  }
}

class _Windows extends AppWindowList {
  @override
  final _Main main = _Main();
  @override
  bool get available => false;
  @override
  AppWindowHandle? open(WindowRequest request) => null;
}

const _pair = BrowsersQuestion(
  id: 1,
  kind: BrowsersQuestionKind.pair,
  browser: 'Chrome on Windows',
  code: '402 917',
);

const _asked = SharingQuestion(
  id: 7,
  wants: SharingQuestionWants.read,
  machine: 'laptop',
  vault: 'personal',
  item: 'mail',
  title: 'Mail',
  fields: ['password'],
  privateKey: false,
);

void main() {
  late FakeCore core;
  late TestTray tray;
  late _Windows windows;
  final starts = StreamController<SecondStart>.broadcast();

  setUp(() {
    tray = TestTray();
    windows = _Windows();
    core = FakeCore()
      ..add('personal', password: 'right', unlocked: true)
      ..add('work', password: 'right');
  });
  tearDown(() => tray.dispose());

  Future<void> start(
    WidgetTester tester, {
    String settings = '{"browsers": true}',
  }) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      WindowsHost.wrap(
        App(
          open: (name) => MemoryStore({'settings': settings}, name),
          start: () async => core,
          starts: starts.stream,
          login: LoginStart(app: 'a.test', name: 'A'),
        ),
        windows: windows,
      ),
    );
    // The drawings are read from the app's files.
    for (var i = 0; i < 20 && !tray.there; i++) {
      await tester.runAsync(
        () => Future<void>.delayed(const Duration(milliseconds: 20)),
      );
      await tester.pumpAndSettle();
    }
    expect(tray.there, isTrue);
  }

  Future<void> polled(WidgetTester tester) async {
    await tester.pump(BrowserLink.every);
    await tester.pumpAndSettle();
  }

  testWidgets('the menu opens the app, locks every vault and ends it', (
    tester,
  ) async {
    await start(tester);
    expect(tray.look!.tooltip, 'Guácara: 1 vault open');
    expect(tray.openMenu().lines, [
      'Open Guácara',
      'Quick search',
      'Lock all',
      'Settings',
      '-',
      'Quit Guácara',
    ]);
    tray.openMenu().choose('Lock all');
    await tester.pumpAndSettle();
    expect(tray.look!.tooltip, 'Guácara: locked');
    expect(tray.openMenu().lines, contains('(Lock all)'));

    tray.click();
    expect(windows.main.raised, 1);
    tray.openMenu().choose('Settings');
    await tester.pumpAndSettle();
    expect(windows.main.raised, 2);
    expect(find.text('Lock the vaults'), findsOneWidget);
    tray.openMenu().choose('Quick search');
    await tester.pumpAndSettle();
    expect(windows.main.raised, 3);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyA);
    final typing = FocusManager.instance.primaryFocus?.context;
    expect(typing?.findAncestorWidgetOfExactType<EditableText>(), isNotNull);
  });

  testWidgets('a browser brings the window, a machine only marks the icon', (
    tester,
  ) async {
    core.sharedWith(machines: const SharingMachines(on: true));
    await start(tester);
    core.sharedWith(question: _asked);
    await polled(tester);
    expect(tray.look!.tooltip, 'Guácara: a question waits for you');
    // The icon says no more than that: anybody at the screen reads it.
    final lines = tray.openMenu().lines.join();
    expect(lines, contains('a question waits'));
    expect(lines, isNot(anyOf(contains('Mail'), contains('laptop'))));
    expect(windows.main.raised, 0);

    core.linkWith(question: _pair);
    await polled(tester);
    expect(windows.main.raised, 1);
  });

  testWidgets('a later start brings the window, but not the one at sign-in', (
    tester,
  ) async {
    await start(tester);
    Future<bool> again(List<String> args) async {
      var taken = false;
      starts.add(
        SecondStart(
          args: args,
          folder: '',
          take: () async => taken = true,
          refuse: (_) {},
        ),
      );
      await tester.pumpAndSettle();
      return taken;
    }

    expect((await again(const []), windows.main.raised), (true, 1));
    expect((await again(['--background']), windows.main.raised), (true, 1));
    // These windows have no small one.
    expect((await again([quickWord]), windows.main.raised), (true, 2));
  });

  testWidgets('the key in every program is asked for once it is chosen', (
    tester,
  ) async {
    final system = TestAnywhereKeys();
    addTearDown(system.dispose);
    await start(tester);
    expect(system.asked, isEmpty);
    await tester.pumpWidget(const SizedBox());

    await start(tester, settings: '{"keys": {"quick": "Ctrl+Alt+Space"}}');
    await tester.pumpAndSettle();
    expect(system.asked, ['quick']);
    system.press('Ctrl+Alt+Space');
    await tester.pumpAndSettle();
    expect(windows.main.raised, 1);
  });

  testWidgets('the icon tells its three states by their shape', (tester) async {
    await start(tester);
    Future<List<int>> painted() async {
      final recorder = ui.PictureRecorder();
      tray.look!.paint(
        Canvas(recorder),
        const Size.square(16),
        Brightness.dark,
      );
      final picture = recorder.endRecording();
      final pixels = await tester.runAsync(() async {
        final image = await picture.toImage(16, 16);
        final bytes = await image.toByteData();
        image.dispose();
        return bytes;
      });
      picture.dispose();
      final rgba = pixels!.buffer.asUint8List();
      return [for (var i = 3; i < rgba.length; i += 4) rgba[i]];
    }

    int apart(List<int> a, List<int> b) => [
      for (var i = 0; i < a.length; i++)
        if ((a[i] - b[i]).abs() > 128) i,
    ].length;

    final open = await painted();
    tray.openMenu().choose('Lock all');
    await tester.pumpAndSettle();
    final locked = await painted();
    core.linkWith(question: _pair);
    await polled(tester);
    final asks = await painted();
    expect(open.where((alpha) => alpha > 128), isNotEmpty);
    expect(apart(open, locked), greaterThan(12));
    expect(apart(locked, asks), greaterThan(12));
    expect(apart(open, asks), greaterThan(12));
  });

  test('one place is one place, however it is written', () {
    final folder = Directory.systemTemp.createTempSync('guacara-place-');
    addTearDown(() => folder.deleteSync(recursive: true));
    final file = File('${folder.path}/guacara.cfg')..writeAsStringSync('');
    final other =
        '${folder.path}/../${folder.uri.pathSegments[folder.uri.pathSegments.length - 2]}/guacara.cfg';
    expect(placeOf(other), placeOf(file.path));
    expect(placeOf(null), isNull);
    expect(configFrom(['--config=a', 'b']), 'a');
    expect(configFrom(['--config', 'b']), 'b');
    expect(configFrom(['--config']), isNull);
  });
}
