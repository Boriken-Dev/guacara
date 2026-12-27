import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/look.dart';
import 'package:guacara/src/providers.dart';
import 'package:guacara/src/vault.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';

void main() {
  late FakeCore core;
  setUp(() => core = FakeCore());

  Future<void> open(WidgetTester tester, {String? chosen}) async {
    tester.view.physicalSize = const Size(1000, 1400);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final vault = Vault(core);
    addTearDown(vault.dispose);
    await tester.pumpWidget(
      MaterialApp(
        theme: guacaraLook.theme(Brightness.light),
        home: Material(
          child: ProvidersPage(vault: vault, choose: (_) async => chosen),
        ),
      ),
    );
    await tester.pumpAndSettle();
  }

  Future<void> press(WidgetTester tester, String text) async {
    await tester.tap(find.text(text));
    await tester.pumpAndSettle();
  }

  testWidgets('a library is added after a warning, and its type is offered', (
    tester,
  ) async {
    await open(tester, chosen: r'C:\providers\drawer.dll');
    expect(find.text('Bitwarden'), findsOneWidget);
    expect(find.text('Memory'), findsNothing, reason: 'for demonstrations');
    expect(find.text('None is added'), findsOneWidget);

    await press(tester, 'Add a library');
    expect(find.textContaining('every secret you open'), findsOneWidget);
    await press(tester, 'Cancel');
    expect(core.libraries, isEmpty);

    await press(tester, 'Add a library');
    await press(tester, 'Add it');
    expect(core.libraries, [r'C:\providers\drawer.dll']);
    expect(find.text('Drawer'), findsOneWidget);
    expect(find.text('drawer.dll'), findsOneWidget);

    await press(tester, 'Remove');
    expect(core.libraries, isEmpty);
  });

  testWidgets('one that does not load is told, and nothing chosen adds none', (
    tester,
  ) async {
    core.libraryFails = ['/opt/old.so: built for another version'];
    await open(tester);
    expect(find.textContaining('another version'), findsOneWidget);
    await press(tester, 'Add a library');
    expect(find.text('Add this library?'), findsNothing);
    expect(core.libraries, isEmpty);
  });

  test('the name of a file is the last part of its path', () {
    expect(plainFileName(r'C:\a\b.dll'), 'b.dll');
    expect(plainFileName('/opt/p/'), 'p');
    expect(plainFileName('/'), '/');
  });
}
