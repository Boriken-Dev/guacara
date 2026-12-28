import 'dart:async';

import 'package:caney/caney.dart';
import 'package:flutter_svg/flutter_svg.dart';
import 'package:material_ui/material_ui.dart';

import 'browsers.dart';
import 'core/core.dart';
import 'quick.dart';
import 'sharing.dart';
import 'vault.dart';

/// What the icon in the tray tells, each by its shape: a system may colour the icon as it likes.
enum TrayMark {
  /// The cave with the keyhole: no vault that can be locked is open.
  locked,

  /// The cave alone.
  open,

  /// A dot at the corner: something waits for the person.
  asks,
}

/// Keeps the app's icon in the tray while [child] is there, and hides what is revealed as the window goes. No name of a vault
/// or an item is in the icon's words, which anybody at the screen may read.
class TrayIcon extends StatefulWidget {
  const TrayIcon({
    super.key,
    required this.vault,
    required this.link,
    required this.sharing,
    required this.quick,
    required this.onSearch,
    required this.onSettings,
    required this.child,
  });

  final Vault vault;
  final BrowserLink link;
  final SharingLink sharing;
  final QuickSearch quick;

  /// The main window's own search, where there is no small window.
  final VoidCallback onSearch;
  final VoidCallback onSettings;
  final Widget child;

  @override
  State<TrayIcon> createState() => _TrayIconState();
}

typedef _Told = ({int open, bool waits});

class _TrayIconState extends State<TrayIcon> {
  late final _all = Listenable.merge([
    widget.vault,
    widget.link,
    widget.sharing,
  ]);

  MainWindowHandle? _main;
  AppTray? _tray;
  _Drawings? _drawings;
  _Told? _told;

  @override
  void initState() {
    super.initState();
    _all.addListener(_look);
    unawaited(_show());
  }

  @override
  void didChangeDependencies() {
    super.didChangeDependencies();
    final main = AppWindows.of(context).main;
    if (main == _main) return;
    _main?.shown.removeListener(_away);
    _main = main?..shown.addListener(_away);
  }

  @override
  void dispose() {
    _all.removeListener(_look);
    _main?.shown.removeListener(_away);
    unawaited(_remove(_tray, _drawings));
    super.dispose();
  }

  static Future<void> _remove(AppTray? tray, _Drawings? drawings) async {
    await tray?.remove();
    drawings?.dispose();
  }

  Future<void> _show() async {
    final drawings = await _Drawings.load();
    if (!mounted) return drawings.dispose();
    _drawings = drawings;
    final told = _told = _now;
    final tray = await AppTray.show(
      look: _lookOf(told, drawings),
      onOpen: _open,
      menu: _menu,
    );
    if (!mounted) return _remove(tray, null);
    _tray = tray;
    _look();
  }

  Iterable<InstanceRow> get _openRows =>
      (widget.vault.rows ?? const <InstanceRow>[]).where(
        (row) => row.state == InstanceRowState.unlocked && row.canLock == true,
      );

  _Told get _now => (
    open: _openRows.length,
    waits: widget.link.question != null || widget.sharing.question != null,
  );

  void _look() {
    final now = _now;
    final (tray, drawings) = (_tray, _drawings);
    if (now == _told || tray == null || drawings == null) return;
    _told = now;
    tray.update(_lookOf(now, drawings));
  }

  static TrayLook _lookOf(_Told told, _Drawings drawings) {
    final mark = switch (told) {
      (open: _, waits: true) => TrayMark.asks,
      (open: 0, waits: _) => TrayMark.locked,
      _ => TrayMark.open,
    };
    return TrayLook(
      tooltip: switch (told) {
        (open: _, waits: true) => 'Guácara: a question waits for you',
        (open: 0, waits: _) => 'Guácara: locked',
        (open: 1, waits: _) => 'Guácara: 1 vault open',
        (:final open, waits: _) => 'Guácara: $open vaults open',
      },
      paint: (canvas, size, bar) =>
          drawings.paint(canvas, size, bar, mark, open: told.open > 0),
    );
  }

  void _open() => unawaited(_main?.raise());

  Future<void> _search() async {
    if (await widget.quick.open() || !mounted) return;
    _open();
    widget.onSearch();
  }

  List<TrayItem> _menu() {
    final now = _now;
    return [
      TrayItem(
        now.waits ? 'Open Guácara (a question waits)' : 'Open Guácara',
        onPressed: _open,
      ),
      TrayItem('Quick search', onPressed: () => unawaited(_search())),
      TrayItem(
        'Lock all',
        enabled: now.open > 0,
        onPressed: () => unawaited(widget.vault.lockAll()),
      ),
      TrayItem(
        'Settings',
        onPressed: () {
          _open();
          widget.onSettings();
        },
      ),
      const TrayItem.divider(),
      const TrayItem('Quit Guácara', onPressed: quitApp),
    ];
  }

  void _away() {
    if (_main?.shown.value == false) widget.vault.conceal();
  }

  @override
  Widget build(BuildContext context) => widget.child;
}

/// The drawings of `brand/` the icon is painted from, in the one colour the bar takes.
class _Drawings {
  _Drawings(this._locked, this._open);

  static Future<_Drawings> load() async {
    final [locked, open] = await Future.wait([
      for (final name in ['mono-small', 'mono-small-open'])
        vg.loadPicture(SvgAssetLoader('brand/$name.svg'), null),
    ]);
    return _Drawings(locked, open);
  }

  final PictureInfo _locked;
  final PictureInfo _open;

  void dispose() {
    _locked.picture.dispose();
    _open.picture.dispose();
  }

  void paint(
    Canvas canvas,
    Size size,
    Brightness bar,
    TrayMark mark, {
    required bool open,
  }) {
    final ink = bar == Brightness.dark
        ? const Color(0xFFFFFFFF)
        : const Color(0xFF101820);
    final drawing = open ? _open : _locked;
    canvas.saveLayer(
      Offset.zero & size,
      Paint()..colorFilter = ColorFilter.mode(ink, BlendMode.srcIn),
    );
    canvas.save();
    canvas.scale(
      size.width / drawing.size.width,
      size.height / drawing.size.height,
    );
    canvas.drawPicture(drawing.picture);
    canvas.restore();
    if (mark == TrayMark.asks) {
      // The room around the dot is cut out of the mark, so that it stands apart in one colour too.
      final at = Offset(size.width * .75, size.height * .25);
      canvas.drawCircle(
        at,
        size.width * .36,
        Paint()..blendMode = BlendMode.clear,
      );
      canvas.drawCircle(at, size.width * .25, Paint());
    }
    canvas.restore();
  }
}
