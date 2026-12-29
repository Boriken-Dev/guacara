import 'dart:async';
import 'dart:ui';

import 'package:caney/caney.dart';
import 'package:caney/testing.dart';
// Its own windows: on macOS a host around an app opens none beside the view a stock runner makes.
// ignore: implementation_imports
import 'package:caney/src/windows/seam.dart' show FlutterWindows;
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/settings.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/login_setting.dart';
import 'package:guacara/src/quick.dart';
import 'package:guacara/src/vault.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_clipboard.dart';
import 'fake_core.dart';
import 'memory_store.dart';

FakeItem login(String id, String title, {String user = 'ana', String? code}) =>
    FakeItem(
      id,
      title: title,
      hosts: ['$id.example'],
      values: {'password': 'secret-of-$id', 'username': user, 'code': ?code},
      public: {'username'},
      kinds: {if (code != null) 'code': 'totp'},
    );

void main() {
  late FakeCore core;
  late Vault vault;
  late int done;
  late List<Found?> opened;
  late double height;

  setUp(() {
    done = 0;
    opened = [];
    core = FakeCore()
      ..add(
        'personal',
        password: 'right',
        unlocked: true,
        holds: [
          login('webmail', 'Webmail'),
          login('mail', 'Mail', code: '123456'),
          for (var i = 0; i < 12; i++) login('server$i', 'Server $i'),
        ],
      )
      ..add(
        'work',
        password: 'right',
        holds: [login('hidden', 'Mail at work')],
      );
    vault = Vault(core);
  });
  tearDown(() => vault.dispose());

  Future<void> show(WidgetTester tester) async {
    tester.view.physicalSize = const Size(620, 600);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await vault.refresh();
    await tester.pumpWidget(
      MaterialApp(
        home: QuickFind(
          vault: vault,
          onDone: () => done++,
          onOpen: ([found]) => opened.add(found),
          onHeight: (to) => height = to,
        ),
      ),
    );
    await tester.pump();
  }

  Future<void> type(WidgetTester tester, String text) async {
    await tester.enterText(find.byType(TextField), text);
    await tester.pump();
  }

  Future<void> press(
    WidgetTester tester,
    LogicalKeyboardKey key, {
    LogicalKeyboardKey? held,
  }) async {
    if (held != null) await tester.sendKeyDownEvent(held);
    await tester.sendKeyEvent(key);
    if (held != null) await tester.sendKeyUpEvent(held);
    await tester.pump();
    await tester.pump();
  }

  testWidgets('the line takes the keys whenever its window gets them', (
    tester,
  ) async {
    await show(tester);
    bool typing() => tester
        .state<EditableTextState>(find.byType(EditableText))
        .widget
        .focusNode
        .hasPrimaryFocus;
    // As in a window made before it is seen: the page has the focus and the line does not.
    FocusScope.of(tester.element(find.byType(EditableText)))
        .requestScopeFocus();
    await tester.pump();
    expect(typing(), isFalse);
    tester.binding.handleViewFocusChanged(
      ViewFocusEvent(
        viewId: tester.view.viewId,
        state: ViewFocusState.focused,
        direction: ViewFocusDirection.undefined,
      ),
    );
    await tester.pump();
    expect(typing(), isTrue);
  });

  testWidgets('nothing is listed before something is typed', (tester) async {
    await show(tester);
    expect(find.text('Mail'), findsNothing);
    expect(find.textContaining('Type a title'), findsOneWidget);
    expect(find.textContaining('1 vault is locked'), findsOneWidget);
    final low = height;
    await type(tester, 'mail');
    expect(height, greaterThan(low));
    // The one that begins with it is first, and none of a locked vault is there.
    expect(find.text('Webmail'), findsOneWidget);
    expect(
      tester.getTopLeft(find.text('Mail')).dy,
      lessThan(tester.getTopLeft(find.text('Webmail')).dy),
    );
    expect(find.text('Mail at work'), findsNothing);
    expect(core.reads, isEmpty);
    await type(tester, 'server');
    expect(find.textContaining('and 4 more'), findsOneWidget);
  });

  test(
    'what two ways lead to is found once, by the first that is open',
    () async {
      core
        ..add(
          'mirror',
          password: 'right',
          unlocked: true,
          holds: [login('mail', 'Mail')],
        )
        ..add(
          'desk',
          unlocked: true,
          relays: true,
          holds: [
            login('work/hidden', 'Mail at work'),
            login('lab/x', 'Mail lab'),
          ],
        );
      List<String> found() => [
        for (final each in findItems(vault, 'mail'))
          '${each.vault} ${each.item.id}',
      ];
      WaysSameItem same(List<(String, String)> ways) => WaysSameItem(
        ways: [
          for (final (name, within) in ways)
            WaysSameItemWaysItem(vault: name, within: within),
        ],
      );
      core.same = [
        same([('personal', ''), ('mirror', '')]),
        same([('work', ''), ('desk', 'work')]),
      ];
      await vault.refresh();
      await pumpEventQueue();
      // `work` is locked here, so the other way to it still shows it.
      expect(
        found(),
        unorderedEquals([
          'personal mail',
          'personal webmail',
          'desk work/hidden',
          'desk lab/x',
        ]),
      );
      expect(vault.sameAs('mirror'), 'personal');
      expect(vault.sameAs('personal'), isNull);
      expect(vault.sameAs('desk', 'work'), isNull);
      await vault.unlocked((await core.unlock('work', secret: 'right')).row!);
      await pumpEventQueue();
      expect(vault.sameAs('desk', 'work'), 'work');
      expect(found(), isNot(contains('desk work/hidden')));
      expect(found(), contains('desk lab/x'));
    },
  );

  testWidgets('a vault that locks itself shows nothing from then on', (
    tester,
  ) async {
    core.add('short', unlocked: true, locksIn: 25, holds: [login('x', 'Xylo')]);
    await vault.refresh();
    expect(findItems(vault, 'xylo'), hasLength(1));
    core.add('short', password: 'right', holds: [login('x', 'Xylo')]);
    await tester.pump(const Duration(seconds: 25));
    expect(vault.listedOf('short'), isNotNull);
    await tester.pump(const Duration(seconds: 1));
    await tester.pump();
    expect(vault.rowOf('short')!.state, InstanceRowState.locked);
    expect(vault.listedOf('short'), isNull);
    expect(findItems(vault, 'xylo'), isEmpty);
  });

  testWidgets('Enter copies the password, private, and shows it nowhere', (
    tester,
  ) async {
    await show(tester);
    await type(tester, 'mail');
    await press(tester, LogicalKeyboardKey.arrowDown);
    await press(tester, LogicalKeyboardKey.enter);
    expect(core.reads, ['secret:personal/webmail#password']);
    expect(clipboard.written?.text?.value, 'secret-of-webmail');
    expect(clipboard.written?.isPrivate, isTrue);
    expect(find.textContaining('secret-of'), findsNothing);
    expect(done, 1);
    await clearSecretCopy();
  });

  testWidgets('the user name and the code have keys of their own', (
    tester,
  ) async {
    String? plain;
    final messenger = tester.binding.defaultBinaryMessenger;
    messenger.setMockMethodCallHandler(SystemChannels.platform, (call) async {
      if (call.method == 'Clipboard.setData') {
        plain = (call.arguments as Map)['text'] as String?;
      }
      return null;
    });
    addTearDown(
      () => messenger.setMockMethodCallHandler(SystemChannels.platform, null),
    );
    await show(tester);
    await type(tester, 'mail');
    await press(
      tester,
      LogicalKeyboardKey.enter,
      held: LogicalKeyboardKey.shiftLeft,
    );
    expect((plain, core.reads.length, done), ('ana', 0, 1));
    await press(
      tester,
      LogicalKeyboardKey.enter,
      held: LogicalKeyboardKey.altLeft,
    );
    expect(core.reads, ['secret:personal/mail#code']);
    expect(done, 2);
    await press(
      tester,
      LogicalKeyboardKey.enter,
      held: LogicalKeyboardKey.controlLeft,
    );
    expect(opened.single?.item.id, 'mail');
    await clearSecretCopy();
  });

  testWidgets('one that locked meanwhile is said, and nothing is copied', (
    tester,
  ) async {
    await show(tester);
    await type(tester, 'mail');
    await core.lock('personal');
    await press(tester, LogicalKeyboardKey.enter);
    await tester.pump();
    expect((done, clipboard.written), (0, null));
    expect(find.textContaining('Not read'), findsOneWidget);
    expect(find.text('Mail'), findsNothing);
    await tester.tap(find.text('Open Guácara'));
    expect(opened, [null]);
  });

  testWidgets('a secret that comes after the window went is not copied', (
    tester,
  ) async {
    await show(tester);
    await type(tester, 'mail');
    final wait = core.holdReads = Completer<void>();
    await press(tester, LogicalKeyboardKey.enter);
    expect(find.text('Reading…'), findsOneWidget);
    await tester.pumpWidget(const SizedBox());
    wait.complete();
    await tester.pump();
    await tester.pump();
    expect(core.reads, hasLength(1));
    expect((clipboard.written, done), (null, 0));
  });

  testWidgets('the window opens with the keyboard, and Escape closes it', (
    tester,
  ) async {
    late QuickSearch quick;
    final settings = Settings(MemoryStore({}, 'settings'));
    var raised = 0;
    await vault.refresh();
    await tester.pumpWidget(
      WindowsHost.wrap(
        windows: FlutterWindows(),
        MaterialApp(
          home: Builder(
            builder: (context) {
              quick = QuickSearch(
                windows: AppWindows.of(context),
                vault: vault,
                settings: settings,
                raise: () async => ++raised > 0,
                show: opened.add,
              );
              return const SizedBox();
            },
          ),
        ),
      ),
    );
    Future<void> settle() async {
      for (var i = 0; i < 6; i++) {
        await tester.pump(const Duration(milliseconds: 20));
      }
    }

    unawaited(quick.toggle());
    await settle();
    expect(raised, 0);
    expect(find.byType(QuickFind), findsOneWidget);
    await type(tester, 'mail');
    expect(find.text('Webmail'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await settle();
    expect(find.byType(QuickFind), findsNothing);

    // Nothing of the last time is there.
    unawaited(quick.open());
    await settle();
    expect(find.text('mail'), findsNothing);
    await type(tester, 'mail');
    await press(tester, LogicalKeyboardKey.enter);
    await settle();
    expect(find.byType(QuickFind), findsNothing);
    expect(clipboard.written?.text?.value, 'secret-of-mail');
    await clearSecretCopy();
    unawaited(quick.dispose());
    await settle();
    await tester.pumpWidget(const SizedBox());
    settings.dispose();
  });

  testWidgets('the start at sign-in is off, and says what the system says', (
    tester,
  ) async {
    final system = TestLoginStart();
    addTearDown(system.dispose);
    Future<void> page() async {
      await tester.pumpWidget(const SizedBox());
      await tester.pumpWidget(
        MaterialApp(
          home: Material(
            child: LoginSetting(LoginStart(app: 'a.test', name: 'A')),
          ),
        ),
      );
      await tester.pump();
    }

    bool on() => tester.widget<Switch>(find.byType(Switch)).value;
    await page();
    expect(on(), isFalse);
    await tester.tap(find.byType(Switch));
    await tester.pumpAndSettle();
    expect((on(), system.state), (true, LoginStartState.on));
    await tester.tap(find.byType(Switch));
    await tester.pumpAndSettle();
    expect((on(), system.state), (false, LoginStartState.off));

    system.refuses = true;
    await tester.tap(find.byType(Switch));
    await tester.pumpAndSettle();
    expect(on(), isFalse);
    expect(find.textContaining('did not take'), findsOneWidget);

    system.state = LoginStartState.offByPerson;
    await page();
    expect(find.textContaining('only there'), findsOneWidget);
    expect(tester.widget<Switch>(find.byType(Switch)).onChanged, isNull);
  });

  test('the key in every program is none until the person gives one', () {
    final settings = Settings(MemoryStore({}, 'settings'));
    addTearDown(settings.dispose);
    expect(settings.shortcuts.keys('quick'), isEmpty);
    settings.keys = {'quick': 'Ctrl+Alt+Space'};
    expect(settings.shortcuts.keys('quick'), isNotEmpty);
  });
}
