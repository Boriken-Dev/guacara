import 'package:caney/caney.dart';
import 'package:caney/testing.dart';
import 'package:flutter/foundation.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/look.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/instance_dialog.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_clipboard.dart';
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

  /// Chooses a type of vault in the dialog: a segment, or an entry of the menu the segments fold into where they do
  /// not fit beside each other.
  Future<void> chooseType(WidgetTester tester, String name) async {
    if (find.text(name).evaluate().isEmpty) {
      await tester.tap(find.byType(SegmentedChoice<String>));
      await tester.pumpAndSettle();
    }
    await tester.tap(find.text(name).last);
    await tester.pumpAndSettle();
  }

  Future<void> unlockWith(WidgetTester tester, String password) async {
    await tester.enterText(find.byKey(const Key('unlock-password')), password);
    await tester.tap(find.widgetWithText(FilledButton, 'Unlock'));
    await tester.pumpAndSettle();
  }

  testWidgets('with no vault it offers to add one', (tester) async {
    await start(tester);
    expect(find.text('No vaults yet'), findsOneWidget);
    expect(find.widgetWithText(FilledButton, 'Add a vault'), findsOneWidget);
  });

  testWidgets('a locked instance shows its unlock form in place of its items', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    core.add('vault', password: 'right', holds: [_mail(), _bank()]);
    await start(tester);
    expect(find.text('vault is locked'), findsOneWidget);
    expect(find.text('Mail'), findsNothing);
    // The form has the room: no pane for an item chosen beside it.
    expect(find.text('No item chosen'), findsNothing);

    await unlockWith(tester, 'wrong');
    // The refusal is the field's own error, under it, and spoken with it.
    expect(find.text('That password is not right.'), findsOneWidget);
    expect(find.textContaining('Not unlocked'), findsNothing);
    expect(
      tester
          .widget<TextField>(find.byKey(const Key('unlock-password')))
          .decoration!
          .errorText,
      'That password is not right.',
    );
    // Flutter hands the error to a screen reader as the field's own hint.
    expect(
      tester
          .getSemantics(
            find.descendant(
              of: find.byKey(const Key('unlock-password')),
              matching: find.byType(EditableText),
            ),
          )
          .hint,
      'That password is not right.',
    );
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
    // The kinds are listed under the vault.
    expect(find.text('Login  (2)'), findsOneWidget);
    semantics.dispose();
  });

  testWidgets('the password field has a reveal button and keeps the focus', (
    tester,
  ) async {
    core.add('vault', password: 'right');
    await start(tester);
    TextField field() =>
        tester.widget<TextField>(find.byKey(const Key('unlock-password')));
    await tester.enterText(find.byKey(const Key('unlock-password')), 'abc');
    expect(field().obscureText, isTrue);
    await tester.tap(find.byTooltip('Show what is typed'));
    await tester.pumpAndSettle();
    expect(field().obscureText, isFalse);
    expect(field().focusNode!.hasFocus, isTrue);
    await tester.tap(find.byTooltip('Hide what is typed'));
    await tester.pumpAndSettle();
    expect(field().obscureText, isTrue);
    // Typing again takes the error away.
    await unlockWith(tester, 'wrong');
    expect(find.text('That password is not right.'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('unlock-password')), 'r');
    await tester.pump();
    expect(find.text('That password is not right.'), findsNothing);
  });

  testWidgets('the items are rows: twenty fit, with the kind as an icon', (
    tester,
  ) async {
    final semantics = tester.ensureSemantics();
    // A desktop's rows are low: the density follows the platform.
    debugDefaultTargetPlatformOverride = TargetPlatform.windows;
    addTearDown(() => debugDefaultTargetPlatformOverride = null);
    core.add(
      'vault',
      unlocked: true,
      holds: [
        for (var i = 0; i < 20; i++)
          FakeItem(
            'i$i',
            title: 'Item ${'$i'.padLeft(2, '0')}',
            hosts: i.isEven ? ['h$i.example.test'] : [],
            values: {'password': 'p'},
          ),
      ],
    );
    await start(tester);
    for (var i = 0; i < 20; i++) {
      expect(find.text('Item ${'$i'.padLeft(2, '0')}'), findsOneWidget);
    }
    expect(find.text('h0.example.test'), findsOneWidget);
    // No Kind column; the icon names the kind to the pointer and to a screen reader.
    expect(find.text('Kind'), findsNothing);
    expect(find.byTooltip('Login'), findsWidgets);
    expect(find.bySemanticsLabel(RegExp('Login')), findsWidgets);
    semantics.dispose();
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

  testWidgets(
    'the search narrows by title, user name and host, never by a secret',
    (tester) async {
      core.add('vault', unlocked: true, holds: [_mail(), _bank()]);
      await start(tester);
      await tester.enterText(find.byType(TextField).first, 'bank.example');
      await tester.pumpAndSettle();
      expect(find.text('Bank'), findsOneWidget);
      expect(find.text('Mail'), findsNothing);
      await tester.enterText(find.byType(TextField).first, _mailPassword);
      await tester.pumpAndSettle();
      expect(find.text('Nothing matches'), findsOneWidget);
      await tester.enterText(find.byType(TextField).first, 'ANA');
      await tester.pumpAndSettle();
      expect(find.text('Mail'), findsOneWidget, reason: 'its public user name');
      expect(find.text('ana'), findsOneWidget, reason: 'said in its row');
      expect(find.text('Bank'), findsNothing);
      await tester.sendKeyEvent(LogicalKeyboardKey.escape);
      await tester.pumpAndSettle();
      expect(find.text('Mail'), findsOneWidget);
      expect(find.text('Bank'), findsOneWidget, reason: 'Escape clears it');
    },
  );

  testWidgets(
    'a secret is read when revealed, hidden after 30 seconds and forgotten on leaving',
    (tester) async {
      core.add('vault', unlocked: true, holds: [_mail(), _bank()]);
      await start(tester);
      await tester.tap(find.text('Mail'));
      await tester.pumpAndSettle();
      // The public field is shown; the secret is dots and nothing was read.
      expect(find.text('ana'), findsNWidgets(2), reason: 'row and item');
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
    final files = clipboard;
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
    expect(find.textContaining('cleared in 30 seconds'), findsOneWidget);
    // Nothing is left on screen.
    expect(find.text(_mailPassword), findsNothing);
    await tester.pump(const Duration(seconds: 31));
    await tester.pumpAndSettle();
    expect(files.written?.text?.value, isNot(_mailPassword));
  });

  testWidgets('locking a vault takes a copied secret off the clipboard', (
    tester,
  ) async {
    core.add('vault', password: 'p', unlocked: true, holds: [_mail()]);
    await start(tester);
    await tester.tap(find.text('Mail'));
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Copy password'));
    await tester.pumpAndSettle();
    expect(clipboard.written!.text!.value, _mailPassword);
    await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
    await tester.sendKeyEvent(LogicalKeyboardKey.keyL);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
    await tester.pumpAndSettle();
    expect(find.text('vault is locked'), findsOneWidget);
    expect(clipboard.written?.text?.value, isNot(_mailPassword));
  });

  group('while the person is away', () {
    // Made in the test itself, whose clock it goes by.
    TestPersonHere sits() {
      final person = TestPersonHere();
      addTearDown(person.dispose);
      return person;
    }

    Future<bool> isLocked(WidgetTester tester) async {
      await tester.pumpAndSettle();
      return find.text('vault is locked').evaluate().isNotEmpty;
    }

    testWidgets('every vault locks as the screen does and stays locked', (
      tester,
    ) async {
      final person = sits();
      core.add('other', password: 'p', unlocked: true);
      core.add('vault', password: 'p', unlocked: true, holds: [_mail()]);
      await start(tester);
      await tester.pump(const Duration(seconds: 1));
      person.tell(PersonEvent.locked);
      await tester.pumpAndSettle();
      for (final name in ['other', 'vault']) {
        expect(core.rows[name]!.state, InstanceRowState.locked, reason: name);
      }
      person.tell(PersonEvent.unlocked);
      await tester.pumpAndSettle();
      expect(core.rows['vault']!.state, InstanceRowState.locked);
    });

    testWidgets('they lock after a quarter of an hour without a touch', (
      tester,
    ) async {
      sits();
      core.add('vault', password: 'p', unlocked: true, holds: [_mail()]);
      await start(tester);
      await tester.pump(const Duration(minutes: 14));
      expect(await isLocked(tester), isFalse);
      await tester.pump(const Duration(minutes: 2));
      expect(await isLocked(tester), isTrue);
    });

    testWidgets('they stay open where the person chose so', (tester) async {
      final person = sits();
      kept['settings'] = '{"away":"never"}';
      core.add('vault', password: 'p', unlocked: true, holds: [_mail()]);
      await start(tester);
      await tester.pump(const Duration(seconds: 1));
      person.tell(PersonEvent.locked);
      await tester.pump(const Duration(hours: 2));
      expect(await isLocked(tester), isFalse);
    });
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
    expect(find.text('Add a vault'), findsOneWidget);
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

  testWidgets('a new vault sends its settings and the reference typed', (
    tester,
  ) async {
    await start(tester);
    await tester.tap(find.widgetWithText(FilledButton, 'Add a vault'));
    await tester.pumpAndSettle();
    await chooseType(tester, 'Memory');
    await tester.enterText(find.byKey(const Key('instance-name')), 'keys');
    await tester.enterText(
      find.byKey(const Key('reference-password')),
      'secret:vault/mail#password',
    );
    await tester.tap(find.widgetWithText(FilledButton, 'Add'));
    await tester.pumpAndSettle();
    expect(core.saved!.name, 'keys');
    expect(core.saved!.settings, {'password': 'secret:vault/mail#password'});
    expect(find.text('keys'), findsWidgets);
  });

  testWidgets(
    'a Bitwarden vault asks for the e-mail and server first, the rest under Advanced',
    (tester) async {
      await start(tester);
      await tester.tap(find.widgetWithText(FilledButton, 'Add a vault'));
      await tester.pumpAndSettle();
      await chooseType(tester, 'Bitwarden');
      expect(find.textContaining('E-mail address'), findsOneWidget);
      expect(find.textContaining('Server'), findsOneWidget);
      expect(
        find.textContaining('Leave empty for bitwarden.com'),
        findsOneWidget,
      );
      expect(
        tester.getTopLeft(find.textContaining('E-mail address')).dy,
        lessThan(tester.getTopLeft(find.textContaining('Server')).dy),
      );
      expect(
        tester.getTopLeft(find.textContaining('Server')).dy,
        lessThan(tester.getTopLeft(find.textContaining('Master password')).dy),
      );
      // Closed to begin with.
      expect(find.text('Advanced'), findsOneWidget);
      expect(find.textContaining('Identity service'), findsNothing);
      expect(find.textContaining('Allow an unencrypted'), findsNothing);
      await tester.ensureVisible(find.text('Advanced'));
      await tester.tap(find.text('Advanced'));
      await tester.pumpAndSettle();
      expect(find.textContaining('Identity service'), findsOneWidget);
      expect(find.textContaining('API address'), findsOneWidget);
      expect(find.textContaining('Allow an unencrypted'), findsOneWidget);
      // No setting name or placeholder of the library reaches a person.
      expect(find.textContaining('allow_http'), findsNothing);
      expect(find.textContaining('<server>'), findsNothing);
    },
  );

  testWidgets('the add-vault dialog offers every type of vault', (
    tester,
  ) async {
    await start(tester);
    await tester.tap(find.widgetWithText(FilledButton, 'Add a vault'));
    await tester.pumpAndSettle();
    if (find.text('System store').evaluate().isEmpty) {
      await tester.tap(find.byType(SegmentedChoice<String>));
      await tester.pumpAndSettle();
    }
    for (final name in ['Memory', 'Bitwarden', 'System store', 'File']) {
      expect(find.text(name), findsWidgets, reason: name);
    }
  });

  testWidgets(
    'an action that asks for more says under each field what is missing',
    (tester) async {
      core.add(
        'vault',
        unlocked: true,
        holds: [
          FakeItem(
            'door',
            title: 'Door',
            values: {'password': 'old'},
            actions: const [
              ItemActionsItem(
                name: 'change',
                title: 'Change',
                form: {
                  'type': 'object',
                  'properties': {
                    'password': {
                      'type': 'string',
                      'x-sensitive': true,
                      'format': 'new-password',
                      'title': 'Password',
                    },
                  },
                  'required': ['password'],
                },
              ),
            ],
          ),
        ],
      );
      await start(tester);
      await tester.tap(find.text('Door').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Change'));
      await tester.pumpAndSettle();
      final send = find.widgetWithText(FilledButton, 'Change');
      await tester.enterText(
        find.byKey(const Key('form-field-password')),
        'a new one',
      );
      await tester.tap(send);
      await tester.pumpAndSettle();
      expect(find.text('Type the same in both boxes.'), findsOneWidget);
      expect(core.acted, isEmpty);
      await tester.enterText(
        find.byKey(const Key('form-again-password')),
        'a new one',
      );
      await tester.tap(send);
      await tester.pumpAndSettle();
      expect(core.acted.single.input, {'password': 'a new one'});
    },
  );

  testWidgets('a file vault not made yet is made with a password', (
    tester,
  ) async {
    core.add('notes', unmade: true);
    await start(tester);
    expect(find.text('notes is not made yet'), findsOneWidget);
    expect(find.text('Unlock with the system'), findsNothing);
    final password = find.byKey(const Key('form-field-password'));
    final again = find.byKey(const Key('form-again-password'));
    // The password that will open it is a secret: dots, in both boxes.
    for (final box in [password, again]) {
      expect(
        tester
            .widget<EditableText>(
              find.descendant(of: box, matching: find.byType(EditableText)),
            )
            .obscureText,
        isTrue,
      );
    }
    // Typed once, or not the same twice, it makes nothing: a slip would lock its owner out for good.
    await tester.enterText(password, 'new-file-pass');
    for (final second in ['', 'new-file-pas']) {
      await tester.enterText(again, second);
      await tester.tap(find.byKey(const Key('create-store')));
      await tester.pumpAndSettle();
      expect(core.acted, isEmpty, reason: second);
      expect(find.text('Type the same in both boxes.'), findsWidgets);
    }
    // Typing on takes back what was said of it.
    await tester.enterText(again, 'new-file-pass');
    await tester.pumpAndSettle();
    expect(find.text('Type the same in both boxes.'), findsNothing);
    await tester.tap(find.byKey(const Key('create-store')));
    await tester.pumpAndSettle();
    expect(core.acted.single.action, 'set_up');
    expect(core.passwords['notes'], 'new-file-pass');
    expect(find.text('Nothing in notes yet'), findsOneWidget);
  });

  testWidgets(
    'a secret setting holds a reference: plain text, chosen from a vault, an item and a field',
    (tester) async {
      core.add('vault', unlocked: true, holds: [_mail(), _bank()]);
      await start(tester);
      await tester.tap(find.byTooltip('Add a vault'));
      await tester.pumpAndSettle();
      await tester.enterText(find.byKey(const Key('instance-name')), 'bw');
      await chooseType(tester, 'Bitwarden');
      final master = find.byKey(const Key('reference-password'));
      expect(master, findsOneWidget);
      expect(
        tester
            .widget<EditableText>(
              find.descendant(of: master, matching: find.byType(EditableText)),
            )
            .obscureText,
        isFalse,
        reason: 'a reference is not a secret: no dots',
      );
      await tester.ensureVisible(
        find.byKey(const Key('pick-reference-password')),
      );
      await tester.tap(find.byKey(const Key('pick-reference-password')));
      await tester.pumpAndSettle();
      // The only open vault is chosen; its items are listed, and the item's main field is taken.
      await tester.tap(find.byKey(const Key('pick-item-mail')));
      await tester.pumpAndSettle();
      expect(find.text('secret:vault/mail#password'), findsOneWidget);
      await tester.tap(find.byKey(const Key('pick-field-username')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('pick-field-password')));
      await tester.pumpAndSettle();
      await tester.tap(find.byKey(const Key('use-reference')));
      await tester.pumpAndSettle();
      expect(
        tester.widget<TextField>(master).controller!.text,
        'secret:vault/mail#password',
      );
      // No value was read to choose it.
      expect(core.reads, isEmpty);
    },
  );

  testWidgets('a vault changed shows the reference it keeps, as it is', (
    tester,
  ) async {
    core.add('keys', unlocked: true);
    core.settingsOf['keys'] = const InstanceForm(
      name: 'keys',
      provider: 'guacara_secrets_memory',
      settings: {'password': 'secret:vault/mail#password'},
      placeholder: '\u0001held\u0001',
    );
    await start(tester);
    await tester.tap(find.byTooltip('More for keys'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Edit'));
    await tester.pumpAndSettle();
    final field = find.byKey(const Key('reference-password'));
    expect(
      tester.widget<TextField>(field).controller!.text,
      'secret:vault/mail#password',
    );
    // A press beside the form does not throw away what was typed.
    await tester.enterText(find.byKey(const Key('instance-name')), 'mine');
    await tester.tapAt(const Offset(4, 4));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Keep editing'));
    await tester.pumpAndSettle();
    expect(field, findsOneWidget);
    await tester.tap(find.widgetWithText(FilledButton, 'Save'));
    await tester.pumpAndSettle();
    expect(core.saved!.name, 'mine');
    expect(core.saved!.settings, {'password': 'secret:vault/mail#password'});
  });

  group('folders', () {
    FakeItem forge() => FakeItem(
      'forge',
      title: 'Forge',
      values: {'password': 'forge-pass'},
      places: [
        ['Work', 'Servers'],
      ],
    );
    FakeItem wiki() => FakeItem(
      'wiki',
      title: 'Wiki',
      values: {'password': 'wiki-pass'},
      places: [
        ['Work'],
      ],
    );

    Future<void> open(WidgetTester tester) async {
      core.add(
        'vault',
        unlocked: true,
        places: true,
        holds: [forge(), wiki(), _mail()],
      );
      await start(tester);
    }

    testWidgets(
      'a vault with folders draws them as a tree in place of its kinds',
      (tester) async {
        core
          ..emptyFolders['vault'] = [
            ['Archive'],
          ]
          ..placeKinds['Work'] = 'organisation';
        await open(tester);
        expect(find.text('Work  (1)'), findsOneWidget);
        expect(find.text('Servers  (1)'), findsOneWidget);
        // An empty folder is drawn with no count.
        expect(find.text('Archive'), findsOneWidget);
        expect(find.text('Kinds'), findsNothing);
        // On screen they are folders; the provider's own word is the icon's tooltip.
        expect(find.byTooltip('Folder'), findsWidgets);
        expect(find.byTooltip('Organisation'), findsOneWidget);
      },
    );

    testWidgets('a vault without folders lists its kinds under a heading', (
      tester,
    ) async {
      core.add('vault', unlocked: true, holds: [_mail()]);
      await start(tester);
      expect(find.text('Kinds'), findsOneWidget);
      expect(find.text('Login  (1)'), findsOneWidget);
    });

    testWidgets(
      'a folder lists what is directly in it, or everything beneath',
      (tester) async {
        await open(tester);
        await tester.tap(find.text('Work  (1)'));
        await tester.pumpAndSettle();
        expect(find.text('Wiki'), findsOneWidget);
        expect(find.text('Forge'), findsNothing);
        expect(find.text('Mail'), findsNothing);
        await tester.tap(find.byKey(const Key('beneath')));
        await tester.pumpAndSettle();
        expect(find.text('Wiki'), findsOneWidget);
        expect(find.text('Forge'), findsOneWidget);
        expect(find.text('Mail'), findsNothing);
        await tester.tap(find.text('Servers  (1)'));
        await tester.pumpAndSettle();
        expect(find.text('Forge'), findsOneWidget);
        expect(find.text('Wiki'), findsNothing);
        // The vault itself is every item again.
        await tester.tap(find.text('vault'));
        await tester.pumpAndSettle();
        expect(find.text('Mail'), findsOneWidget);
        expect(find.text('Forge'), findsOneWidget);
      },
    );

    testWidgets('an item shows where it sits, each folder a link to it', (
      tester,
    ) async {
      await open(tester);
      await tester.tap(find.text('Forge'));
      await tester.pumpAndSettle();
      final crumbs = find.byTooltip('What is in Work');
      expect(crumbs, findsOneWidget);
      expect(find.byTooltip('What is in Work / Servers'), findsOneWidget);
      await tester.tap(crumbs);
      await tester.pumpAndSettle();
      expect(find.textContaining('vault · Work'), findsOneWidget);
      expect(find.text('Wiki'), findsOneWidget);
    });

    testWidgets('an item that cannot be changed here says why', (tester) async {
      core.add(
        'vault',
        unlocked: true,
        holds: [
          FakeItem(
            'sealed',
            title: 'Theirs',
            values: const {},
            sealedFor: ['borealis', 'cirrus'],
          ),
          FakeItem(
            'other',
            title: 'Other program',
            values: {'password': 'p'},
            foreign: true,
          ),
        ],
      );
      await start(tester);
      await tester.tap(find.text('Theirs'));
      await tester.pumpAndSettle();
      expect(find.textContaining('opened by borealis, cirrus'), findsOneWidget);
      expect(find.text('No fields.'), findsNothing);
      expect(find.byTooltip('Edit'), findsNothing);
      expect(find.byTooltip('Remove'), findsOneWidget);
      await tester.tap(find.text('Other program'));
      await tester.pumpAndSettle();
      expect(find.textContaining('Kept by another program'), findsOneWidget);
      expect(find.byTooltip('Edit'), findsNothing);
      expect(find.byTooltip('Remove'), findsOneWidget);
    });

    testWidgets('the item editor puts an item in a folder', (tester) async {
      await open(tester);
      await tester.tap(find.text('Mail'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Edit'));
      await tester.pumpAndSettle();
      final folder = find.byKey(const Key('item-folder'));
      expect(tester.widget<TextField>(folder).controller!.text, isEmpty);
      await tester.enterText(folder, 'Work/Ser');
      await tester.pumpAndSettle();
      // The vault's folders are offered as one types.
      await tester.tap(find.widgetWithText(ListTile, 'Work/Servers'));
      await tester.pumpAndSettle();
      await tester.tap(find.widgetWithText(FilledButton, 'Save'));
      await tester.pumpAndSettle();
      expect(core.wrote!.places, ['Work/Servers']);
      expect(core.items['vault']!.singleWhere((i) => i.id == 'mail').places, [
        ['Work', 'Servers'],
      ]);
    });

    testWidgets('a vault that keeps no folders asks for none', (tester) async {
      core.add('vault', unlocked: true, holds: [_mail()]);
      await start(tester);
      await tester.tap(find.text('Mail'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Edit'));
      await tester.pumpAndSettle();
      expect(find.byKey(const Key('item-folder')), findsNothing);
    });
  });

  group('a revealed value is hidden', () {
    Future<void> reveal(WidgetTester tester) async {
      await tester.tap(find.text('Mail'));
      await tester.pumpAndSettle();
      await tester.tap(find.byTooltip('Reveal password'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsOneWidget);
    }

    void hidden() {
      expect(find.text(_mailPassword), findsNothing);
      expect(find.text('••••••••••'), findsOneWidget);
    }

    setUp(() {
      core.add('vault', unlocked: true, holds: [_mail(), _bank()]);
    });

    testWidgets('as the dialog of an item opens', (tester) async {
      await start(tester);
      await reveal(tester);
      await tester.tap(find.byTooltip('Edit'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsNothing);
      await tester.tap(find.widgetWithText(TextButton, 'Cancel'));
      await tester.pumpAndSettle();
      hidden();
    });

    testWidgets('as the dialog that removes an item opens', (tester) async {
      await start(tester);
      await reveal(tester);
      await tester.tap(find.byTooltip('Remove'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsNothing);
      await tester.tap(find.widgetWithText(TextButton, 'Keep it'));
      await tester.pumpAndSettle();
      hidden();
    });

    testWidgets('as the dialog that adds an item or a vault opens', (
      tester,
    ) async {
      await start(tester);
      await reveal(tester);
      await tester.tap(find.byTooltip('Add an item').first);
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsNothing);
      await tester.tap(find.widgetWithText(TextButton, 'Cancel'));
      await tester.pumpAndSettle();
      hidden();

      await tester.tap(find.byTooltip('Reveal password'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsOneWidget);
      await tester.tap(find.byTooltip('Add a vault'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsNothing);
      await tester.tap(find.widgetWithText(TextButton, 'Close'));
      await tester.pumpAndSettle();
      hidden();
    });

    testWidgets('as the command palette opens', (tester) async {
      await start(tester);
      await reveal(tester);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyK);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
      await tester.pumpAndSettle();
      expect(find.text('Search the items'), findsOneWidget);
      expect(find.text(_mailPassword), findsNothing);
    });

    testWidgets('as another item is chosen', (tester) async {
      await start(tester);
      await reveal(tester);
      await tester.tap(find.text('Bank'));
      await tester.pumpAndSettle();
      expect(find.text(_mailPassword), findsNothing);
      await tester.tap(find.text('Mail'));
      await tester.pumpAndSettle();
      hidden();
    });

    testWidgets('as the vault locks, by its button', (tester) async {
      await start(tester);
      await reveal(tester);
      await tester.tap(find.widgetWithText(TextButton, 'Lock'));
      await tester.pumpAndSettle();
      expect(find.text('vault is locked'), findsOneWidget);
      expect(find.text(_mailPassword), findsNothing);
    });

    testWidgets('as the vault locks, by its key', (tester) async {
      await start(tester);
      await reveal(tester);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyL);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
      await tester.pumpAndSettle();
      expect(find.text('vault is locked'), findsOneWidget);
      expect(find.text(_mailPassword), findsNothing);
      // Unlocked again, no item is chosen and nothing is shown.
      await unlockWith(tester, 'p');
      expect(find.text(_mailPassword), findsNothing);
    });

    testWidgets('after 30 seconds', (tester) async {
      await start(tester);
      await reveal(tester);
      await tester.pump(const Duration(seconds: 29));
      expect(find.text(_mailPassword), findsOneWidget);
      await tester.pump(const Duration(seconds: 2));
      hidden();
    });
  });

  testWidgets(
    'the item shows no revision and marks its main field with an icon',
    (tester) async {
      final semantics = tester.ensureSemantics();
      core.add('vault', unlocked: true, holds: [_bank()]);
      await start(tester);
      await tester.tap(find.text('Bank'));
      await tester.pumpAndSettle();
      expect(find.textContaining('Revision'), findsNothing);
      expect(find.textContaining('main'), findsNothing);
      expect(find.byTooltip('Filled in by default'), findsOneWidget);
      expect(
        find.bySemanticsLabel(RegExp('Filled in by default')),
        findsWidgets,
      );
      semantics.dispose();
    },
  );

  testWidgets('the row of the item open is marked', (tester) async {
    core.add('vault', unlocked: true, holds: [_mail(), _bank()]);
    await start(tester);
    expect(find.byKey(const ValueKey('current row')), findsNothing);
    await tester.tap(find.text('Bank'));
    await tester.pumpAndSettle();
    expect(find.byKey(const ValueKey('current row')), findsOneWidget);
  });

  testWidgets('the lock button says Lock beside its icon', (tester) async {
    core.add('vault', unlocked: true, holds: [_mail()]);
    await start(tester);
    expect(find.widgetWithText(TextButton, 'Lock'), findsOneWidget);
    expect(find.text('Revision 1'), findsNothing);
  });

  group('the item form', () {
    Future<void> open(WidgetTester tester) async {
      core.add('vault', unlocked: true, holds: [_mail()]);
      await start(tester);
      await tester.tap(find.byTooltip('Add an item').first);
      await tester.pumpAndSettle();
    }

    testWidgets('has a labelled Secret switch per field', (tester) async {
      await open(tester);
      expect(find.text('Secret'), findsNWidgets(2));
      final switches = tester.widgetList<Switch>(find.byType(Switch)).toList();
      // username is public, password is a secret.
      expect(switches.map((each) => each.value), [false, true]);
      await tester.tap(find.text('Secret').first);
      await tester.pumpAndSettle();
      expect(
        tester
            .widgetList<Switch>(find.byType(Switch))
            .map((each) => each.value),
        [true, true],
      );
      final box = tester.widget<EditableText>(
        find.descendant(
          of: find.byKey(const Key('field-value-0')),
          matching: find.byType(EditableText),
        ),
      );
      expect(box.obscureText, isTrue);
    });

    testWidgets('has its dice and cross centred on the row', (tester) async {
      await open(tester);
      final row = tester.getCenter(find.byKey(const Key('field-value-1'))).dy;
      expect(
        tester.getCenter(find.byTooltip('Generate a password').last).dy,
        closeTo(row, 1),
      );
      expect(
        tester.getCenter(find.byTooltip('Remove the field').last).dy,
        closeTo(row, 1),
      );
    });

    testWidgets(
      'takes a kind from a choice, or one of its own, and a row per host',
      (tester) async {
        await open(tester);
        await tester.enterText(find.byKey(const Key('item-title')), 'Router');
        await tester.enterText(find.byKey(const Key('field-value-0')), 'admin');
        await tester.enterText(find.byKey(const Key('field-value-1')), 'pw');
        // Every kind is offered, as segments or, where they do not fit, as a menu.
        if (find.text('Note').evaluate().isEmpty) {
          await tester.tap(find.text('Login'));
          await tester.pumpAndSettle();
        }
        for (final kind in [
          'Login',
          'Note',
          'Token',
          'Card',
          'Identity',
          'Key',
        ]) {
          expect(find.text(kind), findsWidgets, reason: kind);
        }
        expect(find.byKey(const Key('item-kind')), findsNothing);
        await tester.tap(find.text('Other\u2026').last);
        await tester.pumpAndSettle();
        await tester.enterText(find.byKey(const Key('item-kind')), 'wifi');
        await tester.enterText(find.byKey(const Key('host-0')), '192.168.1.1');
        await tester.tap(find.byTooltip('Add a host'));
        await tester.pumpAndSettle();
        await tester.enterText(find.byKey(const Key('host-1')), 'router.lan');
        await tester.tap(find.byTooltip('Add a host'));
        await tester.pumpAndSettle();
        // An empty row is left out; a row can be taken away.
        await tester.tap(find.byTooltip('Remove this host').first);
        await tester.pumpAndSettle();
        await tester.tap(find.widgetWithText(FilledButton, 'Add'));
        await tester.pumpAndSettle();
        expect(core.wrote!.kind, 'wifi');
        expect(core.wrote!.hosts, ['router.lan']);
      },
    );

    group('keeps the lines', () {
      const key = '-----BEGIN KEY-----\nabc\ndef\n-----END KEY-----\n';
      final value = find.byKey(const Key('field-value-1'));

      EditableText box(WidgetTester tester) => tester.widget<EditableText>(
        find.descendant(of: value, matching: find.byType(EditableText)),
      );

      Future<void> paste(
        WidgetTester tester,
        String text, {
        bool menu = false,
      }) async {
        tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
          SystemChannels.platform,
          (call) async => switch (call.method) {
            'Clipboard.getData' => {'text': text},
            'Clipboard.hasStrings' => {'value': true},
            _ => null,
          },
        );
        addTearDown(
          () => tester.binding.defaultBinaryMessenger.setMockMethodCallHandler(
            SystemChannels.platform,
            null,
          ),
        );
        await tester.tap(value);
        await tester.pump();
        if (menu) {
          await tester.longPress(value);
          await tester.pumpAndSettle();
          await tester.tap(find.text('Paste'));
        } else {
          await tester.sendKeyDownEvent(LogicalKeyboardKey.controlLeft);
          await tester.sendKeyEvent(LogicalKeyboardKey.keyV);
          await tester.sendKeyUpEvent(LogicalKeyboardKey.controlLeft);
        }
        await tester.pumpAndSettle();
      }

      Future<String> saved(WidgetTester tester) async {
        await tester.enterText(find.byKey(const Key('item-title')), 'Server');
        await tester.enterText(find.byKey(const Key('field-value-0')), 'root');
        await tester.tap(find.widgetWithText(FilledButton, 'Add'));
        await tester.pumpAndSettle();
        return core.wrote!.fields!.last.value;
      }

      testWidgets('of a key pasted, which stays hidden', (tester) async {
        await open(tester);
        await paste(tester, key.replaceAll('\n', '\r\n'));
        expect(box(tester).obscureText, isTrue);
        expect(await saved(tester), key);
      });

      testWidgets('of a key pasted from the menu', (tester) async {
        await open(tester);
        await paste(tester, key, menu: true);
        expect(await saved(tester), key);
      });

      testWidgets('of one shown and changed', (tester) async {
        await open(tester);
        await paste(tester, key);
        await tester.tap(find.byTooltip('Show what is typed'));
        await tester.pumpAndSettle();
        expect(box(tester).obscureText, isFalse);
        await tester.enterText(value, key.replaceAll('abc', 'xyz'));
        await tester.tap(find.byTooltip('Hide'));
        await tester.pumpAndSettle();
        expect(await saved(tester), key.replaceAll('abc', 'xyz'));
      });

      testWidgets('typed after asking for them, and the arrows move in them', (
        tester,
      ) async {
        await open(tester);
        await tester.tap(find.byTooltip('Write several lines').last);
        await tester.pumpAndSettle();
        await tester.enterText(value, 'one\ntwo');
        await tester.pump();
        await tester.sendKeyEvent(LogicalKeyboardKey.arrowUp);
        await tester.pump();
        expect(tester.takeException(), isNull);
        expect(box(tester).controller.selection.extentOffset, lessThan(4));
        expect(await saved(tester), 'one\ntwo');
      });

      testWidgets('but a password copied with its line end is one line', (
        tester,
      ) async {
        await open(tester);
        await paste(tester, 'hunter2\n');
        expect(find.text('Several lines: show it to change it'), findsNothing);
        expect(await saved(tester), 'hunter2');
      });
    });

    testWidgets('writes the kind chosen by name', (tester) async {
      await open(tester);
      await tester.enterText(find.byKey(const Key('item-title')), 'Memo');
      await tester.enterText(find.byKey(const Key('field-value-0')), 'a');
      await tester.enterText(find.byKey(const Key('field-value-1')), 'b');
      if (find.text('Note').evaluate().isEmpty) {
        await tester.tap(find.text('Login'));
        await tester.pumpAndSettle();
      }
      await tester.tap(find.text('Note').last);
      await tester.pumpAndSettle();
      await tester.tap(find.widgetWithText(FilledButton, 'Add'));
      await tester.pumpAndSettle();
      expect(core.wrote!.kind, 'note');
      expect(core.wrote!.hosts, isEmpty);
    });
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

  test('every text can be read on its ground, in every look', () {
    for (final look in looks) {
      expect(checkLook(look), <String>[], reason: look.id);
    }
  });
}
