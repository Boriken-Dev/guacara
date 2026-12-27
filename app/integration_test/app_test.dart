// The app over the real library in its native file, with a configuration of one memory vault written for the
// run: `flutter test integration_test -d windows` (or macos, linux). It opens a window.
import 'dart:io';

import 'package:caney/caney.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/core/core.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';

import '../test/fake_clipboard.dart';
import '../test/memory_store.dart';

const _password = 'demo-unlock-61e';
const _secret = 'demo-mail-secret-2c4';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets(
    'locked, a wrong password, the right one, the items, one value, locked again',
    (tester) async {
      // The system's clipboard is a person's: the walk never reaches it.
      installClipboard();
      addTearDown(removeClipboard);
      // The test's window is not one the engine has, so typing stays with the test as well.
      tester.testTextInput.register();
      addTearDown(tester.testTextInput.unregister);
      final folder = Directory.systemTemp.createTempSync('guacara-app-');
      addTearDown(() => folder.deleteSync(recursive: true));
      final config = File('${folder.path}/guacara.cfg')
        ..writeAsStringSync('''
[instances.vault]
provider = "guacara_secrets_memory"
[instances.vault.settings]
password = "$_password"
[[instances.vault.settings.items]]
id = "mail"
title = "Mail"
kind = "login"
hosts = ["mail.example.test"]
fields = [{ name = "username", value = "ana", kind = "text", public = true }, { name = "password", value = "$_secret" }]
[[instances.vault.settings.items]]
id = "forge"
title = "Forge"
kind = "login"
places = ["Work/Servers"]
fields = [{ name = "password", value = "forge-secret" }]
''');
      final kept = <String, String>{};
      late final NativeCore core;
      // Browsers of the person's own are never let in: the link has a place of the run's own.
      final link = Platform.isWindows
          ? 'pipe:guacara-app-walk-$pid'
          : 'unix:${folder.path}/link';
      // As the app itself starts: its runner makes no window.
      WindowsHost.run(
        App(
          open: (name) => MemoryStore(kept, name),
          start: () async => core = await NativeCore.start(
            config: config.path,
            link: link,
            browserProfile: '${folder.path}/profile',
          ),
        ),
        mainWindow: const MainWindow(
          size: Size(1280, 800),
          title: 'Guácara walk',
        ),
      );
      Future<void> until(Finder finder) async {
        for (var i = 0; i < 300 && finder.evaluate().isEmpty; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
      }

      Future<void> settle() async {
        for (var i = 0; i < 50; i++) {
          await tester.pump(const Duration(milliseconds: 100));
        }
      }

      await until(find.text('vault is locked'));
      expect(find.text('vault is locked'), findsOneWidget);

      // The build brought the command, and a browser of the run's own is told of it. The macOS app brings none.
      if (!Platform.isMacOS) {
        final before = await core.browserSetup();
        expect(before.command, isNotNull);
        expect(before.browsers, isEmpty);
        final told = (await core.setUpBrowsers(true)).browsers.single;
        expect((told.works, told.own), (true, true));
        final version = await Process.run(told.program!, ['--version']);
        expect('${version.stdout}', startsWith('guacara '));
        expect((await core.agents()).command, before.command);
        expect((await core.setUpBrowsers(false)).browsers, isEmpty);
      }

      Future<void> unlock(String password) async {
        await tester.enterText(
          find.byKey(const Key('unlock-password')),
          password,
        );
        await tester.tap(find.widgetWithText(FilledButton, 'Unlock'));
        await settle();
      }

      await unlock('not-the-password');
      await until(find.text('That password is not right.'));
      expect(find.text('That password is not right.'), findsOneWidget);
      await unlock(_password);
      await until(find.text('Mail'));
      final said = find.byKey(const Key('unlock-said'));
      expect(
        find.text('Mail'),
        findsOneWidget,
        reason: said.evaluate().isEmpty
            ? 'the unlock view said nothing'
            : 'the unlock view said: ${tester.widget<Text>(said).data}',
      );

      // The folder its item sits in is drawn under the vault, and lists only that item.
      await until(find.text('Servers  (1)'));
      expect(find.text('Work'), findsOneWidget);
      await tester.tap(find.text('Servers  (1)'));
      await settle();
      expect(find.text('Forge'), findsOneWidget);
      expect(find.text('Mail'), findsNothing);
      await tester.tap(find.text('Forge'));
      await settle();
      expect(find.byTooltip('What is in Work / Servers'), findsOneWidget);
      await tester.tap(find.text('vault').first);
      await settle();

      await tester.tap(find.text('Mail'));
      await settle();
      expect(find.text('ana'), findsNWidgets(2), reason: 'row and item');
      expect(find.text(_secret), findsNothing);
      await tester.tap(find.byTooltip('Reveal password'));
      await until(find.text(_secret));
      expect(find.text(_secret), findsOneWidget);

      await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
      await tester.sendKeyEvent(LogicalKeyboardKey.keyL);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
      await until(find.text('vault is locked'));
      expect(find.text('vault is locked'), findsOneWidget);
      expect(find.text(_secret), findsNothing);

      // The browser link, through every slot it has.
      expect((await core.browsers()).on, isFalse);
      await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
      await tester.sendKeyEvent(LogicalKeyboardKey.comma);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
      await until(find.text('Fill and save logins in a browser'));
      expect(find.text('No browser is paired'), findsOneWidget);
      await tester.tap(find.text('Fill and save logins in a browser'));
      await settle();
      final on = await core.browsers();
      expect((on.on, on.why, on.question), (true, null, null));
      expect((await core.answerBrowser(7, true)).question, isNull);
      expect((await core.answerBrowserSave(7, 0)).question, isNull);
      expect((await core.forgetBrowser('nobody')).paired, isEmpty);
      await tester.tap(find.text('Fill and save logins in a browser'));
      await settle();
      expect((await core.browsers()).on, isFalse);
    },
  );
}
