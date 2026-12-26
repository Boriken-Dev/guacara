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

  testWidgets('a new vault begins as a file', (tester) async {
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
