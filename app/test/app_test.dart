import 'package:caney/caney.dart';
import 'package:caney/testing.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/look.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/instance_dialog.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';
import 'memory_store.dart';

const _mailPassword = 'mail-pass-93b';

FakeItem _mail() => FakeItem(
  'mail',
  title: 'Mail',
  hosts: ['mail.example.test'],
  values: {'username': 'ana', 'password': _mailPassword},
  public: {'username'},
);

FakeItem _bank() => FakeItem(
  'bank',
  title: 'Bank',
  hosts: ['bank.example.test'],
  values: {'password': 'bank-pass', 'code': '123456'},
  kinds: {'code': 'totp'},
);

void main() {
  late Map<String, String> kept;
  late FakeCore core;
  setUp(() {
    kept = {};
    core = FakeCore();
  });

  Future<void> start(WidgetTester tester, {double width = 1280}) async {
    tester.view.physicalSize = Size(width, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      WindowsHost.wrap(
        App(
          key: UniqueKey(),
          open: (name) => MemoryStore(kept, name),
          start: () async => core,
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> unlockWith(WidgetTester tester, String password) async {
    await tester.enterText(find.byKey(const Key('unlock-password')), password);
    await tester.tap(find.widgetWithText(FilledButton, 'Unlock'));
    await tester.pumpAndSettle();
  }

  testWidgets('with no instance it offers to add one', (tester) async {
    await start(tester);
    expect(find.text('No vaults yet'), findsOneWidget);
    expect(
      find.widgetWithText(FilledButton, 'Add an instance'),
      findsOneWidget,
    );
  });

  testWidgets('a locked instance shows its unlock form in place of its items', (
    tester,
  ) async {
    core.add('vault', password: 'right', holds: [_mail(), _bank()]);
    await start(tester);
    expect(find.text('vault is locked'), findsOneWidget);
    expect(find.text('Mail'), findsNothing);

    await unlockWith(tester, 'wrong');
    expect(find.textContaining('Not unlocked: wrong password'), findsOneWidget);
    expect(find.text('Mail'), findsNothing);
    // What was typed is not kept in the field.
    final field = tester.widget<TextField>(
      find.byKey(const Key('unlock-password')),
    );
    expect(field.controller!.text, isEmpty);
    // The cursor stays in the field for the next try.
    expect(field.focusNode!.hasFocus, isTrue);

    await unlockWith(tester, 'right');
    expect(find.text('vault is locked'), findsNothing);
    expect(find.text('Mail'), findsOneWidget);
    expect(find.text('bank.example.test'), findsOneWidget);
    // The kinds are listed under the instance.
    expect(find.text('Login  (2)'), findsOneWidget);
  });

  testWidgets('an instance the system unlocks waits for its window', (
    tester,
  ) async {
    core.add('keys', system: true, holds: [_mail()]);
    await start(tester);
    expect(
      find.text('Its store unlocks in a window of the system.'),
      findsOneWidget,
    );
    await tester.tap(
      find.widgetWithText(FilledButton, 'Unlock with the system'),
    );
    await tester.pump();
    expect(find.textContaining('Waiting for you to answer'), findsOneWidget);
    expect(find.widgetWithText(OutlinedButton, 'Stop waiting'), findsOneWidget);
    await tester.pump(const Duration(seconds: 3));
    await tester.pumpAndSettle();
    expect(find.text('Mail'), findsOneWidget);
  });

  testWidgets('a person who stops waiting is told so', (tester) async {
    core
      ..add('keys', system: true)
      ..systemAfter = 1000;
    await start(tester);
    await tester.tap(
      find.widgetWithText(FilledButton, 'Unlock with the system'),
    );
    await tester.pump();
    await tester.tap(find.widgetWithText(OutlinedButton, 'Stop waiting'));
    await tester.pump();
    expect(find.text('Not unlocked: you stopped waiting.'), findsOneWidget);
  });

  testWidgets('an unlock that asks for more shows its form', (tester) async {
    core
      ..add('bw', password: 'right', holds: [_mail()])
      ..forms['bw'] = {
        'type': 'object',
        'required': ['code'],
        'properties': {
          'code': {'type': 'string', 'title': 'Code'},
        },
      };
    await start(tester);
    await unlockWith(tester, 'right');
    expect(find.text('Type the code the server sent.'), findsOneWidget);
    await tester.enterText(find.byType(TextField).last, '424242');
    await tester.tap(find.widgetWithText(FilledButton, 'Continue'));
    await tester.pumpAndSettle();
    expect(find.text('Mail'), findsOneWidget);
  });

  testWidgets('empty, unreachable and unavailable instances say so', (
    tester,
  ) async {
    core
      ..add('empty', unlocked: true)
      ..add('far', unlocked: true)
      ..listFails['far'] = 'the server did not answer'
      ..add(
        'gone',
        state: InstanceRowState.unavailable,
        why: 'no keyring on this computer',
      );
    await start(tester);
    expect(find.text('Nothing in empty yet'), findsOneWidget);
    await tester.tap(find.text('far'));
    await tester.pumpAndSettle();
    expect(find.text('far cannot be reached'), findsOneWidget);
    expect(find.text('the server did not answer'), findsOneWidget);
    await tester.tap(find.text('gone'));
    await tester.pumpAndSettle();
    expect(find.text('gone is unavailable'), findsOneWidget);
    expect(find.text('no keyring on this computer'), findsOneWidget);
  });

  testWidgets('the search narrows by title and host, never by a value', (
    tester,
  ) async {
    core.add('vault', unlocked: true, holds: [_mail(), _bank()]);
    await start(tester);
    await tester.enterText(find.byType(TextField).first, 'bank.example');
    await tester.pumpAndSettle();
    expect(find.text('Bank'), findsOneWidget);
    expect(find.text('Mail'), findsNothing);
    await tester.enterText(find.byType(TextField).first, _mailPassword);
    await tester.pumpAndSettle();
    expect(find.text('Nothing matches'), findsOneWidget);
    await tester.enterText(find.byType(TextField).first, 'ana');
    await tester.pumpAndSettle();
    expect(find.text('Nothing matches'), findsOneWidget);
  });

  testWidgets(
    'a secret is read when revealed, hidden after 30 seconds and forgotten on leaving',
    (tester) async {
      core.add('vault', unlocked: true, holds: [_mail(), _bank()]);
      await start(tester);
      await tester.tap(find.text('Mail'));
      await tester.pumpAndSettle();
      // The public field is shown; the secret is dots and nothing was read.
      expect(find.text('ana'), findsOneWidget);
      expect(find.text('••••••••••'), findsOneWidget);
      expect(core.reads, isEmpty);
      expect(find.text(_mailPassword), findsNothing);

      await tester.tap(find.byTooltip('Reveal password'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsOneWidget);
      expect(core.reads, ['secret:vault/mail#password']);

      await tester.pump(const Duration(seconds: 31));
      expect(find.text(_mailPassword), findsNothing);
      expect(find.text('••••••••••'), findsOneWidget);

      await tester.tap(find.byTooltip('Reveal password'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsOneWidget);
      await tester.tap(find.text('Bank'));
      await tester.pumpAndSettle();
      await tester.tap(find.text('Mail'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsNothing);
    },
  );

  testWidgets('a one-time code shows the seconds it has left', (tester) async {
    core.add('vault', unlocked: true, holds: [_bank()]);
    await start(tester);
    await tester.tap(find.text('Bank'));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Reveal code'));
    await tester.pump();
    await tester.pump();
    expect(find.text('123 456'), findsOneWidget);
    expect(find.byKey(const Key('left-code')), findsOneWidget);
    expect(find.text('20 s'), findsOneWidget);
    await tester.pump(const Duration(seconds: 5));
    expect(find.text('15 s'), findsOneWidget);
    await tester.pump(const Duration(seconds: 30));
  });

  testWidgets('a copied secret goes to the clipboard marked private', (
    tester,
  ) async {
    final files = TestDesktopFiles();
    addTearDown(files.dispose);
    core.add('vault', unlocked: true, holds: [_mail()]);
    await start(tester);
    await tester.tap(find.text('Mail'));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Copy password'));
    await tester.pumpAndSettle();
    final written = files.written!;
    expect(written.isPrivate, isTrue);
    final text = written.text!;
    expect(text.value ?? await text.fetch!(), _mailPassword);
    expect(find.textContaining('Copied, marked private'), findsOneWidget);
    // Nothing is left on screen.
    expect(find.text(_mailPassword), findsNothing);
  });

  testWidgets('Ctrl+L locks the instance shown and draws its unlock form', (
    tester,
  ) async {
    core.add('vault', password: 'p', unlocked: true, holds: [_mail()]);
    await start(tester);
    expect(find.text('Mail'), findsOneWidget);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyL);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
    await tester.pumpAndSettle();
    expect(find.text('vault is locked'), findsOneWidget);
  });

  testWidgets('the command palette lists what the keys do', (tester) async {
    core.add('vault', unlocked: true, holds: [_mail()]);
    await start(tester);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyK);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
    await tester.pumpAndSettle();
    expect(find.text('Search the items'), findsOneWidget);
    expect(find.text('Lock vault'), findsWidgets);
    expect(find.text('Add an item to vault'), findsOneWidget);
    expect(find.text('Add an instance'), findsOneWidget);
  });

  testWidgets('an item is added with a generated password', (tester) async {
    core.add('vault', unlocked: true, holds: [_mail()]);
    await start(tester);
    await tester.tap(find.byTooltip('Add an item').first);
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('item-title')), 'Shop');
    await tester.enterText(find.byKey(const Key('field-value-0')), 'ana');
    await tester.tap(find.byTooltip('Generate a password').last);
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, 'Use it'));
    await tester.pumpAndSettle();
    await tester.tap(find.widgetWithText(FilledButton, 'Add'));
    await tester.pumpAndSettle();
    final shop = core.items['vault']!.singleWhere((i) => i.title == 'Shop');
    expect(shop.values['password'], 'G' * 20);
    expect(shop.public, {'username'});
    expect(find.text('Shop'), findsWidgets);
  });

  testWidgets('a new instance sends its settings and the reference typed', (
    tester,
  ) async {
    await start(tester);
    await tester.tap(find.widgetWithText(FilledButton, 'Add an instance'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('instance-name')), 'keys');
    await tester.enterText(
      find.byKey(const Key('form-field-password')),
      'secret:vault/mail#password',
    );
    await tester.tap(find.widgetWithText(FilledButton, 'Add'));
    await tester.pumpAndSettle();
    expect(core.saved!.name, 'keys');
    expect(core.saved!.settings, {'password': 'secret:vault/mail#password'});
    expect(find.text('keys'), findsWidgets);
  });

  test(
    'a stored secret is held by the form and given back as the placeholder',
    () {
      expect(
        heldPaths({
          'password': 'P',
          'nested': {
            'list': ['a', 'P'],
          },
        }, 'P'),
        ['password', 'nested.list[1]'],
      );
    },
  );

  test('every text can be read on its ground, light and dark', () {
    for (final brightness in Brightness.values) {
      expect(
        checkContrast(lookOf(brightness).extension<LookTokens>()!),
        <String>[],
      );
    }
  });
}
