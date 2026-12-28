import 'package:caney/caney.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/browsers.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/questions.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';
import 'memory_store.dart';

/// Keeps what would be shown outside the window.
class _Notifier implements AppNotifier {
  final shown = <AppNotice>[];
  final _leave = ValueNotifier(NotifyLeave.given);

  @override
  ValueListenable<NotifyLeave> get leave => _leave;
  @override
  Future<NotifyLeave> ask() async => _leave.value;
  @override
  Future<bool> show(AppNotice notice) async {
    shown.add(notice);
    return true;
  }

  @override
  void withdraw(String id) {}
  @override
  Stream<String> get opened => const Stream.empty();
  @override
  String? get lastProblem => null;
  @override
  void dispose() {}
}

const _pair = BrowsersQuestion(
  id: 1,
  kind: BrowsersQuestionKind.pair,
  browser: 'Chrome on Windows',
  code: '402 917',
);

BrowsersQuestion _fill({
  int id = 2,
  String site = 'https://example.test',
  bool related = false,
  bool exposed = false,
}) => BrowsersQuestion(
  id: id,
  kind: BrowsersQuestionKind.fill,
  browser: 'Chrome on Windows',
  title: 'Mail',
  vault: 'personal',
  site: site,
  savedFor: const ['mail.example.org'],
  related: related,
  exposed: exposed,
);

void main() {
  late Map<String, String> kept;
  late FakeCore core;
  setUp(() {
    kept = {'settings': '{"browsers": true}'};
    core = FakeCore()..add('personal', unlocked: true);
  });

  Future<void> start(WidgetTester tester, {AppNotifier? notifier}) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      WindowsHost.wrap(
        App(
          key: UniqueKey(),
          open: (name) => MemoryStore(kept, name),
          start: () async => core,
          notifier: notifier,
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> openSettings(WidgetTester tester) async {
    await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
    await tester.sendKeyEvent(LogicalKeyboardKey.comma);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
  }

  /// The button of the settings called [text], wherever it stands on the page.
  Future<void> press(WidgetTester tester, String text) async {
    await tester.ensureVisible(find.text(text));
    await tester.pumpAndSettle();
    await tester.tap(find.text(text));
  }

  Future<void> polled(WidgetTester tester) async {
    await tester.pump(BrowserLink.every);
    await tester.pumpAndSettle();
    await tester.pump(questionSettles);
  }

  testWidgets('the link is off until it is turned on in the settings', (
    tester,
  ) async {
    kept.clear();
    await start(tester);
    expect(core.link.on, isFalse);
    await openSettings(tester);
    await tester.pumpAndSettle();
    expect(find.text('No browser is paired'), findsOneWidget);
    await tester.tap(find.text('Fill and save logins in a browser'));
    await tester.pumpAndSettle();
    expect(core.link.on, isTrue);
    expect(kept['settings'], contains('"browsers":true'));
    await tester.tap(find.text('Fill and save logins in a browser'));
    await tester.pumpAndSettle();
    expect(core.link.on, isFalse);
  });

  testWidgets('a pairing shows the code and is accepted or refused', (
    tester,
  ) async {
    await start(tester);
    expect(core.link.on, isTrue);
    core.linkWith(question: _pair);
    await polled(tester);
    expect(find.text('402 917'), findsOneWidget);
    expect(find.textContaining('Chrome on Windows'), findsOneWidget);
    await tester.tap(find.text('Pair'));
    await tester.pumpAndSettle();
    expect(core.answered, [(1, true)]);
    expect(find.text('402 917'), findsNothing);
  });

  testWidgets('Enter, which was pressed for something else, refuses', (
    tester,
  ) async {
    await start(tester);
    core.linkWith(question: _pair);
    await polled(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(core.answered, [(1, false)]);
  });

  testWidgets('a dialog dismissed is a refusal', (tester) async {
    await start(tester);
    core.linkWith(question: _fill());
    await polled(tester);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.pumpAndSettle();
    expect(core.answered, [(2, false)]);
  });

  testWidgets('a question that no longer waits takes its dialog with it', (
    tester,
  ) async {
    await start(tester);
    core.linkWith(question: _pair);
    await polled(tester);
    expect(find.text('Pair this browser?'), findsOneWidget);
    core.linkWith();
    await polled(tester);
    expect(find.text('Pair this browser?'), findsNothing);
    expect(core.answered, isEmpty);
    // The next one is asked as if nothing had been.
    core.linkWith(question: _fill(id: 3));
    await polled(tester);
    expect(find.text('Fill this login?'), findsOneWidget);
  });

  testWidgets('a filling says what is wrong with the page', (tester) async {
    await start(tester);
    core.linkWith(question: _fill(site: 'https://mail.example.org.evil.test'));
    await polled(tester);
    expect(find.text('https://mail.example.org.evil.test'), findsOneWidget);
    expect(find.text('mail.example.org'), findsOneWidget);
    expect(find.text('Mail'), findsOneWidget);
    expect(find.textContaining('not saved for this page'), findsOneWidget);
    expect(find.textContaining('not encrypted'), findsNothing);
    await tester.tap(find.text('Do not fill'));
    await tester.pumpAndSettle();

    core.linkWith(
      question: _fill(
        id: 4,
        site: 'http://www.example.org',
        related: true,
        exposed: true,
      ),
    );
    await polled(tester);
    expect(find.textContaining('not encrypted'), findsOneWidget);
    expect(find.textContaining('not saved for this page'), findsNothing);
    await tester.tap(find.text('Fill it'));
    await tester.pumpAndSettle();
    expect(core.answered, [(2, false), (4, true)]);
  });

  testWidgets('a paired browser is listed and removed', (tester) async {
    core.linkWith(
      paired: [
        BrowsersPairedItem(
          peer: 'noise:abc',
          name: 'Chrome on Windows',
          pairedAt: BigInt.from(1766750400),
        ),
      ],
    );
    await start(tester);
    await openSettings(tester);
    await tester.pumpAndSettle();
    expect(find.text('Chrome on Windows'), findsOneWidget);
    expect(find.textContaining('Paired 2025-12-2'), findsOneWidget);
    await press(tester, 'Remove');
    await tester.pumpAndSettle();
    expect(core.link.paired, isEmpty);
    expect(find.text('No browser is paired'), findsOneWidget);
  });

  testWidgets('the browsers are told what to start only by the button', (
    tester,
  ) async {
    await start(tester);
    await openSettings(tester);
    await tester.pumpAndSettle();
    expect(find.text('The browsers cannot start Guácara yet'), findsOneWidget);
    expect(core.setup.browsers, isEmpty);
    await press(tester, 'Set up');
    await tester.pumpAndSettle();
    expect(core.setup.browsers, hasLength(1));
    expect(find.text('The browsers can start Guácara'), findsOneWidget);
    await press(tester, 'Undo');
    await tester.pumpAndSettle();
    expect(core.setup.browsers, isEmpty);
  });

  testWidgets(
    'another copy the browsers start is named, not replaced unasked',
    (tester) async {
      core.setup = BrowserSetup(
        command: '/app/bin/guacara',
        browsers: [FakeCore.startedBy('/old/guacara')],
      );
      await start(tester);
      await openSettings(tester);
      await tester.pumpAndSettle();
      expect(find.text('Chrome: /old/guacara'), findsOneWidget);
      await press(tester, 'Use this copy');
      await tester.pumpAndSettle();
      expect(core.setup.browsers.single.program, '/app/bin/guacara');
    },
  );

  testWidgets('an app without the command says how to do it by hand', (
    tester,
  ) async {
    core.setup = const BrowserSetup(browsers: []);
    await start(tester);
    await openSettings(tester);
    await tester.pumpAndSettle();
    expect(find.textContaining('guacara native install'), findsOneWidget);
    expect(find.text('Set up'), findsNothing);
  });

  testWidgets('a login saved by a browser is listed at once', (tester) async {
    await start(tester);
    expect(find.text('example.test'), findsNothing);
    core.items['personal']!.add(
      FakeItem(
        'saved',
        title: 'example.test',
        kind: 'login',
        hosts: const ['example.test'],
        values: {},
        public: {},
      ),
    );
    core.linkWith(changes: 1);
    await polled(tester);
    expect(find.text('example.test'), findsWidgets);
  });

  testWidgets('what waits is told outside a window nobody looks at', (
    tester,
  ) async {
    final notifier = _Notifier();
    await start(tester, notifier: notifier);
    tester.binding.handleAppLifecycleStateChanged(AppLifecycleState.inactive);
    addTearDown(
      () => tester.binding.handleAppLifecycleStateChanged(
        AppLifecycleState.resumed,
      ),
    );
    core.linkWith(shows: 1);
    await polled(tester);
    expect(notifier.shown.map((each) => each.title), ['Open Guácara']);
    core.linkWith(question: _pair);
    await polled(tester);
    // The code is for the dialog alone.
    expect(notifier.shown, hasLength(2));
    expect('${notifier.shown.last.body}', isNot(contains('402')));
    core.linkWith(
      question: const BrowsersQuestion(
        id: 9,
        kind: BrowsersQuestionKind.save,
        browser: 'Chrome on Windows',
        site: 'https://example.test',
        username: 'ana',
        vaults: ['personal'],
      ),
    );
    await polled(tester);
    expect(notifier.shown.last.title, 'A browser asks to save a login');
    expect('${notifier.shown.last.body}', isNot(contains('ana')));
  });
}
