import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/look.dart';
import 'package:guacara/settings.dart';
import 'package:material_ui/material_ui.dart';

import 'memory_store.dart';

void main() {
  late Map<String, String> kept;
  setUp(() => kept = {});
  Settings open() => Settings(MemoryStore(kept, 'settings'));

  test('a change keeps what another window chose before it', () {
    final here = open(), there = open();
    var told = 0;
    there.addListener(() => told++);
    here.fields.setValue('theme', 'dark');
    there.take();
    there.take();
    expect((there.theme, told), (ThemeMode.dark, 1));
    expect(open().fields.read('theme'), 'dark');
  });

  test('a file that does not read leaves the settings as they begin', () {
    kept['settings'] = '{"theme": 3, "keys": 4}';
    expect(open().theme, ThemeMode.system);
  });

  testWidgets('the theme is chosen on the page and kept', (tester) async {
    final settings = open();
    await tester.pumpWidget(
      MaterialApp(
        theme: lookOf(Brightness.light),
        home: Material(child: SettingsPage(settings)),
      ),
    );
    await tester.tap(find.text('Dark'));
    await tester.pumpAndSettle();
    expect(open().theme, ThemeMode.dark);
    final copying = find.textContaining('cleared after 30 seconds');
    await tester.scrollUntilVisible(
      copying,
      200,
      scrollable: find.byType(Scrollable).first,
    );
    expect(copying, findsOneWidget);
  });
}
