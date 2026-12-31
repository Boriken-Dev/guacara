import 'package:caney/caney.dart';
import 'package:flutter/services.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/agents.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/machines.dart';
import 'package:guacara/src/pairing_dialog.dart';
import 'package:guacara/src/sharing.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';
import 'memory_store.dart';

const _laptop = Machine(
  name: 'laptop',
  id: 'sha256:a1a1',
  address: '192.168.1.20:7722',
  access: MachineAccess.none,
  keys: [],
  secrets: [],
  write: [],
  ask: true,
);

void main() {
  late FakeCore core;
  setUp(() {
    core = FakeCore()
      ..add(
        'personal',
        unlocked: true,
        holds: [
          FakeItem('mail', title: 'Mail', values: {'password': 'x'}),
          FakeItem(
            'deploy',
            title: 'Deploy key',
            kind: 'key',
            values: {'private_key': 'k', 'public_key': 'p'},
            public: {'public_key'},
            kinds: {'private_key': 'key'},
          ),
        ],
      )
      ..add('work', password: 'w');
  });

  Future<void> open(WidgetTester tester, String? page) async {
    tester.view.physicalSize = const Size(1280, 1000);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final kept = <String, String>{};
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
    await tester.sendKeyDownEvent(LogicalKeyboardKey.control);
    await tester.sendKeyEvent(LogicalKeyboardKey.comma);
    await tester.sendKeyUpEvent(LogicalKeyboardKey.control);
    await tester.pumpAndSettle();
    if (page == null) return;
    await tester.tap(find.widgetWithText(SideRow, page));
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, Finder what) async {
    await tester.ensureVisible(what);
    await tester.pumpAndSettle();
    await tester.tap(what);
    await tester.pumpAndSettle();
  }

  bool isOn(WidgetTester tester, String title) => tester
      .widget<SettingsSwitch>(find.widgetWithText(SettingsSwitch, title))
      .value;

  testWidgets(
    'the SSH agent is off, offers nothing, and asks for a key added',
    (tester) async {
      await open(tester, 'SSH keys');
      expect(isOn(tester, 'Let programs sign in with your SSH keys'), isFalse);
      expect(find.text('No key is offered'), findsOneWidget);

      await press(tester, find.text('Let programs sign in with your SSH keys'));
      expect(core.shared.keys.on, isTrue);
      expect(find.text('/run/fake/agent.sock'), findsOneWidget);

      // Only keys can be chosen, and nothing of a vault that is locked.
      await press(tester, find.text('Add a key'));
      expect(find.text('Offer a key'), findsOneWidget);
      expect(find.byKey(const Key('grant-item-mail')), findsNothing);
      expect(find.byKey(const Key('grant-whole')), findsNothing);
      expect(find.text('Unlock a vault to choose from it.'), findsOneWidget);
      await press(tester, find.byKey(const Key('grant-item-deploy')));
      expect(find.textContaining('private key itself'), findsNothing);
      await press(tester, find.text('Add it'));
      expect(core.offered.single.item, 'deploy');
      expect(core.offered.single.ask, isTrue);
      expect(find.widgetWithText(SettingsRow, 'Deploy key'), findsOneWidget);

      await press(tester, find.text('Ask me each time'));
      expect(core.offered.single.ask, isFalse);
      expect(find.textContaining('unseen'), findsOneWidget);
      await press(tester, find.text('Remove'));
      expect(core.offered, isEmpty);
      await press(tester, find.text('Let programs sign in with your SSH keys'));
      expect(core.shared.keys.on, isFalse);
    },
  );

  testWidgets('another agent in the way is said in words, and tried again', (
    tester,
  ) async {
    core.keysFail = 'another program already answers at /run/fake/agent.sock';
    await open(tester, 'SSH keys');
    await press(tester, find.text('Let programs sign in with your SSH keys'));
    expect(find.textContaining('another program already'), findsOneWidget);
    core.keysFail = null;
    await press(tester, find.text('Try again'));
    expect(find.textContaining('another program already'), findsNothing);
    expect(core.shared.keys.at, isNotNull);
  });

  testWidgets('a program is listed, changed and forgotten on its page', (
    tester,
  ) async {
    core.known.addAll(const [
      Program(
        name: 'terminal',
        id: 'sha256:b2b2',
        path: '/usr/bin/terminal',
        access: ProgramAccess.read,
        secrets: [],
        write: [],
        ask: false,
      ),
      Program(
        name: 'stranger',
        id: 'sha256:c3c3',
        access: ProgramAccess.none,
        secrets: [],
        write: [],
        ask: true,
      ),
    ]);
    await open(tester, 'Other programs');
    expect(isOn(tester, 'Let other programs ask'), isFalse);
    await press(tester, find.text('Let other programs ask'));
    expect(core.shared.programs.on, isTrue);
    expect(
      find.text('May read every item, without asking you'),
      findsOneWidget,
    );
    expect(find.text('Refused'), findsOneWidget);

    await press(tester, find.text('Change').first);
    expect(find.text('/usr/bin/terminal'), findsOneWidget);
    await press(tester, find.text('Modify'));
    await press(tester, find.text('Ask me each time'));
    expect(core.known.first.access, ProgramAccess.modify);
    expect(core.known.first.ask, isTrue);
    expect(core.known.first.path, '/usr/bin/terminal');

    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Add a secret'));
    await press(tester, find.byKey(const Key('grant-item-mail')));
    await press(tester, find.text('Add it'));
    expect(core.known.first.secrets.single.item, 'mail');

    await press(tester, find.text('Forget this program'));
    expect(core.known.single.name, 'stranger');
    expect(find.text('Refused'), findsOneWidget);
  });

  testWidgets('letting machines in is off, and asks where to listen first', (
    tester,
  ) async {
    await open(tester, 'Other machines');
    expect(isOn(tester, 'Let paired machines in'), isFalse);
    expect(find.text('No machine is paired'), findsOneWidget);
    expect(find.text('desk'), findsOneWidget);
    await press(tester, find.text('Let paired machines in'));
    expect(core.shared.machines.on, isFalse, reason: 'nothing opens yet');
    expect(find.textContaining('Every network this computer'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('listen-address')), 'desk');
    await tester.pump();
    expect(find.textContaining('an address and a port'), findsOneWidget);
    await tester.enterText(
      find.byKey(const Key('listen-address')),
      '192.168.1.5:7722',
    );
    await tester.pump();
    expect(find.textContaining('and no other'), findsOneWidget);
    await press(tester, find.text('Let them in'));
    expect(core.shared.machines.at, '192.168.1.5:7722');
    expect(find.text('Listening at'), findsOneWidget);
    expect(isOn(tester, 'Tell this network that it is here'), isFalse);
    await press(tester, find.text('Tell this network that it is here'));
    expect(core.announces, isTrue);
  });

  testWidgets('a machine is looked for on the network only when asked', (
    tester,
  ) async {
    await open(tester, 'Other machines');
    await tester.tap(find.text('Pair a machine'));
    await tester.pumpAndSettle();
    await press(tester, find.text('Type a PIN here'));
    expect(core.listensToNetwork, isFalse);
    await press(tester, find.text('Find it on this network'));
    expect(core.listensToNetwork, isTrue);
    expect(find.textContaining('Looking.'), findsOneWidget);
    core.nearby = const Nearby(
      machines: [
        NearbyMachinesItem(name: 'attic\n', address: '192.0.2.7:7722'),
      ],
    );
    await tester.pump(PairingDialog.finds);
    await tester.pumpAndSettle();
    await press(tester, find.text('attic at 192.0.2.7:7722'));
    expect(
      tester
          .widget<TextField>(find.byKey(const Key('pairing-address')))
          .controller!
          .text,
      '192.0.2.7:7722',
    );
    expect(find.textContaining('The PIN is what proves'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(core.listensToNetwork, isFalse);
  });

  testWidgets('a PIN is shown here and ends with its dialog', (tester) async {
    core
      ..listen = '0.0.0.0:7722'
      ..sharedWith(
        machines: const SharingMachines(on: true, at: '0.0.0.0:7722'),
      );
    await open(tester, 'Other machines');
    await tester.tap(find.text('Pair a machine'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('pairing-name')), 'laptop');
    await press(tester, find.text('Modify'));
    expect(find.textContaining('add and change every item'), findsOneWidget);
    await tester.ensureVisible(find.text('Show a PIN'));
    await tester.tap(find.text('Show a PIN'));
    await tester.pump();
    expect((core.pairingAsked?.name, core.pairingAsked?.to), ('laptop', null));
    expect(core.pairingAsked?.access, PairingRequestAccess.modify);
    expect(core.pairingAsked?.ask, isTrue);
    core.pairs = const Pairing(
      step: PairingStep.shown,
      pin: '402917',
      endsIn: 90,
    );
    await tester.pump(PairingDialog.every);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('402917'), findsOneWidget);
    expect(find.textContaining('the port 7722'), findsOneWidget);
    expect(find.textContaining('90 seconds'), findsOneWidget);
    expect(find.textContaining('A wrong PIN came'), findsNothing);
    core.pairs = const Pairing(
      step: PairingStep.shown,
      pin: '550183',
      endsIn: 60,
      wrong: 1,
    );
    await tester.pump(PairingDialog.every);
    await tester.pump(const Duration(milliseconds: 300));
    expect(find.text('550183'), findsOneWidget);
    expect(find.textContaining('A wrong PIN came'), findsOneWidget);
    await tester.tap(find.text('Cancel'));
    await tester.pumpAndSettle();
    expect(core.pairingsStopped, 1);
    expect(find.text('550183'), findsNothing);
  });

  testWidgets('a PIN typed here pairs, and leads to what it may use', (
    tester,
  ) async {
    await open(tester, 'Other machines');
    await tester.tap(find.text('Pair a machine'));
    await tester.pumpAndSettle();
    // Nothing listens here, so no PIN can be shown.
    expect(find.textContaining('turn on “Let paired'), findsOneWidget);
    await tester.tap(find.text('Type a PIN here'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('pairing-name')), 'laptop');
    await tester.enterText(
      find.byKey(const Key('pairing-address')),
      '192.168.1.20:7722',
    );
    await tester.enterText(find.byKey(const Key('pairing-pin')), '402917');
    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Ask me each time'));
    expect(find.textContaining('unseen'), findsOneWidget);
    await tester.tap(find.text('Pair'));
    await tester.pump();
    expect(core.pairingAsked?.pin, '402917');
    expect(core.pairingAsked?.access, PairingRequestAccess.none);
    expect(core.pairingAsked?.ask, isFalse);
    core.pairs = const Pairing(
      step: PairingStep.failed,
      why: 'the PIN is not right',
    );
    await tester.pump(PairingDialog.every);
    await tester.pumpAndSettle();
    expect(find.textContaining('the PIN is not right'), findsOneWidget);
    // The PIN is not kept for another try.
    expect(find.text('402917'), findsNothing);
    await tester.enterText(find.byKey(const Key('pairing-pin')), '402918');
    await tester.pump();
    await tester.tap(find.text('Pair'));
    await tester.pump();
    core
      ..paired.add(_laptop)
      ..pairs = const Pairing(step: PairingStep.done, name: 'laptop');
    await tester.pump(PairingDialog.every);
    await tester.pumpAndSettle();
    expect(find.text('laptop is paired'), findsOneWidget);
    await tester.tap(find.text('Choose what it may use'));
    await tester.pumpAndSettle();
    expect(find.text('No key'), findsNothing);
    await press(tester, find.text('Advanced'));
    expect(find.text('No key'), findsOneWidget);
    expect(find.text('No secret'), findsOneWidget);
    expect(isOn(tester, 'Ask me each time'), isTrue);
  });

  testWidgets('a key under secrets is warned about, and under keys is not', (
    tester,
  ) async {
    core.paired.add(_laptop);
    await open(tester, 'Other machines');
    expect(find.text('May use nothing yet'), findsOneWidget);
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));

    await press(tester, find.text('Add a secret'));
    await press(tester, find.byKey(const Key('grant-item-mail')));
    expect(find.textContaining('private key itself'), findsNothing);
    expect(find.widgetWithText(FilledButton, 'Add it'), findsOneWidget);
    for (final whole in ['grant-item-deploy', 'grant-whole']) {
      await press(tester, find.byKey(Key(whole)));
      expect(find.textContaining('private key itself'), findsOneWidget);
      expect(find.textContaining('does not hand it over'), findsOneWidget);
      expect(find.widgetWithText(FilledButton, 'Do not add'), findsOneWidget);
      expect(find.widgetWithText(TextButton, 'Add it'), findsOneWidget);
    }
    await press(tester, find.text('Do not add'));
    expect(core.paired.single.secrets, isEmpty);

    await press(tester, find.text('Add a secret'));
    await press(tester, find.byKey(const Key('grant-item-mail')));
    await press(tester, find.text('Add it'));
    expect(core.paired.single.secrets.single.item, 'mail');

    await press(tester, find.text('Add a key'));
    await press(tester, find.byKey(const Key('grant-item-deploy')));
    expect(find.textContaining('private key itself'), findsNothing);
    await press(tester, find.text('Add it'));
    expect(core.paired.single.keys.single.item, 'deploy');

    await press(tester, find.text('Ask me each time'));
    expect(core.paired.single.ask, isFalse);
    await tester.ensureVisible(find.text('Remove this machine'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Remove this machine'));
    await tester.pump();
    await tester.pump(const Duration(milliseconds: 100));
    await tester.tap(find.text('Remove').last, warnIfMissed: false);
    await tester.pumpAndSettle();
    expect(core.paired, hasLength(1), reason: 'a double click removes nothing');
    await tester.pump(const Duration(milliseconds: 600));
    await press(tester, find.text('Remove').last);
    expect(core.paired, isEmpty);
    expect(find.text('No machine is paired'), findsOneWidget);
  });

  testWidgets(
    'the level of a machine is changed on its page, and the rest stays',
    (tester) async {
      core.paired.add(_laptop);
      await open(tester, 'Other machines');
      await press(tester, find.text('Change'));
      expect(find.textContaining('Nothing, until you add'), findsOneWidget);
      await press(tester, find.text('Full'));
      expect(core.paired.single.access, MachineAccess.full);
      expect(core.paired.single.address, _laptop.address);
      expect(core.paired.single.ask, isTrue);
      expect(find.textContaining('private keys themselves'), findsOneWidget);
      await press(tester, find.text('Read'));
      await press(tester, find.text('Advanced'));
      await press(tester, find.text('Add a place'));
      await press(tester, find.byKey(const Key('grant-whole')));
      await press(tester, find.text('Add it'));
      expect(core.paired.single.write.single.item, isNull);
      expect(core.paired.single.access, MachineAccess.read);
      await press(tester, find.text('Other machines').last);
      expect(
        find.text(
          'May read every item, write in one place, and asks you each time',
        ),
        findsOneWidget,
      );
    },
  );

  testWidgets('what no level includes is allowed act by act', (tester) async {
    core.paired.add(_laptop);
    await open(tester, 'Other machines');
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Allow something special'));
    await press(tester, find.byKey(const Key('grant-whole')));
    await press(tester, find.text('Add it'));
    expect(core.paired.single.beyond ?? const [], isEmpty);
    expect(isOn(tester, 'Use sessions'), isFalse);
    await press(tester, find.text('Use sessions'));
    await press(tester, find.text('Borrow for a time'));
    final given = core.paired.single.beyond!.single;
    expect((given.vault, given.item), ('personal', null));
    expect(
      (given.sessions, given.places, given.options, given.leases),
      (true, false, false, true),
    );
    await press(tester, find.text('Use sessions'));
    await press(tester, find.text('Borrow for a time'));
    expect(core.paired.single.beyond, isEmpty);
    expect(isOn(tester, 'Use sessions'), isFalse);
    await press(tester, find.bySemanticsLabel('Remove Everything in it'));
    expect(find.text('Use sessions'), findsNothing);
  });

  testWidgets('a machine over wss is known by its certificate', (tester) async {
    core.paired.add(_laptop);
    await open(tester, 'Other machines');
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));
    await press(tester, find.bySemanticsLabel('Change where it listens'));
    expect(find.byKey(const Key('machine-certificate')), findsNothing);
    await tester.enterText(
      find.byKey(const Key('machine-address')),
      'wss://laptop.example.org:7722',
    );
    await tester.pumpAndSettle();
    await tester.enterText(
      find.byKey(const Key('machine-certificate')),
      ' sha256:c1 ',
    );
    await press(tester, find.text('Save'));
    expect(core.paired.single.address, 'wss://laptop.example.org:7722');
    expect(core.paired.single.certificate, 'sha256:c1');
    expect(find.text('sha256:c1'), findsOneWidget);
  });

  testWidgets('how machines are let in has a usual way and a person’s own', (
    tester,
  ) async {
    await open(tester, 'Other machines');
    await press(tester, find.text('Limits and certificate'));
    expect(find.textContaining('at most: 32, as usual.'), findsOneWidget);
    await press(tester, find.bySemanticsLabel('Change: Links at once'));
    await tester.enterText(find.byKey(const Key('number')), 'many');
    await tester.pumpAndSettle();
    expect(find.text('Write a whole number'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('number')), '200');
    await press(tester, find.text('Save'));
    expect(core.serving, const Serving(mostLinks: 200));
    expect(find.textContaining('at most: 200.'), findsOneWidget);

    await press(tester, find.bySemanticsLabel('Change the certificate'));
    await tester.enterText(
      find.byKey(const Key('certificate-file')),
      '/etc/desk.pem',
    );
    await press(tester, find.text('Save'));
    expect(
      core.serving,
      const Serving(certificate: '/etc/desk.pem', mostLinks: 200),
    );
    await press(tester, find.bySemanticsLabel('Change: Links at once'));
    await tester.enterText(find.byKey(const Key('number')), '');
    await press(tester, find.text('Save'));
    expect(core.serving, const Serving(certificate: '/etc/desk.pem'));
  });

  testWidgets('one item is kept from a machine that may read the rest', (
    tester,
  ) async {
    core.paired.add(
      const Machine(
        name: 'laptop',
        id: 'sha256:a1a1',
        access: MachineAccess.read,
        keys: [],
        secrets: [],
        write: [],
        otherRules: ['work: deny key.use'],
        ask: true,
      ),
    );
    await open(tester, 'Other machines');
    expect(
      find.text(
        'May read every item, with one exception, and asks you each time',
      ),
      findsOneWidget,
    );
    await press(tester, find.text('Change'));
    expect(find.text('work: deny key.use'), findsOneWidget);
    await press(tester, find.text('Keep something back'));
    await press(tester, find.byKey(const Key('grant-item-mail')));
    await press(tester, find.text('Add it'));
    expect(core.paired.single.keptFrom?.single.item, 'mail');
    await press(tester, find.text('Ask me each time'));
    expect(core.paired.single.ask, isFalse);
    expect(core.paired.single.keptFrom, hasLength(1), reason: 'it stays');
    expect(core.paired.single.otherRules, hasLength(1));
    await press(tester, find.bySemanticsLabel('Remove Mail'));
    expect(core.paired.single.keptFrom, isEmpty);
    expect(core.paired.single.access, MachineAccess.read);
  });

  testWidgets('a machine has a level of its own for one folder', (
    tester,
  ) async {
    core.add(
      'personal',
      unlocked: true,
      places: true,
      holds: [
        FakeItem(
          'mail',
          title: 'Mail',
          values: {'password': 'x'},
          places: [
            ['Ops', 'Mail'],
          ],
        ),
      ],
    );
    core.paired.add(_laptop);
    await open(tester, 'Other machines');
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Choose a folder'));
    await press(tester, find.byKey(const Key('grant-folder-Ops')));
    await press(tester, find.text('Add it'));
    final given = core.paired.single.folders!.single;
    expect((given.vault, given.folder.join('/')), ('personal', 'Ops'));
    expect(given.access, MachineFoldersItemAccess.read);
    final row = find.byKey(const ValueKey('folder personal Ops'));
    await press(
      tester,
      find.descendant(of: row, matching: find.text('Modify')),
    );
    expect(
      core.paired.single.folders!.single.access,
      MachineFoldersItemAccess.modify,
    );
    await press(tester, find.text('Ask me each time'));
    expect(core.paired.single.folders, hasLength(1), reason: 'it stays');
    await press(tester, find.text('Other machines').last);
    expect(
      find.text('May use one folder as you chose, without asking you'),
      findsOneWidget,
    );
    await press(tester, find.text('Change'));
    await press(tester, find.bySemanticsLabel('Remove Ops'));
    expect(core.paired.single.folders, isEmpty);
  });

  testWidgets('a whole vault is kept from a program', (tester) async {
    core.known.add(
      const Program(
        name: 'terminal',
        id: 'sha256:b2b2',
        access: ProgramAccess.full,
        secrets: [],
        write: [],
        ask: false,
      ),
    );
    await open(tester, 'Other programs');
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Keep something back'));
    await press(tester, find.byKey(const Key('grant-whole')));
    await press(tester, find.text('Add it'));
    expect(core.known.single.keptFrom?.single.vault, 'personal');
    expect(core.known.single.keptFrom?.single.item, isNull);
    await press(tester, find.text('Other programs').last);
    expect(
      find.text('May do everything, with one exception, without asking you'),
      findsOneWidget,
    );
  });

  testWidgets(
    'scripts are answered once turned on, each with a key made here',
    (tester) async {
      core.known.add(
        const Program(
          name: 'terminal',
          id: 'sha256:b2b2',
          access: ProgramAccess.read,
          secrets: [],
          write: [],
          ask: false,
        ),
      );
      await open(tester, 'Scripts');
      expect(isOn(tester, 'Answer scripts that have a key'), isFalse);
      expect(find.text('There is no key'), findsOneWidget);
      expect(find.text('terminal'), findsNothing);
      await press(tester, find.text('Answer scripts that have a key'));
      expect(find.textContaining('Only this computer'), findsOneWidget);
      await tester.enterText(
        find.byKey(const Key('web-address')),
        '0.0.0.0:7723',
      );
      await tester.pump();
      expect(find.textContaining('HTTP is not encrypted'), findsOneWidget);
      await press(tester, find.text('Answer them'));
      expect(
        core.door.address,
        '0.0.0.0:7723',
        reason: 'warned of, not refused',
      );
      expect(find.text('http://0.0.0.0:7723/mcp'), findsOneWidget);
      expect(find.textContaining('HTTP is not encrypted'), findsOneWidget);

      await press(tester, find.text('Make a key'));
      await tester.enterText(find.byKey(const Key('key-name')), 'terminal');
      await tester.pump();
      await press(tester, find.text('Make the key'));
      expect(find.textContaining('with that name already'), findsOneWidget);
      await tester.enterText(find.byKey(const Key('key-name')), 'backup');
      await tester.pump();
      await press(tester, find.text('Read'));
      await press(tester, find.text('Make the key'));
      expect(find.text('guacara_made'), findsOneWidget);
      await press(tester, find.text('Done'));
      expect(find.text('guacara_made'), findsNothing);

      await press(tester, find.text('Advanced'));
      await press(tester, find.text('Let it run programs on this computer'));
      expect(core.known.last.runsPrograms, isTrue);
      expect(core.known.last.byKey, isTrue);
      await press(tester, find.text('Scripts').last);
      expect(
        find.text('May read every item, and asks you each time'),
        findsOneWidget,
      );

      await press(tester, find.text('Advanced'));
      await tester.enterText(find.byKey(const Key('add-origin')), '*');
      await press(tester, find.text('Add the page'));
      expect(core.door.origins, ['*']);
      expect(core.door.on, isTrue);
      await press(tester, find.text('Change'));
      await press(tester, find.text('Remove this key'));
      expect(core.known.single.name, 'terminal');
    },
  );

  testWidgets('an agent may do nothing until it is allowed', (tester) async {
    await open(tester, 'Agents');
    expect(find.text('It may read no secret'), findsOneWidget);
    expect(
      find.textContaining('change nothing and run nothing'),
      findsOneWidget,
    );
    expect(
      isOn(tester, 'Let an agent keep a secret it already knows'),
      isFalse,
    );
    expect(
      find.text('An agent can run nothing with a secret.'),
      findsOneWidget,
    );
    expect(
      find.textContaining('many can start other programs'),
      findsOneWidget,
    );
    final command = find.byType(CommandLine);
    await tester.scrollUntilVisible(
      command,
      200,
      scrollable: find
          .descendant(
            of: find.byType(AgentsPage),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    expect(tester.widget<CommandLine>(command).command, 'guacara mcp');

    await press(tester, find.text('The ones I name'));
    expect(find.text('No program is named'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('add-program')), ' git ');
    await press(tester, find.text('Add the program'));
    expect(core.policy.programs, ['git']);
    expect(find.text('No variable is named'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('add-variable')), 'TOKEN ');
    await press(tester, find.text('Add the variable'));
    expect(core.policy.variables, ['TOKEN']);
    expect(core.policy.programs, ['git'], reason: 'the rest stays');
    await press(tester, find.text('Any'));
    expect(find.textContaining('send it anywhere'), findsOneWidget);
    await press(
      tester,
      find.text('Let an agent keep a secret it already knows'),
    );
    expect(core.policy.acceptValues, isTrue);

    await press(tester, find.text('Add a secret'));
    await press(tester, find.byKey(const Key('grant-item-deploy')));
    expect(find.textContaining('read a private key itself'), findsOneWidget);
    await press(tester, find.text('Add it'));
    expect(core.policy.reveal.single.item, 'deploy');
    expect(core.policy.programs, ['git'], reason: 'the rest stays');
  });

  testWidgets('an agent writes only where it is let, and says no site', (
    tester,
  ) async {
    await open(tester, 'Agents');
    final nowhere = find.text('It may write nowhere');
    await tester.scrollUntilVisible(
      nowhere,
      200,
      scrollable: find
          .descendant(
            of: find.byType(AgentsPage),
            matching: find.byType(Scrollable),
          )
          .first,
    );
    await press(tester, find.text('Add a place'));
    await press(tester, find.byKey(const Key('grant-whole')));
    await press(tester, find.text('Add it'));
    expect(core.policy.write?.single.item, isNull);
    expect(nowhere, findsNothing);
    const sites = 'Let an agent say which sites a login is for';
    expect(isOn(tester, sites), isFalse);
    await press(tester, find.text(sites));
    expect(core.policy.hosts, isTrue);
    expect(core.policy.write, hasLength(1), reason: 'the rest stays');
    expect(core.policy.reveal, isEmpty);
    await press(
      tester,
      find.bySemanticsLabel('Remove Everything in it, and new items'),
    );
    expect(core.policy.write, isEmpty);
  });

  testWidgets('a vault of another machine is made by choosing the machine', (
    tester,
  ) async {
    core.paired.add(_laptop);
    await open(tester, null);
    await tester.tap(find.byIcon(Icons.shield_outlined).first);
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Add a vault'));
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('instance-name')), 'far');
    // Five types are a menu, which says the one chosen.
    await press(tester, find.text('File'));
    await press(tester, find.text('Another Guácara'));
    expect(find.textContaining('HOST:PORT'), findsNothing);
    await press(tester, find.widgetWithText(FilledButton, 'Add'));
    expect(find.text('Choose the machine that keeps it.'), findsOneWidget);
    await press(tester, find.byKey(const Key('machine-laptop')));
    await press(tester, find.widgetWithText(FilledButton, 'Add'));
    expect(core.saved?.provider, 'remote');
    expect(core.saved?.settings, {
      'address': '192.168.1.20:7722',
      'peer': 'sha256:a1a1',
    });
    expect(core.saved?.passesOn, isFalse);
  });

  testWidgets('what another machine keeps goes on only when it is turned on', (
    tester,
  ) async {
    core.paired.add(_laptop);
    core.add('far', unlocked: true, relays: true);
    core.settingsOf['far'] = const InstanceForm(
      name: 'far',
      provider: 'remote',
      settings: {'address': '192.168.1.20:7722', 'peer': 'sha256:a1a1'},
      placeholder: '*',
    );
    await open(tester, 'Other machines');
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Add a secret'));
    expect(find.byKey(const Key('grant-vault-personal')), findsOneWidget);
    expect(find.byKey(const Key('grant-vault-far')), findsNothing);
    await press(tester, find.text('Cancel'));

    await tester.tap(find.byIcon(Icons.shield_outlined).first);
    await tester.pumpAndSettle();
    await press(tester, find.byTooltip('More for far'));
    await press(tester, find.text('Edit'));
    final others = find.byKey(const Key('passes-on'));
    expect(tester.widget<SwitchListTile>(others).value, isFalse);
    final keys = find.byKey(const Key('passes-on-keys'));
    expect(keys, findsNothing);
    await press(tester, others);
    expect(tester.widget<SwitchListTile>(keys).value, isFalse);
    await press(tester, find.widgetWithText(FilledButton, 'Save'));
    expect(core.saved?.passesOn, isTrue);
    expect(core.saved?.passesOnKeys, isFalse);
    expect(core.saved?.signsSha1, isFalse);

    core.add('far', unlocked: true, relays: true, passesOn: true);
    await open(tester, 'Other machines');
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Add a key'));
    expect(find.byKey(const Key('grant-vault-far')), findsNothing);
    await press(tester, find.text('Cancel'));
    await press(tester, find.text('Add a secret'));
    expect(find.byKey(const Key('grant-vault-far')), findsOneWidget);
    await press(tester, find.text('Cancel'));

    core.add(
      'far',
      unlocked: true,
      relays: true,
      passesOn: true,
      passesOnKeys: true,
    );
    await open(tester, 'Other machines');
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Add a key'));
    expect(find.byKey(const Key('grant-vault-far')), findsOneWidget);
  });

  testWidgets('one vault of another machine is granted without its others', (
    tester,
  ) async {
    core.paired.add(_laptop);
    core.add(
      'far',
      unlocked: true,
      relays: true,
      passesOn: true,
      holds: [
        FakeItem('lab/mail', title: 'Mail', values: {'password': 'x'}),
        FakeItem('safe/bank', title: 'Bank', values: {'password': 'x'}),
      ],
    );
    await open(tester, 'Other machines');
    await press(tester, find.text('Change'));
    await press(tester, find.text('Advanced'));
    await press(tester, find.text('Add a secret'));
    expect(find.byKey(const Key('grant-inner-lab')), findsNothing);
    await press(tester, find.byKey(const Key('grant-vault-far')));
    expect(find.byKey(const Key('grant-inner-safe')), findsOneWidget);
    await press(tester, find.byKey(const Key('grant-inner-lab')));
    await press(tester, find.text('Add it'));
    expect(find.text('lab: Everything in it'), findsOneWidget);
    final given = core.paired.single.secrets.last;
    expect((given.vault, given.item), ('far', 'lab/'));
  });

  testWidgets('the library is asked only while something is on', (
    tester,
  ) async {
    var asked = 0;
    final counting = _Counting(() => asked++);
    final link = SharingLink(counting);
    await tester.pump(const Duration(seconds: 5));
    expect(asked, 1);
    await counting.serveKeys(true);
    await link.refresh();
    await tester.pump(SharingLink.every);
    await tester.pump(SharingLink.every);
    expect(asked, 4);
    link.dispose();
    await tester.pump(const Duration(seconds: 5));
    expect(asked, 4);
  });

  test('what listening opens is told by the address', () {
    expect(whatListeningOpens('0.0.0.0:7722'), contains('Every network'));
    expect(whatListeningOpens('[::]:7722'), contains('Every network'));
    expect(whatListeningOpens('127.0.0.1:7722'), contains('Only this'));
    expect(whatListeningOpens('10.1.2.3:7722'), contains('10.1.2.3'));
    for (final wrong in ['', ':7722', '10.1.2.3', 'desk:port', 'desk:70000']) {
      expect(whatListeningOpens(wrong), isNull, reason: wrong);
    }
  });

  test('what letting machines in opens is told for every carrier', () {
    expect(whatLettingInOpens('0.0.0.0:7722'), contains('Every network'));
    expect(whatLettingInOpens('wss://0.0.0.0:7722/vaults'), contains('Every'));
    expect(whatLettingInOpens('webtransport://127.0.0.1:1'), contains('Only'));
    expect(whatLettingInOpens('serial://COM3'), contains('serial line'));
    expect(whatLettingInOpens('pipe://vaults'), contains('Only this'));
    for (final wrong in ['', 'serial://', 'ftp://desk:1', 'wss://desk']) {
      expect(whatLettingInOpens(wrong), isNull, reason: wrong);
    }
  });

  test('a command is typed as it is run', () {
    expect(
      commandOf('guacara', ['--config', r'C:\My files\g.toml', 'mcp']),
      r'guacara --config "C:\My files\g.toml" mcp',
    );
  });
}

class _Counting extends FakeCore {
  _Counting(this._told);
  final void Function() _told;

  @override
  Future<Sharing> sharing() {
    _told();
    return super.sharing();
  }
}
