import 'dart:async';
import 'dart:io';

import 'package:caney/caney.dart';
import 'package:flutter/foundation.dart';
import 'package:material_ui/material_ui.dart';

import 'look.dart';
import 'settings.dart';
import 'shell.dart';
import 'src/core/core.dart';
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
  const App({super.key, required this.open, required this.start});

  final OpenStore open;

  /// Opens the library; a test gives one of its own.
  final Future<Core> Function() start;

  @override
  State<App> createState() => _AppState();
}

class _AppState extends State<App> {
  late final _settings = Settings(widget.open('settings'));
  late final _layout = ShellLayout(store: widget.open('layout'));

  /// The library once it is open, or why it could not be.
  final _opened = ValueNotifier<(Vault?, String?)>((null, null));
  late final ShellRoutes _routes = ShellRoutes(
    home: (context) => ValueListenableBuilder(
      valueListenable: _opened,
      builder: (context, opened, _) => switch (opened) {
        (final vault?, _) => Shell(
          settings: _settings,
          layout: _layout,
          routes: _routes,
          vault: vault,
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
      _opened.value = (vault, null);
      await vault.refresh();
    } on Object catch (error) {
      if (mounted) _opened.value = (null, '$error');
    }
  }

  @override
  void dispose() {
    final (vault, _) = _opened.value;
    if (vault != null) {
      unawaited(vault.core.close());
      vault.dispose();
    }
    _opened.dispose();
    _routes.dispose();
    _layout.dispose();
    _settings.dispose();
    super.dispose();
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _settings,
    builder: (context, _) => MaterialApp.router(
      title: 'Guácara',
      theme: lookOf(Brightness.light),
      darkTheme: lookOf(Brightness.dark),
      themeMode: _settings.theme,
      routerConfig: _routes.config,
    ),
  );
}
