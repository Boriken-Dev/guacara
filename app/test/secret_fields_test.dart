// Every field a form draws that is secret, or sits under something secret, is drawn obscured: the schemas the
// library serves (each provider's settings, the memory provider's action forms, in
// crates/guacara-app/describes/forms, which a Rust test keeps current), schemas marked secret only as a whole, the
// unlock form and the item editor.
import 'dart:convert';
import 'dart:io';

import 'package:caney/caney.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/main.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'fake_core.dart';
import 'memory_store.dart';

const _served = '../crates/guacara-app/describes/forms';

Map<String, Object?> _read(String path) =>
    (jsonDecode(File(path).readAsStringSync()) as Map).cast<String, Object?>();

/// The schemas the library serves for forms, by file name.
Map<String, Map<String, Object?>> _servedForms() => {
  for (final file
      in Directory(_served).listSync().whereType<File>().toList()
        ..sort((a, b) => a.path.compareTo(b.path)))
    file.uri.pathSegments.last: _read(file.path),
};

/// Schemas that mark a whole object, list, map or choice secret and nothing inside it.
final _wholes = <String, Map<String, Object?>>{
  'an object': {
    'type': 'object',
    'properties': {
      'login': {
        'type': 'object',
        'x-sensitive': true,
        'properties': {
          'user': {'type': 'string'},
          'key': {'type': 'string'},
        },
      },
    },
  },
  'a list of objects': {
    'type': 'object',
    'properties': {
      'codes': {
        'type': 'array',
        'writeOnly': true,
        'items': {
          'type': 'object',
          'properties': {
            'code': {'type': 'string'},
          },
        },
      },
    },
  },
  'a list of texts': {
    'type': 'object',
    'properties': {
      'words': {
        'type': 'array',
        'x-sensitive': true,
        'items': {'type': 'string'},
      },
    },
  },
  'a map': {
    'type': 'object',
    'properties': {
      'tokens': {
        'type': 'object',
        'x-sensitive': true,
        'additionalProperties': {'type': 'string'},
      },
    },
  },
  'an optional object': {
    'type': 'object',
    'properties': {
      'login': {
        'x-sensitive': true,
        'anyOf': [
          {
            'type': 'object',
            'properties': {
              'pin': {'type': 'string'},
            },
          },
          {'type': 'null'},
        ],
      },
    },
  },
};

/// A schema node's children, each with the form path it is drawn at: `[0]` for a list's first entry and `[k]` for
/// a map's entry `k`, the entries [_filled] makes.
Iterable<(String, Map<String, Object?>)> _children(
  Map<String, Object?> node,
  String path,
) sync* {
  final peeled = FieldSchema(node).node;
  final properties = peeled['properties'];
  if (properties is Map) {
    for (final MapEntry(:key, :value) in properties.entries) {
      if (value is Map) yield (memberPath(path, '$key'), value.cast());
    }
  }
  final items = peeled['items'];
  if (items is Map) yield (entryPath(path, 0), items.cast());
  final entries = peeled['additionalProperties'];
  if (entries is Map) yield (keyedPath(path, 'k'), entries.cast());
}

/// Every node with its path, and whether it is secret by its own mark or by one above it.
Iterable<(String, Map<String, Object?>, bool)> _walk(
  Map<String, Object?> node, [
  String path = '',
  bool under = false,
]) sync* {
  final secret = under || FieldSchema(node).sensitive;
  yield (path, node, secret);
  for (final (child, schema) in _children(node, path)) {
    yield* _walk(schema, child, secret);
  }
}

/// A value that gives each list one entry and each map the entry `k`, so the form draws every field.
Object? _filled(Map<String, Object?> node) {
  final peeled = FieldSchema(node).node;
  final type = peeled['type'];
  final kind = type is List ? type.firstWhere((t) => t != 'null') : type;
  if (peeled['properties'] is Map) {
    return {
      for (final MapEntry(:key, :value)
          in (peeled['properties'] as Map).entries)
        if (value is Map) '$key': _filled(value.cast()),
    };
  }
  return switch (kind) {
    'array' when peeled['items'] is Map => [
      _filled((peeled['items'] as Map).cast()),
    ],
    'object' when peeled['additionalProperties'] is Map => {
      'k': _filled((peeled['additionalProperties'] as Map).cast()),
    },
    'object' => <String, Object?>{},
    'boolean' => false,
    'integer' || 'number' => 0,
    _ => 'x',
  };
}

/// The control drawn for [path]: its own, else the nearest one above it, as a list of texts or a map is drawn as one
/// control at its own path.
Finder _drawnAt(String path) {
  var at = path;
  while (true) {
    final field = find.byKey(ValueKey('form-field-$at'));
    if (field.evaluate().isNotEmpty || at.isEmpty) return field;
    final up = at.replaceFirst(RegExp(r'(\.?[^.\[\]]+|\[[^\]]*\])$'), '');
    if (up == at) return field;
    at = up;
  }
}

bool _text(Map<String, Object?> node) {
  final type = FieldSchema(node).node['type'];
  return type == 'string' || (type is List && type.contains('string'));
}

/// The paths of [schema] that are secret, by their own mark or one above, yet not marked on themselves: what the
/// forms would draw as plain text.
List<String> _unmarked(Map<String, Object?> schema) => [
  for (final (path, node, secret) in _walk(schema))
    if (secret && !FieldSchema(node).sensitive) path.isEmpty ? '(root)' : path,
];

void main() {
  final served = _servedForms();

  test('the library serves the forms of every provider and an action', () {
    expect(
      served.keys,
      containsAll([
        'settings.guacara_secrets_memory.json',
        'settings.system.json',
        'settings.bitwarden.json',
        'action.memory.set_password.json',
      ]),
    );
  });

  test('the served schemas already mark each secret on the field', () {
    for (final MapEntry(:key, :value) in served.entries) {
      expect(_unmarked(value), isEmpty, reason: key);
    }
    // The walk sees a mark on a whole as unmarked fields.
    expect(_unmarked(_wholes['an object']!), ['login.user', 'login.key']);
  });

  for (final MapEntry(key: name, value: schema) in {
    ...served,
    ..._wholes,
  }.entries) {
    testWidgets('$name: each secret text field is drawn obscured', (
      tester,
    ) async {
      tester.view.physicalSize = const Size(1000, 6000);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      final model = FormModel(schema: schema, value: _filled(schema));
      addTearDown(model.dispose);
      await tester.pumpWidget(
        MaterialApp(
          home: Scaffold(
            body: SingleChildScrollView(child: IntakeFormView(model: model)),
          ),
        ),
      );
      await tester.pumpAndSettle();
      // Fields folded behind "more settings" are drawn too.
      for (final more
          in find
              .byWidgetPredicate(
                (w) =>
                    w.key is ValueKey<String> &&
                    (w.key! as ValueKey<String>).value.startsWith('form-more-'),
              )
              .evaluate()
              .toList()) {
        await tester.tap(find.byWidget(more.widget));
        await tester.pumpAndSettle();
      }
      var checked = 0;
      for (final (path, node, secret) in _walk(schema)) {
        if (!secret || !_text(node)) continue;
        final field = _drawnAt(path);
        expect(field, findsOneWidget, reason: '$name: $path is drawn');
        final boxes = tester.widgetList<EditableText>(
          find.descendant(of: field, matching: find.byType(EditableText)),
        );
        expect(boxes, isNotEmpty, reason: '$name: $path is a text box');
        for (final box in boxes) {
          expect(box.obscureText, isTrue, reason: '$name: $path is obscured');
        }
        checked++;
      }
      const none = {
        'settings.system.json',
        'settings.remote.json',
        // It names where a password is kept, and holds none.
        'route.manual.json',
      };
      if (!none.contains(name)) {
        expect(checked, greaterThan(0), reason: '$name has a secret to check');
      }
    });
  }

  group('in the app', () {
    late Map<String, String> kept;
    late FakeCore core;
    setUp(() {
      kept = {};
      core = FakeCore();
    });

    Future<void> start(WidgetTester tester) async {
      tester.view.physicalSize = const Size(1280, 900);
      tester.view.devicePixelRatio = 1;
      addTearDown(tester.view.reset);
      await tester.pumpWidget(
        WindowsHost.wrap(
          App(open: (name) => MemoryStore(kept, name), start: () async => core),
        ),
      );
      await tester.pumpAndSettle();
    }

    testWidgets('an unlock form marked secret as a whole obscures its fields', (
      tester,
    ) async {
      core
        ..add('bw', password: 'right')
        ..forms['bw'] = _wholes['an object']!;
      await start(tester);
      await tester.enterText(find.byKey(const Key('unlock-password')), 'right');
      await tester.tap(find.widgetWithText(FilledButton, 'Unlock'));
      await tester.pumpAndSettle();
      for (final path in ['login.user', 'login.key']) {
        final box = tester.widget<EditableText>(
          find.descendant(
            of: find.byKey(ValueKey('form-field-$path')),
            matching: find.byType(EditableText),
          ),
        );
        expect(box.obscureText, isTrue, reason: path);
      }
    });

    testWidgets(
      'a vault\'s secret settings are references: plain text with a picker, never dots',
      (tester) async {
        await start(tester);
        for (final (type, file) in [
          ('Bitwarden', 'settings.bitwarden.json'),
          ('File', 'settings.file.json'),
          ('Memory', 'settings.guacara_secrets_memory.json'),
        ]) {
          await tester.tap(find.widgetWithText(FilledButton, 'Add a vault'));
          await tester.pumpAndSettle();
          if (find.text(type).evaluate().isEmpty) {
            await tester.tap(find.byType(SegmentedChoice<String>));
            await tester.pumpAndSettle();
          }
          await tester.tap(find.text(type).last);
          await tester.pumpAndSettle();
          if (find.text('Advanced').evaluate().isNotEmpty) {
            await tester.ensureVisible(find.text('Advanced'));
            await tester.tap(find.text('Advanced'));
            await tester.pumpAndSettle();
          }
          final schema = served[file]!;
          var checked = 0;
          for (final (path, node, secret) in _walk(schema)) {
            // An entry of a list is drawn once the person adds one: the walk of the forms above covers it.
            if (!secret || !_text(node) || path.contains('[')) continue;
            final field = find.byKey(Key('reference-$path'));
            expect(field, findsOneWidget, reason: '$type: $path');
            final box = tester.widget<EditableText>(
              find.descendant(of: field, matching: find.byType(EditableText)),
            );
            expect(box.obscureText, isFalse, reason: '$type: $path');
            expect(
              find.byKey(Key('pick-reference-$path')),
              findsOneWidget,
              reason: '$type: $path has a picker',
            );
            checked++;
          }
          expect(checked, greaterThan(0), reason: type);
          await tester.tap(find.widgetWithText(TextButton, 'Close'));
          await tester.pumpAndSettle();
        }
      },
    );

    testWidgets('the item editor obscures every value that is not public', (
      tester,
    ) async {
      core.add(
        'vault',
        unlocked: true,
        holds: [
          FakeItem('a', title: 'A', values: {'password': 'p'}),
        ],
      );
      await start(tester);
      await tester.tap(find.byTooltip('Add an item').first);
      await tester.pumpAndSettle();
      await tester.tap(find.text('Add a field'));
      await tester.pumpAndSettle();
      final rows = find.byWidgetPredicate(
        (w) =>
            w.key is ValueKey<String> &&
            (w.key! as ValueKey<String>).value.startsWith('field-value-'),
      );
      expect(rows, findsNWidgets(3));
      for (var i = 0; i < 3; i++) {
        final row = find.byKey(Key('field-value-$i'));
        final box = tester.widget<EditableText>(
          find.descendant(of: row, matching: find.byType(EditableText)),
        );
        final secret = tester
            .widgetList<Switch>(find.byType(Switch))
            .elementAt(i)
            .value;
        expect(box.obscureText, secret, reason: 'field $i');
      }
    });
  });
}
