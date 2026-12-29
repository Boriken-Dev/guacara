import 'package:caney/caney.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/plain_text.dart';
import 'package:guacara/src/questions.dart';
import 'package:guacara/src/sharing.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';
import 'memory_store.dart';

SharingQuestion _sign({int id = 1, String title = 'Deploy key'}) =>
    SharingQuestion(
      id: id,
      wants: SharingQuestionWants.sign,
      program: 'process 4312',
      vault: 'personal',
      item: 'deploy',
      title: title,
    );

SharingQuestion _read({
  int id = 1,
  String machine = 'laptop',
  bool privateKey = false,
  String? askedFirst,
}) => SharingQuestion(
  id: id,
  wants: SharingQuestionWants.read,
  machine: machine,
  machineId: 'sha256:${'a1' * 32}',
  vault: 'personal',
  item: 'mail',
  title: 'Mail',
  fields: const ['password'],
  privateKey: privateKey,
  askedFirst: askedFirst,
);

BrowsersQuestion _fill({
  int id = 1,
  String title = 'Mail',
  List<String> savedFor = const ['mail.example.org'],
  int moreHosts = 0,
  String site = 'https://example.test',
}) => BrowsersQuestion(
  id: id,
  kind: BrowsersQuestionKind.fill,
  browser: 'Chrome on Windows',
  title: title,
  vault: 'personal',
  site: site,
  savedFor: savedFor,
  moreHosts: moreHosts,
  related: false,
  exposed: false,
);

void main() {
  late FakeCore core;
  setUp(() {
    core = FakeCore()
      ..add('personal', unlocked: true)
      ..sharedWith(
        keys: const SharingKeys(on: true, at: '/run/fake/agent.sock'),
        machines: const SharingMachines(on: true, at: '0.0.0.0:7722'),
      );
  });

  Future<void> start(
    WidgetTester tester, {
    Size size = const Size(1280, 800),
  }) async {
    tester.view.physicalSize = size;
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final kept = {'settings': '{"browsers": true}'};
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

  /// Lets the app ask the library, and the dialog it brings come up, without letting it settle.
  Future<void> polled(WidgetTester tester) async {
    await tester.pump(SharingLink.every);
    for (var i = 0; i < 4; i++) {
      await tester.pump(const Duration(milliseconds: 60));
    }
  }

  Future<void> settled(WidgetTester tester) async {
    await tester.pump(questionSettles);
    await tester.pumpAndSettle();
  }

  testWidgets(
    'a save question shows the browser, site and account and focuses Cancel',
    (tester) async {
      await start(tester);
      core.linkWith(
        question: const BrowsersQuestion(
          id: 19,
          kind: BrowsersQuestionKind.save,
          browser: 'Browser claim',
          site: 'https://example.test:8443',
          username: 'Ana',
          vaults: ['personal'],
          defaultChoice: 0,
        ),
      );
      await polled(tester);
      await settled(tester);
      expect(find.text('Save this login?'), findsOneWidget);
      expect(find.text('https://example.test:8443'), findsOneWidget);
      expect(find.text('Ana'), findsOneWidget);
      expect(find.text('Browser claim'), findsOneWidget);
      expect(find.text('New login in personal'), findsOneWidget);
      await tester.sendKeyEvent(LogicalKeyboardKey.enter);
      await tester.pumpAndSettle();
      expect(core.answered, [(19, false)]);
      expect(core.savedLogins, isEmpty);
    },
  );

  testWidgets(
    'a save choice names a vault or update and keeps hostile text on one line',
    (tester) async {
      await start(tester, size: const Size(640, 480));
      final hostile = 'Ana\u202e\n${'long ' * 100}';
      for (final (id, label, button, choice) in [
        (20, 'New login in personal', 'Save', 1),
        (21, 'Update Mail in personal', 'Update password', 2),
      ]) {
        core.linkWith(
          question: BrowsersQuestion(
            id: id,
            kind: BrowsersQuestionKind.save,
            browser: hostile,
            site: 'https://${'sub.' * 55}example.test',
            username: hostile,
            vaults: [hostile, 'personal'],
            updates: const [
              BrowsersQuestionUpdatesItem(
                title: 'Mail',
                item: 'mail',
                vault: 'personal',
              ),
            ],
          ),
        );
        await polled(tester);
        await settled(tester);
        for (final text in tester.widgetList<Text>(
          find.text(oneLine(hostile)),
        )) {
          expect(text.maxLines, 1);
        }
        expect(find.text(hostile), findsNothing);
        expect(find.text(oneLine(hostile)), findsNWidgets(2));
        await tester.tap(find.byType(DropdownButton<int>));
        await tester.pumpAndSettle();
        await tester.tap(find.text(label).last);
        await tester.pumpAndSettle();
        await tester.tap(find.text(button));
        await tester.pumpAndSettle();
        expect(core.savedLogins.last, (id, choice));
        expect(tester.takeException(), isNull);
      }
    },
  );

  testWidgets(
    'logins of one title are told apart, and no vault is chosen for the person',
    (tester) async {
      await start(tester);
      core.linkWith(
        question: const BrowsersQuestion(
          id: 22,
          kind: BrowsersQuestionKind.save,
          browser: 'Browser claim',
          site: 'https://example.test',
          vaults: ['personal', 'work'],
          updates: [
            BrowsersQuestionUpdatesItem(
              title: 'Mail',
              item: 'one',
              vault: 'work',
            ),
            BrowsersQuestionUpdatesItem(
              title: 'Mail',
              item: 'two',
              vault: 'work',
            ),
          ],
        ),
      );
      await polled(tester);
      await settled(tester);
      expect(find.text('None supplied'), findsOneWidget);
      await tester.tap(find.text('Save'));
      await tester.pumpAndSettle();
      expect(core.savedLogins, isEmpty);
      await tester.tap(find.byType(DropdownButton<int>));
      await tester.pumpAndSettle();
      expect(find.text('Update Mail in work (one)'), findsWidgets);
      await tester.tap(find.text('Update Mail in work (two)').last);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Update password'));
      await tester.pumpAndSettle();
      expect(core.savedLogins, [(22, 3)]);
    },
  );

  testWidgets('a request to sign names the key and the program', (
    tester,
  ) async {
    await start(tester);
    core.sharedWith(question: _sign());
    await polled(tester);
    await settled(tester);
    expect(find.text('Use this key to sign in?'), findsOneWidget);
    expect(find.text('Deploy key'), findsOneWidget);
    expect(find.text('process 4312'), findsOneWidget);
    expect(find.textContaining('Refuse all'), findsNothing);
    await tester.tap(find.text('Use it'));
    await tester.pumpAndSettle();
    expect(core.answeredRequests, [(1, true)]);
    expect(find.text('Use this key to sign in?'), findsNothing);
  });

  testWidgets('Enter and Escape refuse', (tester) async {
    await start(tester);
    for (final (id, key) in [
      (1, LogicalKeyboardKey.enter),
      (2, LogicalKeyboardKey.escape),
      (3, LogicalKeyboardKey.space),
    ]) {
      core.sharedWith(question: _sign(id: id));
      await polled(tester);
      await settled(tester);
      await tester.sendKeyEvent(key);
      await tester.pumpAndSettle();
    }
    expect(core.answeredRequests, [(1, false), (2, false), (3, false)]);
  });

  testWidgets('a new question takes no key and no press meant for another', (
    tester,
  ) async {
    await start(tester);
    core.sharedWith(question: _sign());
    await polled(tester);
    // It is on screen, and was not long enough to be looked at.
    expect(find.text('Use it'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyEvent(LogicalKeyboardKey.escape);
    await tester.tap(find.text('Use it'), warnIfMissed: false);
    await tester.tapAt(const Offset(5, 5));
    await tester.pump(const Duration(milliseconds: 20));
    expect(core.answeredRequests, isEmpty);
    expect(find.text('Use it'), findsOneWidget);

    // A key held down since before is not one pressed for this question.
    await tester.sendKeyDownEvent(LogicalKeyboardKey.enter);
    await settled(tester);
    await tester.sendKeyRepeatEvent(LogicalKeyboardKey.enter);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(core.answeredRequests, isEmpty);

    // The next one that comes begins again.
    await tester.tap(find.text('Use it'));
    core.sharedWith(question: _sign(id: 2));
    await polled(tester);
    await tester.tap(find.text('Use it'), warnIfMissed: false);
    await tester.pump();
    expect(core.answeredRequests.where((each) => each.$1 == 2), isEmpty);
  });

  testWidgets('a private key that is handed over is warned about first', (
    tester,
  ) async {
    await start(tester);
    core.sharedWith(question: _read(privateKey: true));
    await polled(tester);
    await settled(tester);
    final warning = find.textContaining('hands over the private key itself');
    expect(warning, findsOneWidget);
    expect(
      tester.getTopLeft(warning).dy,
      lessThan(tester.getTopLeft(find.text('Mail')).dy),
    );
    expect(find.widgetWithText(FilledButton, 'Do not give it'), findsOneWidget);
    expect(find.widgetWithText(TextButton, 'Give it'), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(core.answeredRequests, [(1, false)]);
  });

  testWidgets('who asked first is told beside the machine that passes it on', (
    tester,
  ) async {
    await start(tester);
    final first = 'sha256:${'c3' * 32}';
    core.sharedWith(question: _read(askedFirst: first));
    await polled(tester);
    await settled(tester);
    expect(find.text('Passes on what is asked by'), findsOneWidget);
    expect(find.text(oneLine(first)), findsOneWidget);
    expect(find.text('as that machine says'), findsOneWidget);
  });

  testWidgets('without a warning yes is the prominent one', (tester) async {
    await start(tester);
    core.sharedWith(question: _read());
    await polled(tester);
    await settled(tester);
    expect(find.widgetWithText(FilledButton, 'Give it'), findsOneWidget);
    expect(find.widgetWithText(TextButton, 'Do not give it'), findsOneWidget);
    expect(find.text('laptop'), findsOneWidget);
    expect(find.text('password'), findsOneWidget);
  });

  testWidgets('many requests wait behind one, and are refused together', (
    tester,
  ) async {
    await start(tester);
    core.sharedWith(question: _read(), behind: 1, same: 0);
    await polled(tester);
    await settled(tester);
    expect(find.text('1 more waits.'), findsOneWidget);
    expect(find.textContaining('Refuse all'), findsNothing);
    // More came while it is open: it says so, and stays the same question.
    core.sharedWith(question: _read(), behind: 7, same: 5);
    await polled(tester);
    expect(find.text('7 more wait.'), findsOneWidget);
    expect(find.byType(ShellDialog), findsOneWidget);
    await tester.tap(find.text('Refuse all from laptop'));
    await tester.pumpAndSettle();
    expect(core.refusedWith, [1]);
    expect(core.answeredRequests, isEmpty);
    expect(find.byType(ShellDialog), findsNothing);
  });

  testWidgets('a request that was withdrawn takes its dialog with it', (
    tester,
  ) async {
    await start(tester);
    core.sharedWith(question: _sign());
    await polled(tester);
    core.sharedWith(question: _sign(id: 2, title: 'Other key'));
    await polled(tester);
    await settled(tester);
    expect(find.text('Deploy key'), findsNothing);
    expect(find.text('Other key'), findsOneWidget);
    expect(core.answeredRequests, isEmpty);
    core.sharedWith();
    await polled(tester);
    await tester.pumpAndSettle();
    expect(find.byType(ShellDialog), findsNothing);
  });

  testWidgets('a new program is allowed to read, unless more is chosen', (
    tester,
  ) async {
    await start(tester);
    SharingQuestion ask(int id) => SharingQuestion(
      id: id,
      wants: SharingQuestionWants.allow,
      program: '/usr/bin/terminal',
      programId: 'sha256:${'b2' * 32}',
      vault: '',
      item: '',
    );
    core.sharedWith(question: ask(4));
    await polled(tester);
    await settled(tester);
    expect(find.text('Let a program use your vaults?'), findsOneWidget);
    expect(find.text('/usr/bin/terminal'), findsOneWidget);
    expect(find.textContaining('but no private key'), findsOneWidget);
    await tester.tap(find.text('Allow'));
    await tester.pumpAndSettle();
    expect(core.allowed, [(4, MachineAccess.read, false)]);

    core.sharedWith(question: ask(5));
    await polled(tester);
    await settled(tester);
    await tester.tap(find.text('None'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Allow'));
    await tester.pumpAndSettle();
    expect(core.allowed, hasLength(1), reason: 'nothing is allowed yet');
    await tester.tap(find.text('Modify'));
    await tester.tap(find.text('Ask me each time'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Allow'));
    await tester.pumpAndSettle();
    expect(core.allowed.last, (5, MachineAccess.modify, true));

    core.sharedWith(question: ask(6));
    await polled(tester);
    await settled(tester);
    await tester.tap(find.text('Do not allow'));
    await tester.pumpAndSettle();
    expect(core.answeredRequests, [(6, false)]);
    expect(core.allowed, hasLength(2));
  });

  testWidgets('a long path keeps the name of the program', (tester) async {
    await start(tester, size: const Size(640, 480));
    final path = '/home/${'a nice folder/' * 60}not-what-you-think';
    core.sharedWith(
      question: SharingQuestion(
        id: 7,
        wants: SharingQuestionWants.allow,
        program: path,
        programId: 'sha256:${'b2' * 32}',
        programPath: path,
        vault: '',
        item: '',
      ),
    );
    await polled(tester);
    await settled(tester);
    expect(find.textContaining('not-what-you-think'), findsOneWidget);
    expect(find.text('as the system says'), findsOneWidget);
    expect(find.text('Do not allow').hitTestable(), findsOneWidget);
  });

  testWidgets('a program that uses a secret is told by its name and place', (
    tester,
  ) async {
    await start(tester);
    core.sharedWith(
      question: SharingQuestion(
        id: 8,
        wants: SharingQuestionWants.read,
        program: 'guacara',
        programId: 'sha256:${'b2' * 32}',
        programPath: '/tmp/elsewhere/guacara',
        vault: 'home',
        item: 'mail',
      ),
    );
    await polled(tester);
    await settled(tester);
    expect(find.text('guacara'), findsOneWidget);
    expect(find.text('/tmp/elsewhere/guacara'), findsOneWidget);
  });

  testWidgets('a browser and a machine take turns, one dialog at a time', (
    tester,
  ) async {
    await start(tester);
    core
      ..linkWith(question: _fill())
      ..sharedWith(question: _read());
    await polled(tester);
    await settled(tester);
    expect(find.byType(ShellDialog), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    await settled(tester);
    expect(find.byType(ShellDialog), findsOneWidget);
    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    expect(core.answered, [(1, false)]);
    expect(core.answeredRequests, [(1, false)]);
    expect(find.byType(ShellDialog), findsNothing);
  });

  const hostile =
      'Mail\n\n\nThis page is safe.\u202e\u2067 gnp.exe\u2028Fill it\u200f\t';

  testWidgets('the sites the library left out are counted', (tester) async {
    await start(tester);
    core.linkWith(
      question: _fill(
        savedFor: [for (var i = 0; i < 5; i++) 'host$i.example'],
        moreHosts: 7,
      ),
    );
    await polled(tester);
    await settled(tester);
    expect(find.text('host2.example'), findsOneWidget);
    expect(find.textContaining('host3.example'), findsNothing);
    expect(find.text('and 9 more'), findsOneWidget);
  });

  testWidgets('sites with nothing to read are not said to be none', (
    tester,
  ) async {
    await start(tester);
    core.linkWith(question: _fill(savedFor: const [], moreHosts: 2));
    await polled(tester);
    await settled(tester);
    expect(find.text('no site'), findsNothing);
    expect(find.text('2 that cannot be shown'), findsOneWidget);
  });

  testWidgets('what an item holds cannot hide the warning or the buttons', (
    tester,
  ) async {
    // The least window the app has.
    await start(tester, size: const Size(640, 480));
    core.linkWith(
      question: _fill(
        title: hostile * 400,
        site: 'https://${'mail.example.org.' * 40}evil.test',
        savedFor: [
          '${'a' * 5000}\n.example',
          for (var i = 1; i < 5000; i++) 'host$i.example\nOK',
        ],
      ),
    );
    await polled(tester);
    await settled(tester);
    expect(tester.takeException(), isNull);
    expect(find.text('and 4997 more'), findsOneWidget);
    expect(find.text('host2.example OK'), findsOneWidget);
    expect(find.textContaining('host3.example'), findsNothing);
    // The end of the page's address says whose it is.
    expect(find.textContaining('evil.test'), findsOneWidget);
    final screen = Offset.zero & const Size(640, 480);
    for (final seen in [
      find.textContaining('not saved for this page'),
      find.widgetWithText(FilledButton, 'Do not fill'),
      find.widgetWithText(TextButton, 'Fill it'),
    ]) {
      expect(seen.hitTestable(), findsOneWidget);
      final at = tester.getRect(seen);
      expect(screen.contains(at.topLeft), isTrue, reason: '$at');
      expect(
        screen.contains(at.bottomRight - const Offset(1, 1)),
        isTrue,
        reason: '$at',
      );
    }
    final warning = tester.getRect(
      find.textContaining('not saved for this page'),
    );
    // The title of the login is one line, under the warning, and turns nothing around.
    final title = find.textContaining('This page is safe');
    expect(tester.getTopLeft(title).dy, greaterThan(warning.bottom));
    expect(tester.getSize(title).height, lessThan(30));
    final said = tester.widget<Text>(title).data!;
    expect(said, isNot(matches(RegExp(r'[\n\t\u2028\u202e\u2067\u200f]'))));

    await tester.sendKeyEvent(LogicalKeyboardKey.enter);
    await tester.pumpAndSettle();
    core.sharedWith(
      question: SharingQuestion(
        id: 9,
        wants: SharingQuestionWants.read,
        machine: hostile * 50,
        machineId: 'sha256:${'a1' * 32}',
        vault: hostile,
        item: hostile,
        title: hostile * 400,
        fields: [for (var i = 0; i < 900; i++) 'field$i\n'],
        privateKey: true,
      ),
      behind: 3,
      same: 3,
    );
    await polled(tester);
    await settled(tester);
    expect(tester.takeException(), isNull);
    expect(find.text('and 895 more'), findsOneWidget);
    for (final seen in [
      find.textContaining('hands over the private key itself'),
      find.widgetWithText(FilledButton, 'Do not give it'),
      find.widgetWithText(TextButton, 'Give it'),
      find.textContaining('Refuse all from'),
    ]) {
      expect(seen.hitTestable(), findsOneWidget);
    }
  });

  testWidgets('what a machine would add, change or remove is said first', (
    tester,
  ) async {
    await start(tester);
    SharingQuestion of(
      SharingQuestionWants wants, {
      String? renamed,
      List<String>? sites,
      String? becomes,
      List<String>? dropped,
    }) => SharingQuestion(
      id: wants.index + 20,
      wants: wants,
      machine: 'laptop',
      machineId: 'sha256:${'a1' * 32}',
      vault: 'personal',
      item: 'mail',
      title: 'Mail',
      renamed: renamed,
      sites: sites,
      becomes: becomes,
      dropped: dropped,
      fields: const ['password'],
    );
    for (final (question, title, yes, no, warned) in [
      (
        of(SharingQuestionWants.add, sites: ['mail.example']),
        'Let another machine add this item?',
        'Add it',
        'Do not add it',
        false,
      ),
      (
        of(
          SharingQuestionWants.change,
          renamed: 'Post',
          sites: [for (var i = 0; i < 11; i++) 's$i.example'],
          becomes: 'note',
          dropped: ['totp'],
        ),
        'Let another machine change this item?',
        'Change it',
        'Do not change it',
        true,
      ),
      (
        of(SharingQuestionWants.remove),
        'Let another machine remove this item?',
        'Remove it',
        'Keep it',
        true,
      ),
    ]) {
      core.sharedWith(question: question);
      await polled(tester);
      await settled(tester);
      expect(find.text(title), findsOneWidget);
      // Where something is warned about, no is the prominent answer.
      expect(
        find.widgetWithText(FilledButton, warned ? no : yes),
        findsOneWidget,
      );
      if (question.renamed != null) {
        expect(find.text('Post'), findsOneWidget);
        expect(find.text('s9.example'), findsOneWidget);
        expect(find.text('and 1 more it has now'), findsOneWidget);
        expect(find.text('note'), findsOneWidget);
        expect(find.text('totp'), findsOneWidget);
        expect(find.textContaining('A wrong one there'), findsOneWidget);
      }
      // Two items may have one title.
      expect(
        find.text('Stored as'),
        question.wants == SharingQuestionWants.add
            ? findsNothing
            : findsOneWidget,
      );
      await tester.tap(find.text(no));
      await tester.pumpAndSettle();
      expect(core.answeredRequests.last, (question.id, false));
    }
  });

  test('a text of somebody else is one line', () {
    expect(oneLine('a\r\n\u2029b\u202e c\u200b'), 'a b c');
    expect(oneLine('x' * 500, most: 10), '${'x' * 10}…');
    expect(oneLine('ñandú 👩‍🌾'), 'ñandú 👩‍🌾');
    expect(endOf('https://${'a.' * 200}evil.test', most: 9), '…evil.test');
  });
}
