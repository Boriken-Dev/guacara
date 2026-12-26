import 'package:caney/caney.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'dialogs.dart';
import 'vault.dart';

/// Whether a vault's setting is drawn as a [ReferenceField]: a text the provider's schema marks secret. The library
/// keeps only a reference there (`secret:<vault>/<item>#<field>`), which names where the secret is and is none itself.
bool isReferenceSetting(FormFieldSlot slot) =>
    slot.sensitive && slot.schema.isText && !slot.schema.isObject;

/// A setting that holds a reference to where a secret is kept: plain text, never dots, with a picker of the vaults,
/// their items and their fields. Drawn in place of the form's own secret box.
class ReferenceField extends StatefulWidget {
  const ReferenceField({
    super.key,
    required this.slot,
    required this.vault,
    this.placeholder,
    this.except,
  });

  final FormFieldSlot slot;
  final Vault vault;

  /// What the form holds where the library keeps a secret the person may not see: left as it is unless replaced.
  final String? placeholder;

  /// The vault being changed, which cannot hold its own setting.
  final String? except;

  @override
  State<ReferenceField> createState() => _ReferenceFieldState();
}

class _ReferenceFieldState extends State<ReferenceField> {
  late final _text = TextEditingController(text: _start());
  final _focus = FocusNode(debugLabel: 'reference');

  /// It holds what the library keeps and does not show; it stays until something is typed or chosen.
  late var _kept =
      _stored() == widget.placeholder && widget.placeholder != null;

  FormFieldSlot get slot => widget.slot;

  String? _stored() => slot.model.text(slot.path);

  String _start() {
    final stored = _stored();
    return stored == null || stored == widget.placeholder ? '' : stored;
  }

  @override
  void dispose() {
    _text.dispose();
    _focus.dispose();
    super.dispose();
  }

  void _set(String text) {
    _kept = false;
    slot.setText(text.trim().isEmpty ? null : text.trim());
  }

  Future<void> _pick() async {
    final chosen = await pickReference(
      context,
      widget.vault,
      except: widget.except,
    );
    if (chosen == null || !mounted) return;
    setState(() => _text.text = chosen);
    _set(chosen);
  }

  @override
  Widget build(BuildContext context) => TextField(
    key: Key('reference-${slot.path}'),
    controller: _text,
    focusNode: _focus,
    enabled: slot.enabled,
    autocorrect: false,
    enableSuggestions: false,
    onChanged: (text) => setState(() => _set(text)),
    decoration: InputDecoration(
      labelText: slot.required ? '${slot.title} *' : slot.title,
      helperText: slot.help.isEmpty ? null : slot.help,
      helperMaxLines: 4,
      hintText: _kept
          ? 'Kept as it was saved; choose or type another to replace it'
          : 'secret:<vault>/<item>#<field>',
      floatingLabelBehavior: _kept ? FloatingLabelBehavior.always : null,
      errorText: slot.problem,
      errorMaxLines: 4,
      border: const OutlineInputBorder(),
      suffixIcon: IconButton(
        key: Key('pick-reference-${slot.path}'),
        tooltip: 'Choose where it is kept',
        icon: const Icon(Icons.manage_search, size: 20),
        onPressed: slot.enabled ? _pick : null,
      ),
    ),
  );
}

/// Asks which vault, item and field hold a secret, and answers its reference: `secret:<vault>/<item>#<field>`.
Future<String?> pickReference(
  BuildContext context,
  Vault vault, {
  String? except,
}) => showVaultDialog<String>(
  context,
  vault,
  maxWidth: 560,
  label: 'Where it is kept',
  builder: (context) => _Picker(vault: vault, except: except),
);

class _Picker extends StatefulWidget {
  const _Picker({required this.vault, this.except});

  final Vault vault;
  final String? except;

  @override
  State<_Picker> createState() => _PickerState();
}

class _PickerState extends State<_Picker> {
  String? _instance;
  Item? _item;
  String? _field;
  Listed? _listed;
  var _loading = false;

  Vault get vault => widget.vault;

  List<InstanceRow> get _rows => [
    for (final row in vault.rows ?? const <InstanceRow>[])
      if (row.name != widget.except) row,
  ];

  @override
  void initState() {
    super.initState();
    final open = _rows
        .where((row) => row.state == InstanceRowState.unlocked)
        .firstOrNull;
    if (open != null) _choose(open.name);
  }

  Future<void> _choose(String name) async {
    setState(() {
      _instance = name;
      _item = null;
      _field = null;
      _listed = vault.listedOf(name);
      _loading = _listed == null;
    });
    if (_listed != null) return;
    final Listed listed;
    try {
      listed = await vault.core.list(name);
    } on CoreFailure catch (failure) {
      if (mounted && _instance == name) {
        setState(() {
          _listed = Listed(Outcome.unavailable, why: failure.message);
          _loading = false;
        });
      }
      return;
    }
    if (!mounted || _instance != name) return;
    setState(() {
      _listed = listed;
      _loading = false;
    });
  }

  void _chooseItem(Item item) {
    final fields = item.fields ?? const <ItemFieldsItem>[];
    setState(() {
      _item = item;
      _field =
          fields.where((f) => f.main == true).firstOrNull?.name ??
          fields.where((f) => f.public != true).firstOrNull?.name ??
          fields.firstOrNull?.name;
    });
  }

  String? get _reference => switch ((_item, _field)) {
    (final item?, final field?) => '${item.reference}#$field',
    _ => null,
  };

  @override
  Widget build(BuildContext context) {
    final theme = Theme.of(context);
    final look = LookTokens.of(context);
    final rows = _rows;
    final listed = _listed;
    final item = _item;
    final reference = _reference;
    return ShellDialog(
      title: 'Where it is kept',
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Text('Vault', style: theme.textTheme.labelLarge),
          const SizedBox(height: 6),
          if (rows.isEmpty)
            Text(
              'There is no other vault to keep it in.',
              style: TextStyle(color: look.muted),
            )
          else
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final row in rows)
                  ChoiceChip(
                    key: Key('pick-vault-${row.name}'),
                    avatar: Icon(
                      row.state == InstanceRowState.unlocked
                          ? Icons.lock_open
                          : Icons.lock_outline,
                      size: 16,
                    ),
                    label: Text(row.name),
                    // The fill says which is chosen; a check would sit over the lock.
                    showCheckmark: false,
                    tooltip: row.state == InstanceRowState.unlocked
                        ? null
                        : '${row.name} is locked: unlock it to choose from it',
                    selected: _instance == row.name,
                    onSelected: row.state == InstanceRowState.unlocked
                        ? (_) => _choose(row.name)
                        : null,
                  ),
              ],
            ),
          const SizedBox(height: 16),
          Text('Item', style: theme.textTheme.labelLarge),
          const SizedBox(height: 6),
          if (_loading)
            const LinearProgressIndicator()
          else if (listed == null)
            Text('Choose a vault.', style: TextStyle(color: look.muted))
          else if (!listed.done)
            Text(
              listed.why ?? 'Its items could not be listed.',
              style: TextStyle(color: look.danger),
            )
          else if (listed.items.isEmpty)
            Text('It holds no item.', style: TextStyle(color: look.muted))
          else
            DecoratedBox(
              decoration: BoxDecoration(
                border: Border.all(color: theme.dividerColor),
                borderRadius: BorderRadius.circular(8),
              ),
              child: ConstrainedBox(
                constraints: const BoxConstraints(maxHeight: 220),
                child: ListView(
                  shrinkWrap: true,
                  padding: const EdgeInsets.symmetric(vertical: 4),
                  children: [
                    for (final each in listed.items)
                      ListTile(
                        key: Key('pick-item-${each.id}'),
                        dense: true,
                        leading: Icon(kindIcon(each.kind), size: 18),
                        title: Text(each.title ?? each.id),
                        subtitle: switch ([
                          ?each.username,
                          ?each.hosts?.firstOrNull,
                        ]) {
                          [] => null,
                          final said => Text(said.join(', ')),
                        },
                        selected: item?.reference == each.reference,
                        onTap: () => _chooseItem(each),
                      ),
                  ],
                ),
              ),
            ),
          if (item != null) ...[
            const SizedBox(height: 16),
            Text('Field', style: theme.textTheme.labelLarge),
            const SizedBox(height: 6),
            Wrap(
              spacing: 8,
              runSpacing: 8,
              children: [
                for (final field in item.fields ?? const <ItemFieldsItem>[])
                  ChoiceChip(
                    key: Key('pick-field-${field.name}'),
                    label: Text(field.name),
                    selected: _field == field.name,
                    onSelected: (_) => setState(() => _field = field.name),
                  ),
              ],
            ),
          ],
          if (reference != null) ...[
            const SizedBox(height: 16),
            SelectableText(
              reference,
              key: const Key('picked-reference'),
              style: theme.textTheme.bodyMedium?.copyWith(
                fontFamily: 'monospace',
                fontFamilyFallback: const ['Consolas', 'Menlo'],
              ),
            ),
          ],
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          key: const Key('use-reference'),
          onPressed: reference == null
              ? null
              : () => Navigator.of(context).pop(reference),
          child: const Text('Use it'),
        ),
      ],
    );
  }
}
