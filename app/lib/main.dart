import 'dart:async';
import 'dart:io';

import 'package:caney/caney.dart';
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';

import 'look.dart';
import 'settings.dart';
import 'shell.dart';
import 'src/brand.dart';
import 'src/browsers.dart';
import 'src/core/core.dart';
import 'src/sharing.dart';
import 'src/vault.dart';
import 'store.dart';

/// Starts the library on the configuration a command line's `--config <file>` names, else `GUACARA_CONFIG`, else
/// the person's own.
Future<void> main(List<String> arguments) async {
  WidgetsFlutterBinding.ensureInitialized();
  final open = await openStores();
  final config =
      configFrom(arguments) ?? Platform.environment['GUACARA_CONFIG'];
  WindowsHost.run(
    App(
      open: open,
      start: () => NativeCore.start(config: config),
      notifier: AppNotifier(
        appName: 'Guácara',
        appId: appId,
        appIcon: noticeIcon(),
      ),
    ),
    // The macOS runner makes no window, so that the app can open more than one.
    mainWindow: defaultTargetPlatform == TargetPlatform.macOS
        ? const MainWindow(size: Size(1280, 800), title: 'Guácara')
        : null,
  );
}

/// The file after `--config`, or in `--config=<file>`.
String? configFrom(List<String> arguments) {
  for (final (index, argument) in arguments.indexed) {
    if (argument.startsWith('--config=')) {
      return argument.substring('--config='.length);
    }
    if (argument == '--config' && index + 1 < arguments.length) {
      return arguments[index + 1];
    }
  }
  return null;
}

class App extends StatefulWidget {
  const App({
    super.key,
    required this.open,
    required this.start,
    this.notifier,
  });

  final OpenStore open;

  /// Opens the library; a test gives one of its own.
  final Future<Core> Function() start;

  /// Tells the person, while no window is looked at, that something waits for them. The app disposes it. Null tells
  /// nothing outside the window.
  final AppNotifier? notifier;

  @override
  State<App> createState() => _AppState();
}

/// The library once it is open, as the screens use it.
class _Library {
  const _Library(this.vault, this.link, this.sharing);

  final Vault vault;
  final BrowserLink link;
  final SharingLink sharing;
}

class _AppState extends State<App> {
  late final _settings = Settings(widget.open('settings'));
  late final _layout = ShellLayout(store: widget.open('layout'));

  /// The library once it is open, or why it could not be.
  final _opened = ValueNotifier<(_Library?, String?)>((null, null));

  NotifyWhenAway? _notices;
  late final ShellRoutes _routes = ShellRoutes(
    home: (context) => ValueListenableBuilder(
      valueListenable: _opened,
      builder: (context, opened, _) => switch (opened) {
        (_Library(:final vault, :final link, :final sharing)?, _) => Shell(
          settings: _settings,
          layout: _layout,
          routes: _routes,
          vault: vault,
          link: link,
          sharing: sharing,
        ),
        (null, final failed?) => Material(
          child: EmptyState(
            icon: Icons.error_outline,
            title: 'The library could not be opened',
            body: failed,
            problem: true,
          ),
        ),
        _ => const Material(child: Center(child: CircularProgressIndicator())),
      },
    ),
  );

  @override
  void initState() {
    super.initState();
    unawaited(_begin());
  }

  Future<void> _begin() async {
    try {
      final core = await widget.start();
      final vault = Vault(core);
      if (!mounted) {
        await core.close();
        return;
      }
      if (widget.notifier case final notifier?) {
        _notices = NotifyWhenAway(
          notifier: notifier,
          attended: AppWindows.of(context).attended,
        );
      }
      final link = BrowserLink(core, _settings, notices: _notices);
      final sharing = SharingLink(core, notices: _notices);
      _opened.value = (_Library(vault, link, sharing), null);
      await vault.refresh();
    } on Object catch (error) {
      if (mounted) _opened.value = (null, '$error');
    }
  }

  /// The person left. Nothing is unlocked as they come back: that takes the vault's own password.
  void _away(AwayReason _) {
    if (!_settings.locksAway) return;
    if (_opened.value.$1 case final library?) {
      unawaited(library.vault.lockAll());
    }
  }

  @override
  void dispose() {
    if (_opened.value case (
      _Library(:final vault, :final link, :final sharing)?,
      _,
    )) {
      link.dispose();
      sharing.dispose();
      unawaited(vault.core.close());
      vault.dispose();
    }
    _notices?.dispose();
    widget.notifier?.dispose();
    _opened.dispose();
    _routes.dispose();
    _layout.dispose();
    _settings.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _settings,
    builder: (context, _) => WhenAway(
      after: _settings.awayAfter,
      onAway: _away,
      child: MaterialApp.router(
        title: 'Guácara',
        theme: lookOf(Brightness.light),
        darkTheme: lookOf(Brightness.dark),
        themeMode: _settings.theme,
        routerConfig: _routes.config,
      ),
    ),
  );
}
