import 'package:caney/caney.dart';
import 'package:flutter/gestures.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/secret_copy.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_clipboard.dart';
import 'fake_core.dart';
import 'memory_store.dart';

const _secret = 'marker-secret-51c';

void main() {
  /// What was copied as any text is, which the system keeps in its history.
  late List<String> plain;
  setUp(() {
    plain = [];
    TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(SystemChannels.platform, (call) async {
          if (call.method == 'Clipboard.setData') {
            plain.add((call.arguments as Map)['text'] as String);
          }
          return null;
        });
  });
  tearDown(
    () => TestDefaultBinaryMessengerBinding.instance.defaultBinaryMessenger
        .setMockMethodCallHandler(SystemChannels.platform, null),
  );

  Future<void> ctrl(WidgetTester tester, LogicalKeyboardKey key) async {
    await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
    await tester.sendKeyEvent(key);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
    await tester.pumpAndSettle();
  }

  Future<void> copyAll(WidgetTester tester) async {
    await ctrl(tester, LogicalKeyboardKey.keyA);
    await ctrl(tester, LogicalKeyboardKey.keyC);
  }

  Future<void> rightClick(WidgetTester tester, Finder at) async {
    await tester.tap(at, buttons: kSecondaryButton);
    await tester.pumpAndSettle();
  }

  /// [text] is on the clipboard marked private, by no other way, and is gone when its time is up.
  Future<void> expectPrivate(WidgetTester tester, String text) async {
    expect(plain, isEmpty);
    expect(clipboard.written?.isPrivate, isTrue);
    expect(clipboard.written!.text!.value, text);
    await tester.pump(clearedAfter + const Duration(seconds: 1));
    await tester.pumpAndSettle();
    expect(clipboard.written?.text?.value, isNot(text));
  }

  Future<TextEditingController> show(
    WidgetTester tester, {
    bool hidden = false,
    bool isSecret = true,
  }) async {
    final text = TextEditingController(text: _secret);
    addTearDown(text.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: Material(
          child: SecretCopies(
            isSecret: isSecret,
            child: TextField(
              controller: text,
              autofocus: true,
              obscureText: hidden,
              contextMenuBuilder: isSecret ? secretMenu : plainMenu,
            ),
          ),
        ),
      ),
    );
    await tester.pumpAndSettle();
    return text;
  }

  final onADesktop = TargetPlatformVariant.only(TargetPlatform.windows);

  testWidgets('a secret in a field is copied private, whole or in part', (
    tester,
  ) async {
    final text = await show(tester);
    await copyAll(tester);
    await expectPrivate(tester, _secret);
    text.selection = const TextSelection(baseOffset: 0, extentOffset: 6);
    await tester.pump();
    await ctrl(tester, LogicalKeyboardKey.keyC);
    await expectPrivate(tester, 'marker');
    expect(text.text, _secret);
  }, variant: onADesktop);

  testWidgets('one that is cut leaves the field', (tester) async {
    final text = await show(tester);
    text.selection = const TextSelection(baseOffset: 0, extentOffset: 7);
    await tester.pump();
    await ctrl(tester, LogicalKeyboardKey.keyX);
    expect(text.text, 'secret-51c');
    await expectPrivate(tester, 'marker-');
  }, variant: onADesktop);

  testWidgets('dots are not copied', (tester) async {
    final text = await show(tester, hidden: true);
    await copyAll(tester);
    await ctrl(tester, LogicalKeyboardKey.keyX);
    expect(plain, isEmpty);
    expect(clipboard.written?.text?.value, isNot(contains('marker')));
    expect(text.text, _secret);
  }, variant: onADesktop);

  testWidgets('what is no secret is copied as any text', (tester) async {
    await show(tester, isSecret: false);
    await copyAll(tester);
    expect(plain, [_secret]);
  }, variant: onADesktop);

  testWidgets('the menu copies and cuts private, and hands it to no program', (
    tester,
  ) async {
    final text = await show(tester);
    await ctrl(tester, LogicalKeyboardKey.keyA);
    await rightClick(tester, find.byType(TextField));
    expect(find.text('Copy'), findsOneWidget);
    for (final other in ['Share', 'Look Up', 'Search Web']) {
      expect(find.text(other), findsNothing);
    }
    await tester.tap(find.text('Copy'));
    await tester.pumpAndSettle();
    expect(find.text('Copy'), findsNothing);
    await expectPrivate(tester, _secret);
    await ctrl(tester, LogicalKeyboardKey.keyA);
    await rightClick(tester, find.byType(TextField));
    await tester.tap(find.text('Cut'));
    await tester.pumpAndSettle();
    expect(text.text, isEmpty);
    await expectPrivate(tester, _secret);
  }, variant: onADesktop);

  testWidgets('in a form only the secret is copied private', (tester) async {
    final model = FormModel(
      schema: const {
        'type': 'object',
        'properties': {
          'user': {'type': 'string'},
          'password': {'type': 'string', 'writeOnly': true},
        },
      },
    );
    addTearDown(model.dispose);
    await tester.pumpWidget(
      MaterialApp(
        home: Material(
          child: SingleChildScrollView(
            child: IntakeFormView(model: model, copySecret: copyPrivately),
          ),
        ),
      ),
    );
    await tester.enterText(find.byKey(const Key('form-field-user')), 'ana');
    await copyAll(tester);
    expect(plain, ['ana']);
    plain.clear();
    await tester.tap(find.byKey(const Key('form-reveal-password')));
    await tester.enterText(
      find.byKey(const Key('form-field-password')),
      _secret,
    );
    await tester.pumpAndSettle();
    await copyAll(tester);
    await expectPrivate(tester, _secret);

    // Its menu copies and cuts the same way.
    final password = find.byKey(const Key('form-field-password'));
    await ctrl(tester, LogicalKeyboardKey.keyA);
    await rightClick(tester, password);
    expect(find.text('Search Web'), findsNothing);
    await tester.tap(find.text('Copy'));
    await tester.pumpAndSettle();
    await expectPrivate(tester, _secret);
    await ctrl(tester, LogicalKeyboardKey.keyA);
    await rightClick(tester, password);
    await tester.tap(find.text('Cut'));
    await tester.pumpAndSettle();
    expect(model.text('password') ?? '', isEmpty);
    await expectPrivate(tester, _secret);
  }, variant: onADesktop);

  group('in the app', () {
    late FakeCore core;

    Future<void> start(WidgetTester tester) async {
      core = FakeCore()
        ..add(
          'vault',
          unlocked: true,
          holds: [
            FakeItem(
              'mail',
              title: 'Mail',
              values: {'username': 'ana', 'password': _secret},
            ),
          ],
        );
      tester.view.physicalSize = const Size(1280, 800);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(
        WindowsHost.wrap(
          App(open: (name) => MemoryStore({}, name), start: () async => core),
        ),
      );
      await tester.pumpAndSettle();
      await tester.tap(find.text('Mail'));
      await tester.pumpAndSettle();
    }

    testWidgets('a revealed secret that is selected is copied private', (
      tester,
    ) async {
      await start(tester);
      await tester.tap(find.byTooltip('Reveal password'));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('shown-password')));
      await tester.pumpAndSettle();
      await copyAll(tester);
      expect(find.text(copiedWords), findsOneWidget);
      await expectPrivate(tester, _secret);
    }, variant: onADesktop);

    testWidgets('a generated password that is selected is copied private', (
      tester,
    ) async {
      await start(tester);
      await tester.tap(find.byTooltip('Edit'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Generate a password').last);
      await tester.pumpAndSettle();
      final made = find.byKey(const Key('generated'));
      final text = tester.widget<SelectableText>(made).data!;
      expect(text, isNotEmpty);
      await tester.tap(made);
      await tester.pumpAndSettle();
      await copyAll(tester);
      await expectPrivate(tester, text);
    }, variant: onADesktop);
  });
}
