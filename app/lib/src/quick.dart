import 'dart:async';
import 'dart:ui';

import 'package:caney/caney.dart';
import 'package:flutter/services.dart';
import 'package:material_ui/material_ui.dart';

import '../settings.dart';
import 'core/core.dart';
import 'plain_text.dart';
import 'secret_copy.dart';
import 'vault.dart';

/// An item found, and the vault it is in.
typedef Found = ({String vault, Item item});

/// The items of every open vault that [query] matches, the likeliest first; none for an empty one.
List<Found> findItems(Vault vault, String query) {
  final whole = query.trim().toLowerCase();
  final words = whole.split(' ').where((word) => word.isNotEmpty).toList();
  if (words.isEmpty) return const [];
  final found = <(int, String, Found)>[];
  for (final row in vault.rows ?? const <InstanceRow>[]) {
    for (final item in vault.listedOf(row.name)?.items ?? const <Item>[]) {
      if (!words.every((word) => Vault.matches(item, word))) continue;
      if (vault.isAgain(row.name, item)) continue;
      final title = (item.title ?? item.id).toLowerCase();
      final rank = title.startsWith(whole)
          ? 0
          : title.split(' ').any((word) => word.startsWith(words.first))
          ? 1
          : title.contains(words.first)
          ? 2
          : 3;
      found.add((rank, title, (vault: row.name, item: item)));
    }
  }
  found.sort((a, b) {
    final rank = a.$1.compareTo(b.$1);
    return rank != 0 ? rank : a.$2.compareTo(b.$2);
  });
  return [for (final (_, _, each) in found) each];
}

/// The small window that finds an item while the person is in another program, and copies what they came for.
class QuickSearch {
  QuickSearch({
    required AppWindows windows,
    required this.vault,
    required this.settings,
    required this.raise,
    required this.show,
  }) {
    _window = QuickWindow(
      windows: windows,
      title: 'Find in Guácara',
      size: const Size(width, 120),
      builder: _build,
    );
  }

  static const width = 620.0;

  final Vault vault;
  final Settings settings;

  /// Brings the main window to the front.
  final Future<bool> Function() raise;

  /// Shows an item in the main window.
  final ValueSetter<Found> show;

  late final QuickWindow _window;

  /// Opens it. False where there are no such windows: the main window's own search is there.
  Future<bool> open() async => await _window.open() != QuickOpening.notHere;

  /// For the key that works in every program.
  Future<void> toggle() async {
    if (_window.isOpen.value) return _window.toggle();
    if (!await open()) await raise();
  }

  Future<void> dispose() => _window.dispose();

  // The main window first: only the program in front may put a window there, and this one is.
  Future<void> _openMain([Found? found]) async {
    if (found != null) show(found);
    await raise();
    await _window.close();
  }

  Widget _build(BuildContext context) => AppearanceBuilder(
    appearance: settings.appearance,
    builder: (context, look) => MaterialApp(
      theme: look.theme,
      darkTheme: look.darkTheme,
      highContrastTheme: look.highContrastTheme,
      highContrastDarkTheme: look.highContrastDarkTheme,
      themeMode: look.themeMode,
      locale: look.locale,
      supportedLocales: look.supportedLocales,
      localizationsDelegates: look.localizationsDelegates,
      builder: look.builder,
      home: QuickFind(
        vault: vault,
        onDone: _window.close,
        onOpen: _openMain,
        onHeight: (height) => _window.setSize(Size(width, height)),
      ),
    ),
  );
}

/// What [QuickSearch] shows: a line to type in and the items it finds. Nothing is listed before something is typed. A
/// secret is read as it is copied and never shown.
class QuickFind extends StatefulWidget {
  const QuickFind({
    super.key,
    required this.vault,
    required this.onDone,
    required this.onOpen,
    required this.onHeight,
  });

  /// The most items listed.
  static const most = 8;

  final Vault vault;

  /// What the person came for is on the clipboard, or they want nothing.
  final VoidCallback onDone;

  /// Opens the main window, on an item where one is given.
  final void Function([Found? found]) onOpen;

  /// How high it would like to be.
  final ValueChanged<double> onHeight;

  @override
  State<QuickFind> createState() => _QuickFindState();
}

class _QuickFindState extends State<QuickFind> with WidgetsBindingObserver {
  final _query = TextEditingController();
  final _line = FocusNode();
  var _chosen = 0;
  var _reading = false;
  double? _height;

  /// Why the last copy came to nothing.
  String? _failed;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
  }

  // The window is made before it is seen, where a field's own autofocus may come to nothing.
  @override
  void didChangeViewFocus(ViewFocusEvent event) {
    if (event.state == ViewFocusState.focused &&
        event.viewId == View.of(context).viewId) {
      _line.requestFocus();
    }
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _line.dispose();
    _query.dispose();
    super.dispose();
  }

  void _typed(String _) => setState(() {
    _chosen = 0;
    _failed = null;
  });

  void _move(int by, int count) {
    if (count > 0) setState(() => _chosen = (_chosen + by) % count);
  }

  /// The keys as this system writes them.
  static final _keys = ShortcutTable(const [
    ShortcutSpec.note(id: 'main', what: '', shown: 'Enter'),
    ShortcutSpec.note(id: 'user', what: '', shown: 'Shift+Enter'),
    ShortcutSpec.note(id: 'code', what: '', shown: 'Alt+Enter'),
    ShortcutSpec.note(id: 'open', what: '', shown: 'Mod+Enter'),
  ]);

  static ItemFieldsItem? _mainOf(Item item) =>
      item.fields?.where((field) => field.main == true).firstOrNull;

  static ItemFieldsItem? _codeOf(Item item) =>
      item.fields?.where((field) => field.kind == 'totp').firstOrNull;

  /// Copies a field, marked private. One that comes once the window has gone is dropped: the person went on.
  Future<void> _copy(Found found, ItemFieldsItem? field) async {
    if (_reading) return;
    if (field == null) {
      return setState(() => _failed = 'This item has nothing to copy: open it');
    }
    setState(() {
      _reading = true;
      _failed = null;
    });
    Revealed? read;
    final answer = await copySecret(context, () async {
      final given = read = await widget.vault.core.readField(
        '${found.item.reference}#${field.name}',
      );
      return mounted && given.done ? given.value : null;
    }, clearAfter: clearedAfter);
    if (!mounted) return;
    if (answer is SecretCopied) return widget.onDone();
    final refused = switch (read) {
      final read? when !read.done => read,
      _ => null,
    };
    setState(() {
      _reading = false;
      _failed = refused == null
          ? saidOf(answer).$1
          : 'Not read: ${refused.why ?? refused.outcome.name}';
    });
    if (refused?.outcome == Outcome.locked) {
      unawaited(widget.vault.restate(found.vault));
    }
  }

  Future<void> _copyUser(Found found) async {
    final name = found.item.username;
    if (name == null || name.isEmpty) {
      return setState(() => _failed = 'This item has no user name');
    }
    final copied = await copyText(context, name);
    if (!mounted) return;
    if (copied) return widget.onDone();
    setState(() => _failed = 'Not copied');
  }

  int _count(InstanceRowState state) =>
      widget.vault.rows?.where((row) => row.state == state).length ?? 0;

  /// What the last line says, and whether the main window is offered beside it.
  (String, bool) _note(List<Found> found, int open) {
    final locked = _count(InstanceRowState.locked);
    if (_failed case final failed?) return (failed, true);
    if (_reading) return ('Reading…', false);
    if (widget.vault.rows?.isEmpty ?? true) {
      return ('There is no vault yet', true);
    }
    if (open == 0) return ('Every vault is locked', true);
    final more = found.length - QuickFind.most;
    final said = [
      if (_query.text.trim().isEmpty)
        'Type a title, a user name or a host'
      else if (found.isEmpty)
        'Nothing found'
      else if (more > 0)
        'and $more more',
      if (locked > 0)
        locked == 1 ? '1 vault is locked' : '$locked vaults are locked',
    ];
    return (
      said.isEmpty ? 'Enter copies, Escape closes' : said.join(' · '),
      locked > 0,
    );
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: widget.vault,
    builder: (context, _) {
      final theme = Theme.of(context);
      final look = LookTokens.of(context);
      final found = findItems(widget.vault, _query.text);
      final shown = found.take(QuickFind.most).toList();
      if (_chosen >= shown.length) _chosen = 0;
      final chosen = shown.elementAtOrNull(_chosen);
      final open = _count(InstanceRowState.unlocked);
      final (note, offers) = _note(found, open);

      // The window has no size by its contents, so each part has a height of its own, which grows with the text.
      final scale = MediaQuery.textScalerOf(context).scale(14) / 14;
      final line = 56 * scale, row = 48 * scale, foot = 36 * scale;
      final height = line + row * shown.length + foot + 2;
      if (height != _height) {
        _height = height;
        WidgetsBinding.instance.addPostFrameCallback((_) {
          if (mounted) widget.onHeight(height);
        });
      }

      VoidCallback of(void Function(Found found) act) =>
          () => switch (chosen) {
            final chosen? => act(chosen),
            // Nothing can be found before a vault is open.
            null when open == 0 => widget.onOpen(),
            null => null,
          };
      return Material(
        color: theme.colorScheme.surface,
        child: CallbackShortcuts(
          bindings: {
            const SingleActivator(LogicalKeyboardKey.arrowDown): () =>
                _move(1, shown.length),
            const SingleActivator(LogicalKeyboardKey.arrowUp): () =>
                _move(-1, shown.length),
          },
          child: DecoratedBox(
            decoration: BoxDecoration(border: Border.all(color: look.muted)),
            position: DecorationPosition.foreground,
            // While the window takes its new size the rows may be higher than it.
            child: ListView(
              physics: const ClampingScrollPhysics(),
              padding: const EdgeInsets.all(1),
              children: [
                SizedBox(
                  height: line,
                  child: CallbackShortcuts(
                    bindings: {
                      const SingleActivator(
                        LogicalKeyboardKey.enter,
                        includeRepeats: false,
                      ): of(
                        (it) => unawaited(_copy(it, _mainOf(it.item))),
                      ),
                      const SingleActivator(
                        LogicalKeyboardKey.enter,
                        shift: true,
                        includeRepeats: false,
                      ): of(
                        (it) => unawaited(_copyUser(it)),
                      ),
                      const SingleActivator(
                        LogicalKeyboardKey.enter,
                        alt: true,
                        includeRepeats: false,
                      ): of(
                        (it) => unawaited(_copy(it, _codeOf(it.item))),
                      ),
                      chord(LogicalKeyboardKey.enter): of(widget.onOpen),
                    },
                    child: Padding(
                      padding: const EdgeInsets.symmetric(horizontal: 14),
                      child: Row(
                        children: [
                          const Icon(Icons.search, size: 20),
                          const SizedBox(width: 12),
                          Expanded(
                            child: TextField(
                              controller: _query,
                              focusNode: _line,
                              autofocus: true,
                              onChanged: _typed,
                              style: theme.textTheme.titleMedium,
                              // The window is its box: the look's own borders are taken away one by one.
                              decoration: const InputDecoration(
                                hintText: 'Find a login or a secret',
                                isCollapsed: true,
                                filled: false,
                                border: InputBorder.none,
                                enabledBorder: InputBorder.none,
                                focusedBorder: InputBorder.none,
                              ),
                            ),
                          ),
                        ],
                      ),
                    ),
                  ),
                ),
                for (final (index, each) in shown.indexed)
                  SizedBox(height: row, child: _row(context, each, index)),
                SizedBox(
                  height: foot,
                  child: Padding(
                    padding: const EdgeInsetsDirectional.only(
                      start: 14,
                      end: 6,
                    ),
                    child: Row(
                      children: [
                        Expanded(
                          child: Semantics(
                            liveRegion: _failed != null,
                            child: Text(
                              note,
                              maxLines: 1,
                              overflow: TextOverflow.ellipsis,
                              style: theme.textTheme.bodySmall?.copyWith(
                                color: _failed == null
                                    ? look.muted
                                    : look.danger,
                              ),
                            ),
                          ),
                        ),
                        if (offers)
                          TextButton(
                            onPressed: () => _failed != null && chosen != null
                                ? widget.onOpen(chosen)
                                : widget.onOpen(),
                            child: const Text('Open Guácara'),
                          ),
                      ],
                    ),
                  ),
                ),
              ],
            ),
          ),
        ),
      );
    },
  );

  Widget _row(BuildContext context, Found found, int index) {
    final theme = Theme.of(context);
    final look = LookTokens.of(context);
    final item = found.item;
    final chosen = index == _chosen;
    final main = _mainOf(item), code = _codeOf(item);
    final user = item.username ?? '';
    return MouseRegion(
      onHover: (_) {
        if (!chosen) setState(() => _chosen = index);
      },
      child: Semantics(
        selected: chosen,
        child: Material(
          color: chosen
              ? theme.colorScheme.secondaryContainer
              : Colors.transparent,
          child: InkWell(
            canRequestFocus: false,
            onTap: () => unawaited(_copy(found, main)),
            child: Padding(
              padding: const EdgeInsetsDirectional.only(start: 14, end: 6),
              child: Row(
                children: [
                  Icon(kindIcon(item.kind), size: 18, color: look.accent),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      mainAxisAlignment: MainAxisAlignment.center,
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          oneLine(item.title ?? item.id),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.textTheme.bodyMedium,
                        ),
                        Text(
                          [
                            if (user.isNotEmpty) oneLine(user),
                            found.vault,
                          ].join(' · '),
                          maxLines: 1,
                          overflow: TextOverflow.ellipsis,
                          style: theme.textTheme.bodySmall?.copyWith(
                            color: look.muted,
                          ),
                        ),
                      ],
                    ),
                  ),
                  if (chosen) ...[
                    if (user.isNotEmpty)
                      ToolButton(
                        icon: Icons.person_outline,
                        tooltip: 'Copy the user name',
                        keys: _keys.keys('user'),
                        onPressed: () => unawaited(_copyUser(found)),
                      ),
                    if (main != null)
                      ToolButton(
                        icon: Icons.key_outlined,
                        tooltip: 'Copy ${oneLine(main.name)}',
                        keys: _keys.keys('main'),
                        onPressed: () => unawaited(_copy(found, main)),
                      ),
                    if (code != null)
                      ToolButton(
                        icon: Icons.pin_outlined,
                        tooltip: 'Copy ${oneLine(code.name)}',
                        keys: _keys.keys('code'),
                        onPressed: () => unawaited(_copy(found, code)),
                      ),
                    ToolButton(
                      icon: Icons.open_in_new,
                      tooltip: 'Open in Guácara',
                      keys: _keys.keys('open'),
                      onPressed: () => widget.onOpen(found),
                    ),
                  ],
                ],
              ),
            ),
          ),
        ),
      ),
    );
  }
}
