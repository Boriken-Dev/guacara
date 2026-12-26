import 'dart:io';

import 'package:caney/sign_in.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';

/// What the systems call the app: its bundle, its `.desktop` file and the sender of its notices.
const appId = 'dev.boriken.guacara';

/// The version of `pubspec.yaml`, which a test holds this to.
const appVersion = '0.1.0';

/// Guácara's mark, from the drawings in `brand/`: the simpler one at 24 and below, the one for the theme's brightness
/// above, and one colour alone under high contrast. It says nothing to a screen reader: the name is beside it.
class GuacaraMark extends StatelessWidget {
  const GuacaraMark({super.key, required this.size});

  final double size;

  @override
  Widget build(BuildContext context) {
    final scheme = Theme.of(context).colorScheme;
    final one = MediaQuery.highContrastOf(context);
    return SvgPicture.asset(
      drawingFor(size, scheme.brightness, oneColour: one),
      width: size,
      height: size,
      colorFilter: one
          ? ColorFilter.mode(scheme.onSurface, BlendMode.srcIn)
          : null,
      excludeFromSemantics: true,
    );
  }

  static String drawingFor(
    double size,
    Brightness brightness, {
    bool oneColour = false,
  }) => switch ((size <= 24, oneColour)) {
    (true, true) => 'brand/mono-small.svg',
    (true, false) => 'brand/small.svg',
    (false, true) => 'brand/mono.svg',
    (false, false) =>
      brightness == Brightness.dark
          ? 'brand/mark.svg'
          : 'brand/mark-light.svg',
  };
}

/// The cave behind a page with no secret on it. What is written stands in its deepest tone, which is the page's own
/// colour. Under high contrast [child] is alone.
class CaveBackdrop extends StatelessWidget {
  const CaveBackdrop({super.key, this.drawn = true, required this.child});

  /// False leaves [child] alone.
  final bool drawn;
  final Widget child;

  /// Each tone of `brand/background.svg`, the rock first, and the theme's colour in its place.
  static final tones = <String, SignInColour>{
    '#2f5d8a': (scheme) => scheme.surfaceContainerHigh,
    '#265079': (scheme) => scheme.surfaceContainer,
    '#18385a': (scheme) => scheme.surfaceContainerLow,
    '#0c1c2e': (scheme) => scheme.surface,
  };

  @override
  Widget build(BuildContext context) {
    if (!drawn || MediaQuery.highContrastOf(context)) return child;
    final scheme = Theme.of(context).colorScheme;
    return SignInBackdrop(
      background: SignInBackground.svgAsset(
        'brand/background.svg',
        colours: tones,
        alignment: Alignment.bottomCenter,
        scrim: 0,
      ),
      brightness: scheme.brightness,
      base: scheme.surface,
      child: child,
    );
  }
}

/// The picture Windows shows beside the app's name on a notice: a file, so the one in the build's own assets. Null
/// elsewhere, where the bundle or the `.desktop` file has it.
String? noticeIcon() {
  if (!Platform.isWindows) return null;
  final folder = File(Platform.resolvedExecutable).parent.path;
  final icon = File('$folder\\data\\flutter_assets\\brand\\notice.png');
  return icon.existsSync() ? icon.path : null;
}
