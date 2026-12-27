import 'dart:convert';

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
    here.fields.setValue('away', '5');
    here.appearance.choose(mode: ThemeMode.dark);
    there.take();
    there.take();
    expect(
      (there.appearance.mode, there.awayAfter, told),
      (ThemeMode.dark, const Duration(minutes: 5), 1),
    );
    expect(open().fields.read('away'), '5');
  });

  test('a file that does not read leaves the settings as they begin', () {
    kept['settings'] = '{"mode": 3, "keys": 4}';
    expect(open().appearance.mode, ThemeMode.system);
  });

  test('the look and the mode are two choices, kept apart', () {
    final settings = open();
    expect(settings.appearance.look.id, 'guacara');
    settings.appearance.choose(look: 'paper');
    settings.appearance.choose(mode: ThemeMode.dark);
    settings.fields.setValue('away', 'never');
    expect(jsonDecode(kept['settings']!), {
      'keys': <String, Object?>{},
      'away': 'never',
      'look': 'paper',
      'mode': 'dark',
      'language': '',
    });
    final again = open();
    expect(
      (again.appearance.look.id, again.appearance.mode, again.locksAway),
      ('paper', ThemeMode.dark, false),
    );
  });

  test('a mode kept under the name it had goes on, and a new one wins', () {
    for (final (text, mode) in [
      ('{"theme": "dark"}', ThemeMode.dark),
      ('{"theme": "system"}', ThemeMode.system),
      ('{"theme": 3}', ThemeMode.system),
      ('{"theme": "dark", "mode": "light"}', ThemeMode.light),
    ]) {
      kept['settings'] = text;
      final settings = open();
      expect(settings.appearance.mode, mode, reason: text);
      settings.browsers = true;
      expect(jsonDecode(kept['settings']!), isNot(contains('theme')));
    }
  });

  testWidgets('the mode is chosen on the page and kept', (tester) async {
    final settings = open();
    await tester.pumpWidget(
      MaterialApp(
        theme: guacaraLook.theme(Brightness.light),
        home: Material(child: SettingsPage(settings)),
      ),
    );
    await tester.tap(find.text('Dark'));
    await tester.pumpAndSettle();
    expect(open().appearance.mode, ThemeMode.dark);
    expect(find.text('Language'), findsNothing);
    final copying = find.textContaining('cleared after 30 seconds');
    await tester.scrollUntilVisible(
      copying,
      200,
      scrollable: find.byType(Scrollable).first,
    );
    expect(copying, findsOneWidget);
  });
}
