import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/look.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/instance_dialog.dart';
import 'package:guacara/src/network.dart';
import 'package:guacara/src/vault.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';

void main() {
  late FakeCore core;
  setUp(() => core = FakeCore());

  Future<Vault> open(WidgetTester tester, Widget Function(Vault) page) async {
    tester.view.physicalSize = const Size(1000, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final vault = Vault(core);
    addTearDown(vault.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: guacaraLook.theme(Brightness.light),
        home: Material(child: page(vault)),
      ),
    );
    await tester.pumpAndSettle();
    return vault;
  }

  Future<void> press(WidgetTester tester, Finder what) async {
    await tester.ensureVisible(what);
    await tester.pumpAndSettle();
    await tester.tap(what);
    await tester.pumpAndSettle();
  }

  Finder box(String key) => find.descendant(
    of: find.byKey(Key(key)),
    matching: find.byType(EditableText),
  );

  testWidgets('a proxy is added, changed and removed', (tester) async {
    await open(tester, (vault) => NetworkPage(vault: vault));
    expect(find.text('None is added'), findsOneWidget);
    await press(tester, find.text('Add a way'));
    expect(find.text('Direct'), findsNothing, reason: 'it has no settings');

    await press(tester, find.widgetWithText(FilledButton, 'Add'));
    expect(find.text('Give it a name.'), findsOneWidget);
    await tester.enterText(find.byKey(const Key('route-name')), 'Office');
    await tester.enterText(box('form-field-http_proxy'), 'proxy.example:8080');
    await press(tester, find.widgetWithText(FilledButton, 'Add'));
    expect(core.networkWays['Office']!.kind, 'manual');
    expect(core.networkWays['Office']!.settings, {
      'http_proxy': 'proxy.example:8080',
    });
    expect(find.text('Manual proxy. No vault takes it'), findsOneWidget);

    await press(tester, find.text('Edit'));
    await tester.enterText(find.byKey(const Key('route-name')), 'Work');
    await press(tester, find.widgetWithText(FilledButton, 'Save'));
    expect(core.networkWays.keys, ['Work']);
    expect(core.networkWays['Work']!.settings, {
      'http_proxy': 'proxy.example:8080',
    });

    await press(tester, find.text('Remove'));
    await press(tester, find.widgetWithText(FilledButton, 'Remove'));
    expect(core.networkWays, isEmpty);
  });

  testWidgets('a vault takes the way chosen for it', (tester) async {
    core.networkWays['Office'] = const SavingRoute(
      name: 'Office',
      kind: 'manual',
    );
    core.add('home', unlocked: true);
    await open(
      tester,
      (vault) => Builder(
        builder: (context) => TextButton(
          onPressed: () => editInstance(context, vault, 'home'),
          child: const Text('open'),
        ),
      ),
    );
    Future<void> choose(String from, String to) async {
      await press(tester, find.text('open'));
      if (find.byKey(const Key('route')).hitTestable().evaluate().isEmpty) {
        await press(tester, find.text('Network'));
      }
      await press(tester, find.byKey(const Key('route')));
      expect(find.text('System'), findsNothing);
      await press(tester, find.text(to).last);
      await press(tester, find.widgetWithText(FilledButton, 'Save'));
    }

    await choose('As this computer is set up', 'Office');
    expect(core.saved!.route, 'Office');
    await choose('As this computer is set up', 'Direct');
    expect(core.saved!.route, 'direct');
  });
}
