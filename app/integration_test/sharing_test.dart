// What the app lets others use, over the real library: a program signs with a throwaway key through the app's SSH
// agent, and a second library is paired over localhost and reads a secret, each accepted once and refused once in the
// app's own dialogs. The agent answers at an endpoint of the run's own, which only the programs started here are told:
// `flutter test integration_test/sharing_test.dart -d windows` (or macos, linux). Needs `ssh-keygen`. It opens a window.
import 'dart:io';

import 'package:caney/caney.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/questions.dart';
import 'package:integration_test/integration_test.dart';
import 'package:material_ui/material_ui.dart';

import '../test/fake_clipboard.dart';
import '../test/memory_store.dart';

const _password = 'demo-unlock-61e';
const _secret = 'demo-mail-secret-2c4';

void main() {
  IntegrationTestWidgetsFlutterBinding.ensureInitialized();

  testWidgets(
    'a program signs and a machine reads, each when the person says yes',
    (tester) async {
      installClipboard();
      addTearDown(removeClipboard);
      // The test's window is not one the engine has, so typing stays with the test as well.
      tester.testTextInput.register();
      addTearDown(tester.testTextInput.unregister);
      final folder = Directory.systemTemp.createTempSync('guacara-share-');
      final path = folder.path.replaceAll(r'\', '/');
      final endpoint = Platform.isWindows
          ? r'\\.\pipe\guacara-share-walk-'
                '$pid'
          : '$path/agent.sock';

      // The system's own: one that comes with other tools may not know the pipes of Windows.
      final program = Platform.isWindows
          ? '${Platform.environment['SystemRoot']}/System32/OpenSSH/ssh-keygen.exe'
          : 'ssh-keygen';
      Future<ProcessResult> keygen(List<String> arguments) => Process.run(
        program,
        arguments,
        environment: {'SSH_AUTH_SOCK': endpoint},
      );
      final made = await keygen([
        '-q', '-t', 'ed25519', '-N', '', '-C', 'walk', '-f', '$path/key', //
      ]);
      expect(made.exitCode, 0, reason: '${made.stderr}');
      final private = File('$path/key').readAsStringSync();
      final public = File('$path/key.pub').readAsStringSync().trim();
      // What signs from here on has the public key alone.
      File('$path/key').deleteSync();
      File('$path/data').writeAsStringSync('data');

      File('$path/desk.toml').writeAsStringSync('''
[ssh_agent]
endpoint = '$endpoint'
[serve]
identity = "desk.pem"
[instances.vault]
provider = "guacara_secrets_memory"
[instances.vault.settings]
password = "$_password"
[[instances.vault.settings.items]]
id = "deploy"
title = "Deploy key"
kind = "key"
fields = [{ name = "private_key", kind = "key", value = """$private""" }, { name = "public_key", value = "$public", public = true }]
[[instances.vault.settings.items]]
id = "mail"
title = "Mail"
kind = "login"
fields = [{ name = "password", value = "$_secret", kind = "password" }]
''');
      File('$path/laptop.toml').writeAsStringSync('''
[serve]
identity = "laptop.pem"
''');
      String link(String name) => Platform.isWindows
          ? 'pipe:guacara-share-$name-$pid'
          : 'unix:$path/$name';

      final kept = <String, String>{};
      late final NativeCore desk;
      // As the app itself starts: its runner makes no window.
      WindowsHost.run(
        App(
          open: (name) => MemoryStore(kept, name),
          start: () async => desk = await NativeCore.start(
            config: '$path/desk.toml',
            link: link('desk'),
          ),
        ),
        mainWindow: const MainWindow(
          size: Size(1280, 800),
          title: 'Guácara sharing',
        ),
      );
      final laptop = await NativeCore.start(
        config: '$path/laptop.toml',
        link: link('laptop'),
      );

      Future<void> until(Finder finder, {bool gone = false}) async {
        for (var i = 0; i < 300 && finder.evaluate().isEmpty != gone; i++) {
          await tester.pump(const Duration(milliseconds: 50));
        }
        expect(finder, gone ? findsNothing : findsWidgets);
      }

      Future<void> press(Finder finder) async {
        await until(finder);
        await tester.ensureVisible(finder);
        await tester.pump(const Duration(milliseconds: 100));
        await tester.tap(finder);
        await tester.pump(const Duration(milliseconds: 300));
      }

      /// Presses [answer] in the question that comes up, once it takes a press.
      Future<void> say(String title, String answer) async {
        await until(find.text(title));
        // The library is not held up by a request that waits.
        final items = await desk
            .list('vault')
            .timeout(const Duration(seconds: 5));
        expect(items.items, hasLength(2));
        await tester.pump(questionSettles);
        await tester.pump(const Duration(milliseconds: 200));
        await tester.tap(find.text(answer));
        await until(find.text(title), gone: true);
      }

      await until(find.byKey(const Key('unlock-password')));
      await tester.enterText(
        find.byKey(const Key('unlock-password')),
        _password,
      );
      await press(find.widgetWithText(FilledButton, 'Unlock'));
      await until(find.text('Mail'));
      await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
      await tester.sendKeyEvent(LogicalKeyboardKey.comma);
      await tester.sendKeyUpEvent(LogicalKeyboardKey.control);

      await press(find.widgetWithText(SideRow, 'SSH keys'));
      await press(find.text('Let programs sign in with your SSH keys'));
      await until(find.text(endpoint));
      await press(find.text('Add a key'));
      await press(find.byKey(const Key('grant-item-deploy')));
      await press(find.text('Add it'));
      await until(find.widgetWithText(SettingsRow, 'Deploy key'));

      Future<ProcessResult> sign() => keygen([
        '-Y', 'sign', '-n', 'walk', '-f', '$path/key.pub', '$path/data', //
      ]);
      final signature = File('$path/data.sig');
      final signed = sign().then((ended) {
        if (ended.exitCode != 0) debugPrint('ssh-keygen: ${ended.stderr}');
        return ended;
      });
      await say('Use this key to sign in?', 'Use it');
      final accepted = await signed;
      expect(accepted.exitCode, 0, reason: '${accepted.stderr}');
      expect(signature.readAsStringSync(), contains('SSH SIGNATURE'));
      signature.deleteSync();
      final unsigned = sign();
      await say('Use this key to sign in?', 'Do not use it');
      expect((await unsigned).exitCode, isNot(0));
      expect(signature.existsSync(), isFalse);

      // A second library, as on another machine, is paired by the PIN this one shows.
      await press(find.widgetWithText(SideRow, 'Other machines'));
      await press(find.text('Let paired machines in'));
      await tester.enterText(
        find.byKey(const Key('listen-address')),
        '127.0.0.1:0',
      );
      await press(find.text('Let them in'));
      await until(find.text('Listening at'));
      final at = (await desk.sharing()).machines.at!;
      await press(find.text('Pair a machine'));
      await tester.enterText(find.byKey(const Key('pairing-name')), 'laptop');
      await tester.pump(const Duration(milliseconds: 100));
      await press(find.text('Show a PIN'));
      await until(find.byKey(const Key('pin')));
      final pin = tester.widget<Text>(find.byKey(const Key('pin'))).data!;
      await laptop.pairMachine(PairingRequest(name: 'desk', to: at, pin: pin));
      await press(find.text('Choose what it may use'));

      final known = (await laptop.machines()).machines.single;
      final made2 = await laptop.saveInstance(
        SavingInstance(
          name: 'far',
          provider: 'remote',
          settings: {'address': known.address, 'peer': known.id},
        ),
      );
      expect(made2.outcome, Outcome.done, reason: made2.why);
      const reference = 'secret:far/vault/mail#password';
      expect((await laptop.readField(reference)).outcome, Outcome.refused);

      await press(find.text('Advanced'));
      await press(find.text('Add a secret'));
      await press(find.byKey(const Key('grant-item-mail')));
      await press(find.text('Add it'));
      await until(find.widgetWithText(SettingsRow, 'Mail'));
      final read = laptop.readField(reference);
      // The library that asks is busy with it, and still says at once what waits there.
      await laptop.sharing().timeout(const Duration(seconds: 5));
      await say('Give this secret to another machine?', 'Give it');
      expect((await read).value, _secret);
      final again = laptop.readField(reference);
      await say('Give this secret to another machine?', 'Do not give it');
      final refused = await again;
      expect((refused.outcome, refused.value), (Outcome.refused, null));

      // The level is changed on its page: it may add now, and still not remove.
      await press(find.text('Modify'));
      await until(find.textContaining('add and change every item'));
      final added = laptop.write(
        'far',
        const Writing(
          item: 'vault/made',
          title: 'Made there',
          fields: [WritingFieldsItem(name: 'password', value: 'made-61b')],
        ),
      );
      await say('Let another machine add this item?', 'Add it');
      expect((await added).outcome, Outcome.done);
      expect((await desk.list('vault')).items, hasLength(3));
      final removed = await laptop.remove('secret:far/vault%2Fmade');
      expect(removed.outcome, Outcome.refused);

      await laptop.close();
      await tester.pumpWidget(
        const ViewCollection(views: []),
        wrapWithView: false,
      );
      // The app closes its library by itself; the folder is its own until then.
      for (var i = 0; i < 100 && folder.existsSync(); i++) {
        await tester.pump(const Duration(milliseconds: 100));
        try {
          folder.deleteSync(recursive: true);
        } on FileSystemException {
          continue;
        }
      }
      expect(folder.existsSync(), isFalse);
    },
  );
}
