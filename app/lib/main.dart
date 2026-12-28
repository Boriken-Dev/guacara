import 'dart:async';
import 'dart:io';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'settings.dart';
import 'shell.dart';
import 'src/brand.dart';
import 'src/browsers.dart';
import 'src/core/core.dart';
import 'src/quick.dart';
import 'src/sharing.dart';
import 'src/start.dart';
import 'src/vault.dart';
import 'store.dart';

/// Starts the library on the configuration a command line's `--config <file>` names, else `GUACARA_CONFIG`, else
/// the person's own. A later start on the same one brings the window of the first to the front, or with [quickWord] its
/// quick search, and ends.
Future<void> main(List<String> arguments) async {
  final named = configFrom(arguments);
  final config = named ?? Platform.environment['GUACARA_CONFIG'];
  final Stream<SecondStart>? starts;
  switch (await OneApp.claim(
    app: appId,
    key: placeOf(config),
    args: arguments,
  )) {
    case OneAppHandedOver():
      exit(0);
    case OneAppNotAnswering(:final why):
      return WindowsHost.run(
        CannotStart(why),
        mainWindow: const MainWindow(size: Size(640, 400), title: 'Guácara'),
      );
    case OneAppFirst(starts: final later):
      starts = later;
    case OneAppUnguarded(:final why):
      debugPrint('Nobody can tell whether Guácara runs already: $why');
      starts = null;
  }
  WidgetsFlutterBinding.ensureInitialized();
  // What starts at sign-in names no file, so one started on a file of its own offers none.
  final login = named == null ? LoginStart(app: appId, name: 'Guácara') : null;
  final quiet = await login?.begun(arguments) ?? false;
  final open = await openStores();
  Future<void> Function()? end;
  WindowsHost.run(
    App(
      open: open,
      start: () => NativeCore.start(config: config),
      notifier: AppNotifier(
        appName: 'Guácara',
        appId: appId,
        appIcon: noticeIcon(),
      ),
      starts: starts,
      login: login,
      atEnd: (work) => end = work,
    ),
    mainWindow: MainWindow(
      size: const Size(1280, 800),
      title: 'Guácara',
      startShown: !quiet,
      closing: MainClosing.hides,
      lastWork: () async => end?.call(),
    ),
    places: WindowPlaces(open('windows')),
  );
}

class App extends StatefulWidget {
  const App({
    super.key,
    required this.open,
    required this.start,
    this.notifier,
    this.starts,
    this.login,
    this.atEnd,
  });

  final OpenStore open;

  /// Opens the library; a test gives one of its own.
  final Future<Core> Function() start;

  /// Tells the person, while no window is looked at, that something waits for them. The app disposes it. Null tells
  /// nothing outside the window.
  final AppNotifier? notifier;

  /// Later starts of the app, each of which wants this one's window.
  final Stream<SecondStart>? starts;

  /// The start at sign-in, which the person turns on in the settings. Null offers none.
  final LoginStart? login;

  /// Takes what is to be done before the app ends: the vaults are locked and the library is closed.
  final ValueSetter<Future<void> Function()>? atEnd;

  @override
  State<App> createState() => _AppState();
}

/// The library once it is open, as the screens use it.
class _Library {
  const _Library(this.vault, this.link, this.sharing, this.quick);

  final Vault vault;
  final BrowserLink link;
  final SharingLink sharing;
  final QuickSearch quick;
}

class _AppState extends State<App> {
  late final _settings = Settings(widget.open('settings'));
  late final _layout = ShellLayout(store: widget.open('layout'));

  /// The library once it is open, or why it could not be.
  final _opened = ValueNotifier<(_Library?, String?)>((null, null));

  NotifyWhenAway? _notices;
  StreamSubscription<SecondStart>? _starts;
  late final ShellRoutes _routes = ShellRoutes(
    home: (context) => ValueListenableBuilder(
      valueListenable: _opened,
      builder: (context, opened, _) => switch (opened) {
        (
          _Library(:final vault, :final link, :final sharing, :final quick)?,
          _,
        ) =>
          Shell(
            settings: _settings,
            layout: _layout,
            routes: _routes,
            vault: vault,
            link: link,
            sharing: sharing,
            quick: quick,
            login: widget.login,
          ),
        (null, final failed?) => Material(
          child: EmptyState(
            icon: Icons.error_outline,
            title: 'The library could not be opened',
            body: failed,
            problem: true,
            // Closing the window does not end the app.
            actions: const [
              FilledButton(onPressed: quitApp, child: Text('Quit Guácara')),
            ],
          ),
        ),
        _ => const Material(child: Center(child: CircularProgressIndicator())),
      },
    ),
  );

  @override
  void initState() {
    super.initState();
    widget.atEnd?.call(_end);
    _starts = widget.starts?.listen(_startedAgain);
    unawaited(_begin());
  }

  Future<void> _startedAgain(SecondStart start) async {
    if (!await start.take()) return;
    // The one at sign-in finds the app there already, and wants no window.
    if (start.args.contains(widget.login?.word)) return;
    if (_opened.value.$1 case final library?
        when start.args.contains(quickWord)) {
      if (await library.quick.open()) return;
    }
    await _raise();
  }

  /// Asks the system for the keys that work in every program, which the person may have changed.
  void _followKeys() {
    final quick = _opened.value.$1?.quick;
    if (quick == null) return;
    unawaited(
      AnywhereKeys.follow(_settings.shortcuts, {
        'quick': () => unawaited(quick.toggle()),
      }),
    );
  }

  void _show(Found found) {
    _layout.select('vault');
    _routes.go('vault');
    _opened.value.$1?.vault
      ?..choose(found.vault)
      ..chooseItem(found.item.reference);
  }

  /// Brings the window to the front; false when the system kept it behind, or there is none that could be.
  Future<bool> _raise() async =>
      mounted && await (AppWindows.of(context).main?.raise() ?? false);

  // A call that waits for another machine's person can last minutes. Nobody waits for that here.
  Future<void> _end() async => _opened.value.$1?.vault.core.close().timeout(
    const Duration(seconds: 3),
    onTimeout: () {},
  );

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
      final link = BrowserLink(
        core,
        _settings,
        notices: _notices,
        raise: _raise,
      );
      final sharing = SharingLink(core, notices: _notices);
      link.addListener(() => vault.changed(link.now?.changes));
      sharing.addListener(() => vault.changed(sharing.now?.changes));
      final quick = QuickSearch(
        windows: AppWindows.of(context),
        vault: vault,
        settings: _settings,
        raise: _raise,
        show: _show,
      );
      _opened.value = (_Library(vault, link, sharing, quick), null);
      _settings.addListener(_followKeys);
      _followKeys();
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
    unawaited(_starts?.cancel());
    if (_opened.value case (
      _Library(:final vault, :final link, :final sharing, :final quick)?,
      _,
    )) {
      unawaited(AnywhereKeys.clear());
      unawaited(quick.dispose());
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
      child: AppearanceBuilder(
        appearance: _settings.appearance,
        builder: (context, look) => MaterialApp.router(
          title: 'Guácara',
          theme: look.theme,
          darkTheme: look.darkTheme,
          highContrastTheme: look.highContrastTheme,
          highContrastDarkTheme: look.highContrastDarkTheme,
          themeMode: look.themeMode,
          locale: look.locale,
          supportedLocales: look.supportedLocales,
          localizationsDelegates: look.localizationsDelegates,
          builder: look.builder,
          routerConfig: _routes.config,
        ),
      ),
    ),
  );
}
