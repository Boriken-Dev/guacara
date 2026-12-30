import 'package:caney/caney.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guacara/src/core/core.dart';
import 'package:guacara/src/instance_dialog.dart';
import 'package:guacara/src/pick_path.dart';
import 'package:guacara/src/vault.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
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

  testWidgets(
    'a path is chosen as what it names, and a file to be made after a question',
    (tester) async {
      late BuildContext where;
      final vault = Vault(FakeCore());
      addTearDown(vault.dispose);
      await tester.pumpWidget(
        WindowsHost.wrap(
          MaterialApp(
            home: Builder(
              builder: (context) {
                where = context;
                return const SizedBox();
              },
            ),
          ),
        ),
      );
      Future<String?> pick(PathKind kind) => pickPath(
        where,
        vault,
        kind,
        choosers: (
          file: (_) async => 'a file',
          folder: (_) async => 'a folder',
          newFile: (_) async => 'a new file',
        ),
      );
      expect(await pick(PathKind.file), 'a file');
      expect(await pick(PathKind.folder), 'a folder');
      for (final (said, answer) in [
        ('It is there', 'a file'),
        ('A new file', 'a new file'),
        ('Cancel', null),
      ]) {
        final picked = pick(PathKind.newFile);
        await tester.pumpAndSettle();
        await tester.tap(find.text(said));
        await tester.pumpAndSettle();
        expect(await picked, answer, reason: said);
      }
    },
  );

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
