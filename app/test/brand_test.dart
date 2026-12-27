import 'dart:io';
import 'dart:ui' as ui;

import 'package:caney/appearance.dart';
import 'package:caney/sign_in.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guacara/look.dart';
import 'package:guacara/src/about.dart';
import 'package:guacara/src/brand.dart';
import 'package:material_ui/material_ui.dart';

/// The data of each path in a drawing.
List<String> _paths(String file) => [
  for (final path in RegExp(
    r'<path[^>]*? d="([^"]+)"',
  ).allMatches(File(file).readAsStringSync()))
    path[1]!,
];

void main() {
  test('every form of the mark is the one drawing', () {
    final mark = _paths('brand/mark.svg'), small = _paths('brand/small.svg');
    expect(_paths('brand/mark-light.svg'), mark);
    expect(_paths('brand/mono.svg'), [mark.join(' ')]);
    expect(_paths('brand/mono-small.svg'), [small.join(' ')]);
    // On the icon the tile is the rock.
    expect(_paths('brand/icon.svg'), mark.skip(1));
  });

  test('the version is the package\'s', () {
    final pubspec = File('pubspec.yaml').readAsStringSync();
    expect(pubspec, contains('\nversion: $appVersion+'));
  });

  test('every tone of the cave is one the drawing has', () {
    final drawing = File('brand/background.svg').readAsStringSync();
    final used = {
      for (final fill in RegExp('fill="(#[^"]+)"').allMatches(drawing))
        fill[1]!.toLowerCase(),
    };
    expect(used, CaveBackdrop.tones.keys.toSet());
  });

  for (final brightness in Brightness.values) {
    test('text is read on every tone of the cave, $brightness', () {
      for (final look in looks) {
        final scheme = look.theme(brightness).colorScheme;
        for (final MapEntry(key: tone, value: colour)
            in CaveBackdrop.tones.entries) {
          for (final (name, text) in [
            ('text', scheme.onSurface),
            ('muted', scheme.onSurfaceVariant),
            ('danger', scheme.error),
            ('accent', scheme.primary),
          ]) {
            expect(
              contrastRatio(text, colour(scheme)),
              greaterThanOrEqualTo(look == BasicLooks.contrast ? 7 : 4.5),
              reason: '$name on $tone in ${look.id}',
            );
          }
        }
      }
    });

    testWidgets('the mark is painted, $brightness', (tester) async {
      Future<Set<int>> painted(double size, {bool highContrast = false}) async {
        final key = GlobalKey();
        await tester.pumpWidget(
          MaterialApp(
            theme: guacaraLook.theme(brightness),
            home: MediaQuery(
              data: MediaQueryData(highContrast: highContrast),
              child: Center(
                child: RepaintBoundary(
                  key: key,
                  child: GuacaraMark(size: size),
                ),
              ),
            ),
          ),
        );
        await tester.pumpAndSettle();
        final seen = <int>{};
        await tester.runAsync(() async {
          final image =
              await (key.currentContext!.findRenderObject()!
                      as RenderRepaintBoundary)
                  .toImage();
          final bytes = (await image.toByteData(
            format: ui.ImageByteFormat.rawStraightRgba,
          ))!;
          for (var at = 0; at < bytes.lengthInBytes; at += 4) {
            if (bytes.getUint8(at + 3) == 255) seen.add(bytes.getUint32(at));
          }
          image.dispose();
        });
        return seen;
      }

      const light = 0xFFC66BFF, night = 0x0C1C2EFF;
      expect(await painted(96), containsAll([light, night]));
      expect(await painted(20), containsAll([light, night]));
      final ink = guacaraLook
          .theme(brightness)
          .colorScheme
          .onSurface
          .toARGB32();
      expect(await painted(96, highContrast: true), {
        (ink & 0xFFFFFF) << 8 | 0xFF,
      });
    });
  }

  testWidgets('nothing is drawn behind a page under high contrast', (
    tester,
  ) async {
    Future<void> show({required bool highContrast}) => tester.pumpWidget(
      MaterialApp(
        home: MediaQuery(
          data: MediaQueryData(highContrast: highContrast),
          child: const CaveBackdrop(child: Text('here')),
        ),
      ),
    );
    await show(highContrast: false);
    await tester.pumpAndSettle();
    expect(find.byType(SvgPicture), findsOneWidget);
    await show(highContrast: true);
    await tester.pumpAndSettle();
    expect(find.byType(SvgPicture), findsNothing);
    expect(find.text('here'), findsOneWidget);
  });

  testWidgets('About says the version and the license, and opens the others', (
    tester,
  ) async {
    await tester.pumpWidget(
      MaterialApp(
        theme: guacaraLook.theme(Brightness.light),
        home: const Material(child: AboutGuacara()),
      ),
    );
    expect(find.text('Guácara $appVersion'), findsOneWidget);
    expect(find.textContaining('Mozilla Public License 2.0'), findsOneWidget);
    await tester.tap(find.text('Licenses'));
    await tester.pumpAndSettle();
    expect(find.byType(LicensePage), findsOneWidget);
  });
}
