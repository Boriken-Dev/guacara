import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'dialogs.dart';
import 'plain_text.dart';
import 'vault.dart';

/// Whether whoever reads [item] holds a private key afterwards.
bool holdsPrivateKey(Item item) =>
    item.kind == 'key' ||
    (item.fields ?? const <ItemFieldsItem>[]).any(
      (field) =>
          field.name == 'private_key' ||
          (field.kind == 'key' && field.public != true),
    );

/// What a grant is called: its item's title while its vault is open, else the id it is kept by.
String grantName(Vault vault, Grant grant, {required String whole}) {
  final id = grant.item;
  if (id == null) return whole;
  final item = vault
      .listedOf(grant.vault)
      ?.items
      .where((each) => each.id == id)
      .firstOrNull;
  return oneLine(item?.title ?? id, most: 80);
}

/// What was granted, a row each, and a button that adds one.
class GrantGroup extends StatelessWidget {
  const GrantGroup({
    super.key,
    required this.title,
    this.description,
    required this.vault,
    required this.grants,
    required this.whole,
    required this.empty,
    required this.addLabel,
    required this.onAdd,
    required this.onRemove,
    this.below,
  });

  final String title;
  final String? description;
  final Vault vault;
  final List<Grant> grants;

  /// What a grant of a whole vault is called.
  final String whole;

  /// What stands where nothing is granted.
  final String empty;
  final String addLabel;
  final VoidCallback onAdd;
  final ValueChanged<Grant> onRemove;

  /// More about a grant, under its row.
  final Widget Function(Grant grant)? below;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: vault,
    builder: (context, _) => SettingsGroup(
      title: title,
      description: description,
      trailing: TextButton.icon(
        onPressed: onAdd,
        icon: const Icon(Icons.add, size: 18),
        label: Text(addLabel),
      ),
      children: [
        if (grants.isEmpty) SettingsRow(title: empty),
        for (final grant in grants) ...[_row(grant), ?below?.call(grant)],
      ],
    ),
  );

  Widget _row(Grant grant) {
    final name = grantName(vault, grant, whole: whole);
    final kept = oneLine(grant.vault);
    return SettingsRow(
      key: ValueKey('grant ${grant.vault}/${grant.item ?? ''}'),
      leading: Icon(
        grant.item == null ? Icons.shield_outlined : Icons.lock_outline,
        size: 18,
      ),
      title: name,
      description: vault.rowOf(grant.vault) == null
          ? 'In $kept, which is not among your vaults'
          : 'In $kept',
      control: TextButton(
        onPressed: () => onRemove(grant),
        child: Text('Remove', semanticsLabel: 'Remove $name'),
      ),
    );
  }
}

/// What is kept from a machine or a program whatever else it may do, and the finer rules of the settings file, which are
/// only shown.
class KeptGroup extends StatelessWidget {
  const KeptGroup({
    super.key,
    required this.vault,
    required this.kept,
    required this.rules,
    required this.onChanged,
  });

  final Vault vault;
  final List<Grant> kept;
  final List<String> rules;
  final ValueChanged<List<Grant>> onChanged;

  Future<void> _add(BuildContext context) async {
    final grant = await pickGrant(
      context,
      vault,
      title: 'Keep something from it',
      where: (item) => item.kind != 'session',
      whole: 'Everything in it',
      served: true,
    );
    if (grant != null && !kept.contains(grant)) onChanged([...kept, grant]);
  }

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      GrantGroup(
        title: 'What is kept from it',
        description: 'It is told of nothing here, and may neither use nor change it, whatever else you let it do.',
        vault: vault,
        grants: kept,
        whole: 'Everything in it',
        empty: 'Nothing',
        addLabel: 'Keep something back',
        onAdd: () => _add(context),
        onRemove: (grant) =>
            onChanged([...kept.where((each) => each != grant)]),
      ),
      if (rules.isNotEmpty) ...[
        const SizedBox(height: 16),
        SettingsGroup(
          title: 'Rules in the settings file',
          description:
              'They were written there by hand, and are changed there.',
          children: [
            for (final rule in rules) SettingsRow(title: oneLine(rule)),
          ],
        ),
      ],
    ],
  );
}

/// How many exceptions there are, to follow what a machine or a program may do; empty for none.
String exceptions(int count) => switch (count) {
  0 => '',
  1 => ', with one exception',
  _ => ', with $count exceptions',
};

/// Asks which item of which vault to add, or a whole vault where [whole] says what that would give.
Future<Grant?> pickGrant(
  BuildContext context,
  Vault vault, {
  required String title,
  bool Function(Item item)? where,
  String nothing = 'It holds no item.',
  String? whole,
  bool ownOnly = false,
  bool served = false,
  String? privateKeyWarning,
}) => showVaultDialog<Grant>(
  context,
  vault,
  label: title,
  builder: (context) => _GrantPicker(
    vault: vault,
    title: title,
    where: where ?? (_) => true,
    nothing: nothing,
    whole: whole,
    ownOnly: ownOnly,
    served: served,
    privateKeyWarning: privateKeyWarning,
  ),
);

class _GrantPicker extends StatefulWidget {
  const _GrantPicker({
    required this.vault,
    required this.title,
    required this.where,
    required this.nothing,
    this.whole,
    required this.ownOnly,
    required this.served,
    this.privateKeyWarning,
  });

  final Vault vault;
  final String title;

  /// The items that may be chosen.
  final bool Function(Item item) where;
  final String nothing;

  /// What choosing a whole vault gives; null where only an item can be chosen.
  final String? whole;

  /// Whether a vault whose items are another machine's is left out, as for a key: signing is not passed on.
  final bool ownOnly;

  /// Whether what is chosen is for a machine or a program: a vault of another machine is then left out unless it is passed on.
  final bool served;

  /// What to say when what is chosen hands over a private key.
  final String? privateKeyWarning;

  @override
  State<_GrantPicker> createState() => _GrantPickerState();
}

class _GrantPickerState extends State<_GrantPicker> {
  String? _in;
  String? _item;
  var _whole = false;

  List<InstanceRow> get _rows => [
    for (final row in widget.vault.rows ?? const <InstanceRow>[])
      if (row.relays != true ||
          !(widget.ownOnly || widget.served && row.passesOn != true))
        row,
  ];

  @override
  void initState() {
    super.initState();
    final open = _rows
        .where((row) => row.state == InstanceRowState.unlocked)
        .firstOrNull;
    if (open != null) _choose(open.name);
  }

  void _choose(String name) {
    _in = name;
    _item = null;
    _whole = false;
    final vault = widget.vault;
    if (vault.listedOf(name) == null && !vault.loadingOf(name)) {
      WidgetsBinding.instance.addPostFrameCallback((_) => vault.load(name));
    }
  }

  /// Beside the colour, which not everyone sees.
  static const _chosenMark = Icon(Icons.check, size: 18);

  Grant? get _chosen => switch (_in) {
    final name? when _whole || _item != null => (vault: name, item: _item),
    _ => null,
  };

  @override
  Widget build(BuildContext context) =>
      ListenableBuilder(listenable: widget.vault, builder: _dialog);

  Widget _dialog(BuildContext context, Widget? _) {
    final theme = Theme.of(context);
    final look = LookTokens.of(context);
    final rows = _rows;
    final name = _in;
    final listed = name == null ? null : widget.vault.listedOf(name);
    final items = [...(listed?.items ?? const <Item>[]).where(widget.where)];
    final chosen = _chosen;
    final warnings = [
      if (widget.privateKeyWarning case final warning?
          when items.any(
            (item) => (_whole || item.id == _item) && holdsPrivateKey(item),
          ))
        warning,
    ];
    return ShellDialog(
      title: widget.title,
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          Warnings(warnings),
          Text('Vault', style: theme.textTheme.labelLarge),
          const SizedBox(height: 6),
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              for (final row in rows)
                ChoiceChip(
                  key: Key('grant-vault-${row.name}'),
                  avatar: Icon(
                    row.state == InstanceRowState.unlocked
                        ? Icons.lock_open
                        : Icons.lock_outline,
                    size: 16,
                  ),
                  label: Text(row.name),
                  showCheckmark: false,
                  selected: name == row.name,
                  onSelected: row.state == InstanceRowState.unlocked
                      ? (_) => setState(() => _choose(row.name))
                      : null,
                ),
            ],
          ),
          if (rows.any((row) => row.state != InstanceRowState.unlocked))
            Padding(
              padding: const EdgeInsets.only(top: 6),
              child: Text(
                'Unlock a vault to choose from it.',
                style: TextStyle(color: look.muted),
              ),
            ),
          const SizedBox(height: 16),
          Text('Item', style: theme.textTheme.labelLarge),
          const SizedBox(height: 6),
          if (name == null)
            Text('No vault is open.', style: TextStyle(color: look.muted))
          else if (listed == null)
            const LinearProgressIndicator()
          else if (!listed.done)
            Text(
              listed.why ?? 'Its items could not be listed.',
              style: TextStyle(color: look.danger),
            )
          else if (items.isEmpty && widget.whole == null)
            Text(widget.nothing, style: TextStyle(color: look.muted))
          else
            _list(theme, items),
        ],
      ),
      actions: warnings.isEmpty
          ? [
              TextButton(
                onPressed: () => Navigator.of(context).pop(),
                child: const Text('Cancel'),
              ),
              FilledButton(
                onPressed: chosen == null
                    ? null
                    : () => Navigator.of(context).pop(chosen),
                child: const Text('Add it'),
              ),
            ]
          : choices(
              warned: true,
              no: 'Do not add',
              onNo: () => Navigator.of(context).pop(),
              yes: 'Add it',
              onYes: () => Navigator.of(context).pop(chosen),
            ),
    );
  }

  Widget _list(ThemeData theme, List<Item> items) => DecoratedBox(
    decoration: BoxDecoration(
      border: Border.all(color: theme.dividerColor),
      borderRadius: BorderRadius.circular(8),
    ),
    child: ConstrainedBox(
      constraints: const BoxConstraints(maxHeight: 240),
      child: ListView(
        shrinkWrap: items.length < 8,
        padding: const EdgeInsets.symmetric(vertical: 4),
        children: [
          if (widget.whole case final whole?)
            ListTile(
              key: const Key('grant-whole'),
              dense: true,
              leading: const Icon(Icons.shield_outlined, size: 18),
              title: Text(whole),
              subtitle: const Text('What is added to it later too'),
              selected: _whole,
              trailing: _whole ? _chosenMark : null,
              onTap: () => setState(() {
                _whole = true;
                _item = null;
              }),
            ),
          for (final each in items)
            ListTile(
              key: Key('grant-item-${each.id}'),
              dense: true,
              leading: Icon(kindIcon(each.kind), size: 18),
              title: Text(
                oneLine(each.title ?? each.id),
                maxLines: 1,
                overflow: TextOverflow.ellipsis,
              ),
              subtitle: Text(kindLabel(each.kind)),
              selected: _item == each.id,
              trailing: _item == each.id ? _chosenMark : null,
              onTap: () => setState(() {
                _whole = false;
                _item = each.id;
              }),
            ),
        ],
      ),
    ),
  );
}
