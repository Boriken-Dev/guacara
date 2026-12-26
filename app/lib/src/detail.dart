import 'dart:async';

import 'package:caney/caney.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'dialogs.dart';
import 'item_dialog.dart';
import 'vault.dart';

/// How long a revealed value stays on screen.
const revealFor = Duration(seconds: 30);

/// What the mark beside the item's main field says: the field read when none is named.
const filledByDefault = 'Filled in by default';

/// What a copy of a secret tells the person.
const copiedWords =
    'Copied, marked private: the clipboard history skips it. It stays until something else is copied.';

/// One item: its title, kind, hosts and fields, with its actions. A secret is read from the library when it is
/// revealed or copied, kept only in this widget while it is shown, and forgotten after [revealFor] or as the item is
/// left.
class ItemDetail extends StatefulWidget {
  const ItemDetail({
    super.key,
    required this.vault,
    required this.row,
    required this.reference,
  });

  final Vault vault;
  final InstanceRow row;
  final String reference;

  @override
  State<ItemDetail> createState() => _ItemDetailState();
}

/// A value on screen, until [hide].
class _Shown {
  _Shown(this.value, this.left, this.hide);

  final String value;

  /// The seconds a code that changes stays good, counted down each second.
  int? left;
  final Timer hide;
}

class _ItemDetailState extends State<ItemDetail> {
  Shown? _look;
  String? _failed;
  final _shown = <String, _Shown>{};
  Timer? _tick;

  /// A copy's value, read as the button is pressed down, for its click.
  (String, Future<Revealed>)? _fetching;
  (String, String)? _fetched;

  Core get core => widget.vault.core;

  @override
  void initState() {
    super.initState();
    widget.vault.concealing.addListener(_conceal);
    _read();
  }

  @override
  void dispose() {
    widget.vault.concealing.removeListener(_conceal);
    _forget();
    super.dispose();
  }

  /// A dialog is opening: no value stays on screen.
  void _conceal() {
    if (mounted && _shown.isNotEmpty) setState(_forget);
  }

  void _forget() {
    for (final shown in _shown.values) {
      shown.hide.cancel();
    }
    _shown.clear();
    _tick?.cancel();
    _tick = null;
    _fetching = null;
    _fetched = null;
  }

  Future<void> _read() async {
    try {
      final look = await core.look(widget.reference);
      if (!mounted) return;
      setState(() {
        _look = look;
        _failed = null;
      });
      if (look.outcome == Outcome.locked) {
        await widget.vault.restate(widget.row.name);
      }
    } on CoreFailure catch (failure) {
      if (mounted) setState(() => _failed = failure.message);
    }
  }

  String _ref(String field) => '${widget.reference}#$field';

  void _tell(String text, {NoticeKind kind = NoticeKind.info}) =>
      ShellNotices.maybeOf(context)?.show(text, kind: kind);

  /// Says why a value could not be read; a locked instance shows its unlock form again.
  void _notRead(Revealed answer) {
    _tell(
      'Not read: ${answer.why ?? answer.outcome.name}',
      kind: NoticeKind.warning,
    );
    if (answer.outcome == Outcome.locked) {
      unawaited(widget.vault.restate(widget.row.name));
    }
  }

  Future<void> _reveal(ItemFieldsItem field) async {
    final Revealed answer;
    try {
      answer = await core.readField(_ref(field.name));
    } on CoreFailure catch (failure) {
      _tell(failure.message, kind: NoticeKind.error);
      return;
    }
    if (!mounted) return;
    final value = answer.value;
    if (!answer.done || value == null) return _notRead(answer);
    _shown.remove(field.name)?.hide.cancel();
    setState(() {
      _shown[field.name] = _Shown(
        value,
        answer.expiresIn,
        Timer(revealFor, () => _hide(field.name)),
      );
    });
    if (answer.expiresIn != null) {
      _tick ??= Timer.periodic(const Duration(seconds: 1), (_) => _ticked());
    }
  }

  void _hide(String name) {
    if (!mounted) return;
    setState(() => _shown.remove(name)?.hide.cancel());
    if (!_shown.values.any((shown) => shown.left != null)) {
      _tick?.cancel();
      _tick = null;
    }
  }

  /// A one-time code that has run out is read again while it is shown.
  void _ticked() {
    if (!mounted) return;
    for (final MapEntry(key: name, value: shown) in _shown.entries.toList()) {
      final left = shown.left;
      if (left == null) continue;
      shown.left = left - 1;
      if (left <= 1) {
        final field = _look?.item?.fields?.where((f) => f.name == name);
        if (field != null && field.isNotEmpty) unawaited(_reveal(field.first));
      }
    }
    setState(() {});
  }

  /// Begins to read the value a press of Copy will put on the clipboard, so that the click itself writes it.
  void _prefetch(String name) {
    final pending = core.readField(_ref(name));
    _fetching = (name, pending);
    _fetched = null;
    pending.then((answer) {
      if (_fetching?.$2 == pending && answer.done && answer.value != null) {
        _fetched = (name, answer.value!);
      }
    }, onError: (_) {});
  }

  /// Copies a secret in the click, marked private. When the value read on the press has not come yet, the
  /// clipboard is offered it for when somebody pastes.
  void _copySecret(String name) {
    final ClipValue<String> text;
    if (_fetched case (final field, final value) when field == name) {
      text = ClipValue(value);
    } else {
      final pending = _fetching?.$1 == name
          ? _fetching!.$2
          : core.readField(_ref(name));
      text = ClipValue.later(() async {
        final answer = await pending;
        return answer.done ? answer.value : null;
      });
    }
    _fetching = null;
    _fetched = null;
    final written = writeClipboard(
      context,
      ClipboardOffer(text: text, isPrivate: true),
      fetchNow: true,
    );
    unawaited(_told(written));
  }

  Future<void> _told(Future<ClipboardWriteAnswer> written) async {
    final answer = await written;
    if (!mounted) return;
    switch (answer) {
      case ClipboardWritten():
        _tell(copiedWords, kind: NoticeKind.success);
      case ClipboardWriteRefused():
        _tell('Not copied: the clipboard was busy.', kind: NoticeKind.warning);
      case ClipboardWriteUnavailable():
        _tell(
          'Not copied: this system has no clipboard for the app.',
          kind: NoticeKind.warning,
        );
    }
  }

  Future<void> _copyPublic(String value) async {
    final copied = await copyText(context, value);
    if (mounted) {
      _tell(copied ? 'Copied.' : 'Not copied.');
    }
  }

  Future<void> _edit(Item item) async {
    final saved = await editItem(
      context,
      widget.vault,
      item,
      _look?.public ?? const {},
    );
    if (saved == true && mounted) {
      _forget();
      await _read();
      await widget.vault.load(widget.row.name);
    }
  }

  Future<void> _remove(Item item) async {
    final sure = await showVaultDialog<bool>(
      context,
      widget.vault,
      builder: (context) => ShellDialog(
        title: 'Remove ${item.title ?? item.id}?',
        body: const Text('It is removed from its store, with every field.'),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(false),
            child: const Text('Keep it'),
          ),
          FilledButton(
            onPressed: () => Navigator.of(context).pop(true),
            child: const Text('Remove'),
          ),
        ],
      ),
    );
    if (sure != true || !mounted) return;
    final Wrote answer;
    try {
      answer = await core.remove(widget.reference, expect: item.revision);
    } on CoreFailure catch (failure) {
      _tell(failure.message, kind: NoticeKind.error);
      return;
    }
    if (!answer.done) {
      _tell(
        'Not removed: ${answer.why ?? answer.outcome.name}',
        kind: NoticeKind.warning,
      );
      return;
    }
    _tell('Removed ${item.title ?? item.id}.');
    widget.vault.chooseItem(null);
    await widget.vault.load(widget.row.name);
  }

  Future<void> _act(Item item, ItemActionsItem action) async {
    final title = action.title ?? kindLabel(action.name);
    if (action.needsApproval == true) {
      final sure = await showVaultDialog<bool>(
        context,
        widget.vault,
        builder: (context) => ShellDialog(
          title: '$title?',
          body: Text('This runs "$title" on ${item.title ?? item.id}.'),
          actions: [
            TextButton(
              onPressed: () => Navigator.of(context).pop(false),
              child: const Text('Cancel'),
            ),
            FilledButton(
              onPressed: () => Navigator.of(context).pop(true),
              child: Text(title),
            ),
          ],
        ),
      );
      if (sure != true || !mounted) return;
    }
    var form = action.form;
    Object? input;
    while (mounted) {
      if (form is Map) {
        input = await _askForm(title, Map<String, Object?>.from(form));
        if (input == null || !mounted) return;
      }
      final Acted answer;
      try {
        answer = await core.act(
          widget.row.name,
          Acting(item: item.id, action: action.name, input: input),
        );
      } on CoreFailure catch (failure) {
        _tell(failure.message, kind: NoticeKind.error);
        return;
      }
      if (!mounted) return;
      if (answer.outcome == Outcome.needsInput && answer.form is Map) {
        form = answer.form;
        continue;
      }
      _tell(
        answer.done
            ? '$title: done${answer.leased ? ', checked out to this app' : ''}.'
            : '$title: ${answer.why ?? answer.outcome.name}.',
        kind: answer.done ? NoticeKind.success : NoticeKind.warning,
      );
      break;
    }
    _forget();
    await _read();
  }

  /// Shows an action's form; null when the person cancels.
  Future<Map<String, Object?>?> _askForm(
    String title,
    Map<String, Object?> schema,
  ) async {
    final model = FormModel(schema: schema);
    try {
      return await showVaultDialog<Map<String, Object?>>(
        context,
        widget.vault,
        builder: (context) => ListenableBuilder(
          listenable: model,
          builder: (context, _) => ShellDialog(
            title: title,
            body: IntakeFormView(model: model),
            actions: [
              TextButton(
                onPressed: () => Navigator.of(context).pop(),
                child: const Text('Cancel'),
              ),
              FilledButton(
                onPressed: model.check().isEmpty
                    ? () => Navigator.of(context).pop(model.value())
                    : null,
                child: Text(title),
              ),
            ],
          ),
        ),
      );
    } finally {
      model.dispose();
    }
  }

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final look = LookTokens.of(context);
    final shown = _look;
    if (_failed case final failed?) {
      return EmptyState(
        icon: Icons.error_outline,
        title: 'The item could not be read',
        body: failed,
        problem: true,
        actions: [
          OutlinedButton(onPressed: _read, child: const Text('Try again')),
        ],
      );
    }
    if (shown == null) {
      return const Center(child: CircularProgressIndicator());
    }
    final item = shown.item;
    if (item == null) {
      return EmptyState(
        icon: Icons.help_outline,
        title: switch (shown.outcome) {
          Outcome.missing => 'The item is gone',
          Outcome.locked => 'The vault is locked',
          _ => 'The item could not be read',
        },
        body: shown.why,
        problem: shown.outcome != Outcome.missing,
      );
    }
    final canWrite = widget.row.canWrite == true;
    final back = ListDetail.isBeside(context)
        ? null
        : ToolButton(
            icon: Icons.arrow_back,
            tooltip: 'Back to the items',
            onPressed: () => widget.vault.chooseItem(null),
          );
    return ListView(
      padding: const EdgeInsets.fromLTRB(20, 12, 20, 24),
      children: [
        Row(
          children: [
            ?back,
            Icon(kindIcon(item.kind), color: look.accent),
            const SizedBox(width: 12),
            Expanded(
              child: Text(
                item.title ?? item.id,
                style: theme.textTheme.titleLarge,
                overflow: TextOverflow.ellipsis,
              ),
            ),
            if (canWrite) ...[
              ToolButton(
                icon: Icons.edit_outlined,
                tooltip: 'Edit',
                onPressed: () => _edit(item),
              ),
              ToolButton(
                icon: Icons.delete_outline,
                tooltip: 'Remove',
                onPressed: () => _remove(item),
              ),
            ],
          ],
        ),
        const SizedBox(height: 4),
        Wrap(
          spacing: 12,
          children: [
            Text(
              kindLabel(item.kind),
              style: theme.textTheme.bodySmall?.copyWith(color: look.muted),
            ),
            if (item.leased == true)
              Text(
                'Checked out to this app',
                style: theme.textTheme.bodySmall?.copyWith(color: look.success),
              ),
            if (item.status case final status?)
              Text(
                status,
                style: theme.textTheme.bodySmall?.copyWith(color: look.muted),
              ),
          ],
        ),
        for (final at in item.places ?? const <ItemPlace>[])
          Padding(
            padding: const EdgeInsets.only(top: 8),
            child: _Crumbs(
              vault: widget.vault,
              instance: widget.row.name,
              segments: at.segments ?? const [],
            ),
          ),
        if (item.hosts case final hosts? when hosts.isNotEmpty) ...[
          const SizedBox(height: 20),
          _Label('Hosts'),
          for (final host in hosts)
            Align(
              alignment: AlignmentDirectional.centerStart,
              child: AppLink(
                address: _address(host),
                onOpen: () => openLink(context, _address(host)),
                child: Padding(
                  padding: const EdgeInsets.symmetric(vertical: 4),
                  child: Text(
                    host,
                    style: theme.textTheme.bodyMedium?.copyWith(
                      color: look.accent,
                      decoration: TextDecoration.underline,
                    ),
                  ),
                ),
              ),
            ),
        ],
        const SizedBox(height: 20),
        _Label('Fields'),
        if (item.fields == null || item.fields!.isEmpty)
          Text('No fields.', style: TextStyle(color: look.muted)),
        for (final field in item.fields ?? const <ItemFieldsItem>[])
          _field(context, field, shown.public[field.name]),
        if (item.actions case final actions? when actions.isNotEmpty) ...[
          const SizedBox(height: 20),
          _Label('Actions'),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              for (final action in actions)
                OutlinedButton(
                  onPressed: () => _act(item, action),
                  child: Text(action.title ?? kindLabel(action.name)),
                ),
            ],
          ),
        ],
      ],
    );
  }

  static Uri _address(String host) =>
      host.contains('://') ? Uri.parse(host) : Uri.https(host);

  Widget _field(BuildContext context, ItemFieldsItem field, String? public) {
    final theme = Theme.of(context);
    final look = LookTokens.of(context);
    final mono = theme.textTheme.bodyLarge?.copyWith(
      fontFamily: 'monospace',
      fontFamilyFallback: const ['Consolas', 'Menlo'],
    );
    final Widget value;
    final List<Widget> buttons;
    if (field.public == true) {
      value = SelectableText(public ?? '', style: mono);
      buttons = [
        if (public != null)
          ToolButton(
            icon: Icons.copy,
            tooltip: 'Copy ${field.name}',
            onPressed: () => _copyPublic(public),
          ),
      ];
    } else {
      final shown = _shown[field.name];
      final left = shown?.left?.clamp(0, 999);
      value = shown == null
          ? Text('••••••••••', style: mono, semanticsLabel: 'hidden')
          : Row(
              children: [
                Flexible(
                  child: SelectableText(
                    field.kind == 'totp' ? _spaced(shown.value) : shown.value,
                    key: Key('shown-${field.name}'),
                    style: mono,
                  ),
                ),
                if (left != null) ...[
                  const SizedBox(width: 12),
                  Text(
                    '$left s',
                    key: Key('left-${field.name}'),
                    style: theme.textTheme.bodySmall?.copyWith(
                      color: left <= 5 ? look.danger : look.muted,
                    ),
                  ),
                ],
              ],
            );
      buttons = [
        ToolButton(
          icon: shown == null
              ? Icons.visibility_outlined
              : Icons.visibility_off_outlined,
          tooltip: shown == null
              ? 'Reveal ${field.name}'
              : 'Hide ${field.name}',
          onPressed: () => shown == null ? _reveal(field) : _hide(field.name),
        ),
        Listener(
          onPointerDown: (PointerDownEvent _) => _prefetch(field.name),
          child: ToolButton(
            icon: Icons.copy,
            tooltip: 'Copy ${field.name}',
            onPressed: () => _copySecret(field.name),
          ),
        ),
      ];
    }
    return Padding(
      padding: const EdgeInsets.symmetric(vertical: 6),
      child: Row(
        children: [
          Expanded(
            child: Column(
              crossAxisAlignment: CrossAxisAlignment.start,
              children: [
                Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    Text(
                      field.name,
                      style: theme.textTheme.labelMedium?.copyWith(
                        color: look.muted,
                      ),
                    ),
                    if (field.main == true) ...[
                      const SizedBox(width: 6),
                      Tooltip(
                        message: filledByDefault,
                        child: Icon(
                          Icons.star_outline,
                          size: 14,
                          color: look.muted,
                          semanticLabel: filledByDefault,
                        ),
                      ),
                    ],
                  ],
                ),
                const SizedBox(height: 2),
                value,
              ],
            ),
          ),
          ...buttons,
        ],
      ),
    );
  }

  /// A one-time code in two halves, as authenticators show it.
  static String _spaced(String code) => code.length == 6 || code.length == 8
      ? '${code.substring(0, code.length ~/ 2)} ${code.substring(code.length ~/ 2)}'
      : code;
}

class _Label extends StatelessWidget {
  const _Label(this.text);

  final String text;

  @override
  Widget build(BuildContext context) => Padding(
    padding: const EdgeInsets.only(bottom: 6),
    child: Text(
      text.toUpperCase(),
      style: Theme.of(context).textTheme.labelSmall
          ?.copyWith(color: LookTokens.of(context).muted, letterSpacing: 0.8),
    ),
  );
}

/// Where the item sits: the vault, then each folder, each a link that lists what is in it.
class _Crumbs extends StatelessWidget {
  const _Crumbs({
    required this.vault,
    required this.instance,
    required this.segments,
  });

  final Vault vault;
  final String instance;
  final List<String> segments;

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final look = LookTokens.of(context);
    final small = theme.textTheme.bodySmall;
    Widget link(String text, String tooltip, VoidCallback? onOpen) =>
        onOpen == null
        ? Text(text, style: small?.copyWith(color: look.muted))
        : Tooltip(
            message: tooltip,
            child: InkWell(
              onTap: onOpen,
              borderRadius: BorderRadius.circular(4),
              child: Padding(
                padding: const EdgeInsets.symmetric(horizontal: 2, vertical: 2),
                child: Text(
                  text,
                  style: small?.copyWith(
                    color: look.accent,
                    decoration: TextDecoration.underline,
                  ),
                ),
              ),
            ),
          );
    final separator = Icon(Icons.chevron_right, size: 14, color: look.muted);
    return Semantics(
      label: 'In ${[instance, ...segments].join(', ')}',
      container: true,
      child: Wrap(
        crossAxisAlignment: WrapCrossAlignment.center,
        spacing: 2,
        children: [
          Icon(Icons.folder_outlined, size: 14, color: look.muted),
          const SizedBox(width: 2),
          link(
            instance,
            'Every item of $instance',
            () => vault.choose(instance),
          ),
          for (var i = 0; i < segments.length; i++) ...[
            separator,
            link(
              segments[i],
              'What is in ${segments.sublist(0, i + 1).join(' / ')}',
              switch (vault.placeAt(instance, segments.sublist(0, i + 1))) {
                final place? => () => vault.choose(
                  instance,
                  place: spotOf(place),
                ),
                null => null,
              },
            ),
          ],
        ],
      ),
    );
  }
}
