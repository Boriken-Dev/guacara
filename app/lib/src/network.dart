import 'package:caney/caney.dart';
import 'package:caney_forms/caney_forms.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'dialogs.dart';
import 'instance_dialog.dart' show heldPaths;
import 'reference_field.dart';
import 'settings_page.dart';
import 'vault.dart';

/// The way a vault's requests take: this computer's own, one that needs no settings, or one the person set up.
class RouteChoice extends StatelessWidget {
  const RouteChoice({
    super.key,
    required this.routes,
    required this.chosen,
    required this.onChanged,
  });

  final Routes routes;

  /// The name of the one chosen; empty for this computer's own way.
  final String chosen;
  final ValueChanged<String> onChanged;

  @override
  Widget build(BuildContext context) {
    final ways = {
      '': 'As this computer is set up',
      for (final each in routes.kinds)
        if (each.ready == true) each.id: each.name,
      for (final each in routes.routes) each.name: each.name,
    };
    // One that is no longer there stays chosen until the person chooses another.
    ways.putIfAbsent(chosen, () => '$chosen (not there)');
    return InputDecorator(
      decoration: const InputDecoration(
        labelText: 'How it reaches its server',
        helperText: 'Add a proxy in Settings, Network',
        border: OutlineInputBorder(),
      ),
      child: DropdownButtonHideUnderline(
        child: DropdownButton<String>(
          key: const Key('route'),
          value: chosen,
          isDense: true,
          isExpanded: true,
          items: [
            for (final MapEntry(:key, :value) in ways.entries)
              DropdownMenuItem(
                value: key,
                child: Text(
                  oneLine(value, most: 60),
                  maxLines: 1,
                  overflow: TextOverflow.ellipsis,
                ),
              ),
          ],
          onChanged: (route) => onChanged(route ?? ''),
        ),
      ),
    );
  }
}

/// The settings page about the ways to the network vaults can take.
class NetworkPage extends StatefulWidget {
  const NetworkPage({super.key, required this.vault});

  final Vault vault;

  @override
  State<NetworkPage> createState() => _NetworkPageState();
}

class _NetworkPageState extends LoadedPageState<NetworkPage, Routes> {
  Core get _core => widget.vault.core;

  @override
  Future<Routes> read() => _core.routes();

  Future<void> _open(Routes held, RouteRow? stored) async {
    final saved = await showVaultForm(
      context,
      widget.vault,
      title: stored == null ? 'Add a way' : 'Edit ${stored.name}',
      maxWidth: 620,
      builder: (context) =>
          RouteDialog(vault: widget.vault, routes: held, stored: stored),
    );
    if (saved != true) return;
    await load();
    // The vaults that take one that was renamed are locked by that.
    await widget.vault.refresh();
  }

  Future<void> _remove(RouteRow row) async {
    final sure = await confirmVaultRemoval(
      context,
      widget.vault,
      title: 'Remove ${row.name}?',
      body: 'No vault takes it.',
    );
    if (sure) await change(() => _core.removeRoute(row.name));
  }

  @override
  Widget page(BuildContext context, Routes held) {
    final look = LookTokens.of(context);
    String kind(RouteRow row) =>
        held.kinds.where((each) => each.id == row.kind).firstOrNull?.name ??
        row.kind;
    return SettingsList(
      children: [
        SettingsGroup(
          title: 'Ways to the network',
          description:
              'A vault reaches its server as this computer is set up, unless you choose one of these for it, in its '
              'settings. One that does not work is not gone around: the vault then cannot be reached.',
          children: [
            for (final row in held.routes)
              SettingsRow(
                key: ValueKey('route ${row.name}'),
                title: oneLine(row.name, most: 60),
                description: switch (row.usedBy ?? const <String>[]) {
                  [] => '${kind(row)}. No vault takes it',
                  final vaults => '${kind(row)}. For ${vaults.join(', ')}',
                },
                content: switch (row.why) {
                  final why? => Text(why, style: TextStyle(color: look.danger)),
                  null => null,
                },
                control: Row(
                  mainAxisSize: MainAxisSize.min,
                  children: [
                    TextButton(
                      onPressed: () => _open(held, row),
                      child: Text('Edit', semanticsLabel: 'Edit ${row.name}'),
                    ),
                    if ((row.usedBy ?? const []).isEmpty)
                      TextButton(
                        onPressed: () => _remove(row),
                        child: Text(
                          'Remove',
                          semanticsLabel: 'Remove ${row.name}',
                        ),
                      ),
                  ],
                ),
              ),
            SettingsRow(
              title: held.routes.isEmpty ? 'None is added' : 'Another way',
              description: 'Such as a proxy only some of your vaults need.',
              control: TextButton(
                onPressed: () => _open(held, null),
                child: const Text('Add a way'),
              ),
            ),
          ],
        ),
      ],
    );
  }
}

/// A way to the network: its name, what it is, and that kind's settings drawn from their schema.
class RouteDialog extends StatefulWidget {
  const RouteDialog({
    super.key,
    required this.vault,
    required this.routes,
    this.stored,
  });

  final Vault vault;
  final Routes routes;

  /// The one changed; null for a new one.
  final RouteRow? stored;

  @override
  State<RouteDialog> createState() => _RouteDialogState();
}

class _RouteDialogState extends State<RouteDialog> {
  late final _name = TextEditingController(text: widget.stored?.name ?? '');
  final _nameFocus = FocusNode(debugLabel: 'the name of the way');

  /// Those worth a name of their own: with settings to give.
  late final _kinds = [
    for (final each in widget.routes.kinds)
      if (_schema(each).isNotEmpty || each.id == widget.stored?.kind) each,
  ];
  late String? _kind = widget.stored?.kind ?? _kinds.firstOrNull?.id;

  /// One draft a kind, so that what was typed is there when the person comes back to it.
  final _drafts = <String, FormModel>{};
  String? _nameSaid;

  static Map<String, Object?> _schema(RouteKind kind) =>
      switch (kind.settings) {
        {'properties': final Map<Object?, Object?> fields}
            when fields.isNotEmpty =>
          Map<String, Object?>.from(kind.settings! as Map),
        _ => const {},
      };

  RouteKind? get _row => _kinds.where((each) => each.id == _kind).firstOrNull;

  FormModel get _form => _drafts.putIfAbsent(_kind ?? '', () {
    final stored = widget.stored;
    final same = stored != null && stored.kind == _kind;
    final schema = switch (_row) {
      final row? => _schema(row),
      null => const <String, Object?>{},
    };
    return FormModel(
      schema: schema.isEmpty
          ? const {'type': 'object', 'properties': <String, Object?>{}}
          : schema,
      value: same && stored.settings is Map ? stored.settings : null,
      held: same
          ? heldPaths(stored.settings, widget.routes.placeholder)
          : const [],
    );
  });

  @override
  void dispose() {
    for (final each in _drafts.values) {
      each.dispose();
    }
    _name.dispose();
    _nameFocus.dispose();
    super.dispose();
  }

  bool _changed() =>
      _name.text != (widget.stored?.name ?? '') ||
      _drafts.values.any(
        (each) => each.isChanged || each.pendingEntries.isNotEmpty,
      );

  Future<Map<String, String>?> _save() async {
    if (_name.text.trim().isEmpty) {
      setState(() => _nameSaid = 'Give it a name.');
      _nameFocus.requestFocus();
      return null;
    }
    final InstanceSaved answer;
    try {
      answer = await widget.vault.core.saveRoute(
        SavingRoute(
          name: _name.text.trim(),
          previous: widget.stored?.name,
          kind: _kind,
          settings: _form.value(placeholder: widget.routes.placeholder),
        ),
      );
    } on CoreFailure catch (failure) {
      return {'': failure.message};
    }
    if (answer.done) return const {};
    return {'': 'Not saved: ${answer.why ?? answer.outcome.name}'};
  }

  Widget _above(BuildContext context) {
    final theme = Theme.of(context);
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        TextField(
          key: const Key('route-name'),
          controller: _name,
          focusNode: _nameFocus,
          autofocus: widget.stored == null,
          onChanged: (_) {
            if (_nameSaid != null) setState(() => _nameSaid = null);
          },
          decoration: InputDecoration(
            labelText: 'Name',
            helperText: 'What you call it, such as Office proxy',
            errorText: _nameSaid,
            border: const OutlineInputBorder(),
          ),
        ),
        const SizedBox(height: 16),
        SegmentedChoice<String>(
          label: 'What it is',
          options: [
            for (final each in _kinds)
              SegmentOption(value: each.id, label: each.name),
          ],
          selected: _kind,
          onChanged: (id) => setState(() => _kind = id),
        ),
        if (_row?.description case final said?)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(
              said,
              style: theme.textTheme.bodySmall?.copyWith(
                color: LookTokens.of(context).muted,
              ),
            ),
          ),
        const SizedBox(height: 16),
      ],
    );
  }

  @override
  Widget build(BuildContext context) => CaneyForm(
    model: _form,
    placeholder: widget.routes.placeholder,
    saveLabel: widget.stored == null ? 'Add' : 'Save',
    onSave: _kind == null ? null : (_) => _save(),
    above: _above(context),
    ownChanged: _changed,
    fieldBuilder: (context, slot, _) =>
        isReferenceSetting(slot) ||
            (_row?.references ?? const []).contains(slot.path)
        ? ReferenceField(
            key: ValueKey('$_kind ${slot.path}'),
            slot: slot,
            vault: widget.vault,
          )
        : null,
  );
}
