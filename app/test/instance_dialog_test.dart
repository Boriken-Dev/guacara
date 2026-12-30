import 'dart:io';

import 'package:caney/caney.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/instance_dialog.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';
import 'memory_store.dart';

void main() {
  group('the types of vault offered', () {
    const memory = ProviderRow(
      id: 'guacara_secrets_memory',
      name: 'Memory',
      available: true,
      demonstration: true,
    );
    const file = ProviderRow(id: 'file', name: 'File', available: true);

    test('a release leaves out the one that forgets', () {
      expect(offeredProviders([memory, file], [], release: true), [file]);
      expect(offeredProviders([memory, file], [], release: false), [
        memory,
        file,
      ]);
    });

    test('a configuration that has one, as a demonstration, keeps it', () {
      final core = FakeCore()..add('demo', unlocked: true);
      expect(
        offeredProviders(
          [memory, file],
          core.rows.values.toList(),
          release: true,
        ),
        [memory, file],
      );
    });
  });

  test('a new vault\'s file is named after it, as every system takes it', () {
    final sep = Platform.pathSeparator;
    expect(vaultFile('there', 'Home'), 'there${sep}Home.vault');
    expect(vaultFile('there', ' a/b: c. '), 'there${sep}a_b_ c.vault');
    expect(vaultFile('there', 'con'), 'there${sep}_con.vault');
    expect(vaultFile('there', 'console'), 'there${sep}console.vault');
    expect(vaultFile('there', ' . '), isNull);
  });

  testWidgets('a new vault proposes its file, and keeps the one typed', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final core = FakeCore()..add('personal', unlocked: true);
    await tester.pumpWidget(
      WindowsHost.wrap(
        App(open: (name) => MemoryStore({}, name), start: () async => core),
      ),
    );
    await tester.pumpAndSettle();
    final name = find.byKey(const Key('instance-name'));
    final path = find.byKey(const Key('form-field-path'));
    String held() => tester
        .widget<EditableText>(
          find.descendant(of: path, matching: find.byType(EditableText)),
        )
        .controller
        .text;
    final folder = vaultsFolder((await core.config()).path);
    final sep = Platform.pathSeparator;
    Future<void> add() async {
      await tester.tap(find.byTooltip('Add a vault').first);
      await tester.pumpAndSettle();
    }

    await add();
    expect(held(), '');
    await tester.enterText(name, 'home');
    await tester.pumpAndSettle();
    expect(held(), '$folder${sep}home.vault');
    await tester.enterText(name, 'work');
    await tester.pumpAndSettle();
    expect(held(), '$folder${sep}work.vault');
    await tester.tap(find.widgetWithText(FilledButton, 'Add'));
    await tester.pumpAndSettle();
    expect(core.saved?.settings, {
      'path': '$folder${sep}work.vault',
      'create': true,
    });

    await add();
    await tester.enterText(path, 'elsewhere');
    await tester.enterText(name, 'third');
    await tester.pumpAndSettle();
    expect(held(), 'elsewhere');
    // Another type and back: what was typed is still there.
    await tester.tap(find.text('File'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('A cupboard'));
    await tester.pumpAndSettle();
    expect(path, findsNothing);
    await tester.tap(find.text('A cupboard'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('File').last);
    await tester.pumpAndSettle();
    expect(held(), 'elsewhere');
    // Leaving with changes asks.
    await tester.tap(find.widgetWithText(TextButton, 'Close'));
    await tester.pumpAndSettle();
    expect(name, findsOneWidget);
    expect(find.text('Discard'), findsWidgets);
  });

  testWidgets('a type of vault nothing here names is made from its own form', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    final core = FakeCore()..add('personal', unlocked: true);
    await tester.pumpWidget(
      WindowsHost.wrap(
        App(open: (name) => MemoryStore({}, name), start: () async => core),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Add a vault').first);
    await tester.pumpAndSettle();
    await tester.enterText(find.byKey(const Key('instance-name')), 'kitchen');
    await tester.tap(find.text('File'));
    await tester.pumpAndSettle();
    await tester.tap(find.text('A cupboard'));
    await tester.pumpAndSettle();
    expect(find.text('Room'), findsWidgets);
    expect(find.text('Shelf'), findsWidgets);
    expect(find.text('Machine'), findsNothing);
    await tester.tap(find.widgetWithText(FilledButton, 'Add'));
    await tester.pumpAndSettle();
    expect(core.saved?.provider, 'cupboard');
  });

  testWidgets('a setting that is a path has a button that chooses it', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 900);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      WindowsHost.wrap(
        App(
          open: (name) => MemoryStore({}, name),
          start: () async => FakeCore()..add('personal', unlocked: true),
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Add a vault').first);
    await tester.pumpAndSettle();
    final box = find.byKey(const Key('form-field-path'));
    await tester.enterText(box, '/vaults/typed');
    await tester.tap(find.byKey(const Key('form-pick-path')));
    await tester.pumpAndSettle();
    expect(find.text('Is the file there already?'), findsOneWidget);
    await tester.tap(find.text('Cancel').last);
    await tester.pumpAndSettle();
    expect(find.text('Is the file there already?'), findsNothing);
    expect(tester.widget<TextField>(box).controller?.text, '/vaults/typed');
  });

  testWidgets('a new vault begins as the first type that keeps things', (
    tester,
  ) async {
    tester.view.physicalSize = const Size(1280, 800);
    tester.view.devicePixelRatio = 1;
    addTearDown(tester.view.reset);
    await tester.pumpWidget(
      WindowsHost.wrap(
        App(
          open: (name) => MemoryStore({}, name),
          start: () async => FakeCore()..add('personal', unlocked: true),
        ),
      ),
    );
    await tester.pumpAndSettle();
    await tester.tap(find.byTooltip('Add a vault').first);
    await tester.pumpAndSettle();
    final choice = tester.widget<SegmentedChoice<String>>(
      find.byType(SegmentedChoice<String>).first,
    );
    expect(choice.selected, 'file');
  });
}
