import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'access.dart';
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

/// Whether [grant] is of everything in a vault of another machine: `lab/`.
bool isInnerVault(Grant grant) => grant.item?.endsWith('/') ?? false;

/// What a grant is called: its item's title while its vault is open, else the id it is kept by.
String grantName(Vault vault, Grant grant, {required String whole}) {
  final id = grant.item;
  if (id == null) return whole;
  if (isInnerVault(grant)) {
    return '${oneLine(id.substring(0, id.length - 1), most: 80)}: $whole';
  }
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
        grant.item == null || isInnerVault(grant)
            ? Icons.shield_outlined
            : Icons.lock_outline,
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

/// What a machine or a program may do that no level includes, vault by vault and item by item.
class BeyondGroup extends StatefulWidget {
  const BeyondGroup({
    super.key,
    required this.vault,
    required this.held,
    required this.onChanged,
  });

  final Vault vault;
  final List<Beyond> held;
  final ValueChanged<List<Beyond>> onChanged;

  @override
  State<BeyondGroup> createState() => _BeyondGroupState();
}

class _BeyondGroupState extends State<BeyondGroup> {
  /// Chosen here, with nothing given for it yet: only what gives something is kept.
  final _new = <Grant>[];

  static Beyond _nothing(Grant grant) => (
    grant: grant,
    sessions: false,
    places: false,
    options: false,
    leases: false,
  );

  List<Beyond> get _all => [
    ...widget.held,
    for (final grant in _new)
      if (!widget.held.any((each) => each.grant == grant)) _nothing(grant),
  ];

  void _keep(List<Beyond> all) => widget.onChanged([
    for (final each in all)
      if (each.sessions || each.places || each.options || each.leases) each,
  ]);

  Future<void> _add() async {
    final grant = await pickGrant(
      context,
      widget.vault,
      title: 'Allow something special',
      whole: 'Everything in it',
      served: true,
    );
    if (grant == null || !mounted || _new.contains(grant)) return;
    setState(() => _new.add(grant));
  }

  void _remove(Grant grant) {
    setState(() => _new.remove(grant));
    if (widget.held.any((each) => each.grant == grant)) {
      _keep([...widget.held.where((each) => each.grant != grant)]);
    }
  }

  void _change(Beyond next) {
    // It stays on the page when its last switch goes off.
    if (!_new.contains(next.grant)) _new.add(next.grant);
    _keep([for (final each in _all) each.grant == next.grant ? next : each]);
  }

  @override
  Widget build(BuildContext context) => GrantGroup(
    title: 'What no level includes',
    description:
        'Each is off until you allow it, also for one that may do everything.',
    vault: widget.vault,
    grants: [for (final each in _all) each.grant],
    whole: 'Everything in it',
    empty: 'Nothing special',
    addLabel: 'Allow something special',
    onAdd: _add,
    onRemove: _remove,
    below: (grant) => _switches(_all.firstWhere((each) => each.grant == grant)),
  );

  Widget _switches(Beyond held) {
    Widget one(String title, String about, bool on, Beyond Function(bool) to) =>
        SettingsSwitch(
          title: title,
          description: about,
          value: on,
          indented: true,
          onChanged: (on) => _change(to(on)),
        );
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        one(
          'Use sessions',
          'Items that keep somebody signed in, such as a browser’s, as far as it may use the others.',
          held.sessions,
          (on) => (
            grant: held.grant,
            sessions: on,
            places: held.places,
            options: held.options,
            leases: held.leases,
          ),
        ),
        one(
          'Say where an item is kept',
          'A folder or a collection others see shares the item with them.',
          held.places,
          (on) => (
            grant: held.grant,
            sessions: held.sessions,
            places: on,
            options: held.options,
            leases: held.leases,
          ),
        ),
        one(
          'Set the vault’s own options',
          'What this type of vault takes beside the fields.',
          held.options,
          (on) => (
            grant: held.grant,
            sessions: held.sessions,
            places: held.places,
            options: on,
            leases: held.leases,
          ),
        ),
        one(
          'Borrow for a time',
          'Read under a lease, which can lock others out until it ends.',
          held.leases,
          (on) => (
            grant: held.grant,
            sessions: held.sessions,
            places: held.places,
            options: held.options,
            leases: on,
          ),
        ),
      ],
    );
  }
}

/// The folders a machine or a program has a level of its own for.
class FolderGroup extends StatelessWidget {
  const FolderGroup({
    super.key,
    required this.vault,
    required this.held,
    required this.onChanged,
  });

  final Vault vault;
  final List<FolderMay> held;
  final ValueChanged<List<FolderMay>> onChanged;

  static bool _same(FolderMay a, FolderMay b) =>
      a.vault == b.vault && samePlace(a.folder, b.folder);

  Future<void> _add(BuildContext context) async {
    final added = await showVaultDialog<FolderMay>(
      context,
      vault,
      label: 'Choose a folder',
      builder: (context) => _FolderPicker(vault: vault),
    );
    if (added != null && !held.any((each) => _same(each, added))) {
      onChanged([...held, added]);
    }
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: vault,
    builder: (context, _) => SettingsGroup(
      title: 'Single folders',
      description:
          'What is in a folder, and in those beneath it, goes by what you choose here and not by what it may do with the '
          'rest. An item in several of them gets the least.',
      trailing: TextButton.icon(
        onPressed: () => _add(context),
        icon: const Icon(Icons.add, size: 18),
        label: const Text('Choose a folder'),
      ),
      children: [
        if (held.isEmpty) const SettingsRow(title: 'No folder'),
        for (final each in held) _row(each),
      ],
    ),
  );

  Widget _row(FolderMay each) {
    final name = oneLine(placeText(each.folder), most: 80);
    final kept = oneLine(each.vault);
    final isGone =
        vault.listedOf(each.vault)?.done == true &&
        !foldersOf(
          vault,
          each.vault,
        ).any((folder) => samePlace(folder, each.folder));
    return SettingsRow(
      key: ValueKey('folder ${each.vault} ${placeText(each.folder)}'),
      leading: const Icon(Icons.folder_outlined, size: 18),
      title: name,
      description: vault.rowOf(each.vault) == null
          ? 'In $kept, which is not among your vaults'
          : isGone
          ? 'In $kept, where no folder has that name now'
          : 'In $kept',
      control: TextButton(
        onPressed: () => onChanged([
          for (final other in held)
            if (!_same(other, each)) other,
        ]),
        child: Text('Remove', semanticsLabel: 'Remove $name'),
      ),
      content: SegmentedChoice<MachineAccess>(
        label: 'What it may do in $name',
        options: accessOptions,
        selected: each.access,
        onChanged: (access) => onChanged([
          for (final other in held)
            _same(other, each)
                ? (vault: each.vault, folder: each.folder, access: access)
                : other,
        ]),
      ),
    );
  }
}

/// The folders of the vault [name], those that hold others included: the ones it tells and the ones its items are in.
List<List<String>> foldersOf(Vault vault, String name) {
  final folders = <String, List<String>>{};
  void note(List<String> segments) {
    for (var depth = 1; depth <= segments.length; depth++) {
      final folder = segments.sublist(0, depth);
      folders[placeText(folder)] = folder;
    }
  }

  for (final place in vault.placesOf(name)) {
    note(place.segments ?? const []);
  }
  for (final item in vault.listedOf(name)?.items ?? const <Item>[]) {
    for (final place in item.places ?? const <ItemPlace>[]) {
      note(place.segments ?? const []);
    }
  }
  final names = folders.keys.toList()..sort();
  return [for (final name in names) folders[name]!];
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
  bool signs = false,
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
    signs: signs,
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
    required this.signs,
    this.privateKeyWarning,
  });

  final Vault vault;
  final String title;

  /// The items that may be chosen.
  final bool Function(Item item) where;
  final String nothing;

  /// What choosing a whole vault gives; null where only an item can be chosen.
  final String? whole;

  /// Whether a vault whose items are another machine's is left out.
  final bool ownOnly;

  /// Whether what is chosen is for a machine or a program: a vault of another machine is then left out unless it is passed on.
  final bool served;

  /// With [served], whether it is to sign with: the keys of another machine are passed on by a switch of their own.
  final bool signs;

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
          !(widget.ownOnly ||
              widget.served && row.passesOn != true ||
              widget.signs && row.passesOnKeys != true))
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

  /// The vaults of the other machine that [name] is, as its places and its items' ids begin; none for a vault of this computer.
  List<String> _inner(String name) {
    final vault = widget.vault;
    if (vault.rowOf(name)?.relays != true) return const [];
    return {
      for (final place in vault.placesOf(name))
        if (place.segments case [final within]) within,
      for (final item in vault.listedOf(name)?.items ?? const <Item>[])
        if (item.id.indexOf('/') case final at when at > 0)
          item.id.substring(0, at),
    }.toList()..sort();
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
            (item) =>
                (_whole ||
                    item.id == _item ||
                    (_item?.endsWith('/') ?? false) &&
                        item.id.startsWith(_item!)) &&
                holdsPrivateKey(item),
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
          _VaultChips(
            rows: rows,
            chosen: name,
            onChosen: (name) => setState(() => _choose(name)),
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
            _list(theme, items, _inner(name)),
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

  Widget _list(ThemeData theme, List<Item> items, List<String> inner) =>
      DecoratedBox(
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
              if (widget.whole case final whole?)
                for (final within in inner)
                  ListTile(
                    key: Key('grant-inner-$within'),
                    dense: true,
                    leading: const Icon(Icons.shield_outlined, size: 18),
                    title: Text('${oneLine(within, most: 80)}: $whole'),
                    subtitle: const Text(
                      'Only this vault of the other machine',
                    ),
                    selected: _item == '$within/',
                    trailing: _item == '$within/' ? _chosenMark : null,
                    onTap: () => setState(() {
                      _whole = false;
                      _item = '$within/';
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

/// The vaults to choose from, of which an open one can be chosen.
class _VaultChips extends StatelessWidget {
  const _VaultChips({
    required this.rows,
    required this.chosen,
    required this.onChosen,
  });

  final List<InstanceRow> rows;
  final String? chosen;
  final ValueChanged<String> onChosen;

  @override
  Widget build(BuildContext context) => Column(
    crossAxisAlignment: CrossAxisAlignment.stretch,
    children: [
      Text('Vault', style: Theme.of(context).textTheme.labelLarge),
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
              selected: chosen == row.name,
              onSelected: row.state == InstanceRowState.unlocked
                  ? (_) => onChosen(row.name)
                  : null,
            ),
        ],
      ),
      if (rows.any((row) => row.state != InstanceRowState.unlocked))
        Padding(
          padding: const EdgeInsets.only(top: 6),
          child: Text(
            'Unlock a vault to choose from it.',
            style: TextStyle(color: LookTokens.of(context).muted),
          ),
        ),
    ],
  );
}

/// Asks for a folder of a vault, and what may be done with what is in it.
class _FolderPicker extends StatefulWidget {
  const _FolderPicker({required this.vault});

  final Vault vault;

  @override
  State<_FolderPicker> createState() => _FolderPickerState();
}

class _FolderPickerState extends State<_FolderPicker> {
  String? _in;
  List<String>? _folder;
  var _access = MachineAccess.read;

  /// Those with something to give: a vault of another machine only where it is passed on.
  List<InstanceRow> get _rows => [
    for (final row in widget.vault.rows ?? const <InstanceRow>[])
      if (row.relays != true || row.passesOn == true) row,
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
    _folder = null;
    final vault = widget.vault;
    if (vault.listedOf(name) == null && !vault.loadingOf(name)) {
      WidgetsBinding.instance.addPostFrameCallback((_) => vault.load(name));
    }
  }

  @override
  Widget build(BuildContext context) =>
      ListenableBuilder(listenable: widget.vault, builder: _dialog);

  Widget _dialog(BuildContext context, Widget? _) {
    final theme = Theme.of(context);
    final look = LookTokens.of(context);
    final (name, folder) = (_in, _folder);
    final listed = name == null ? null : widget.vault.listedOf(name);
    final folders = name == null
        ? const <List<String>>[]
        : foldersOf(widget.vault, name);
    return ShellDialog(
      title: 'Choose a folder',
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          _VaultChips(
            rows: _rows,
            chosen: name,
            onChosen: (name) => setState(() => _choose(name)),
          ),
          const SizedBox(height: 16),
          Text('Folder', style: theme.textTheme.labelLarge),
          const SizedBox(height: 6),
          if (name == null)
            Text('No vault is open.', style: TextStyle(color: look.muted))
          else if (listed == null)
            const LinearProgressIndicator()
          else if (!listed.done)
            Text(
              listed.why ?? 'Its folders could not be listed.',
              style: TextStyle(color: look.danger),
            )
          else if (folders.isEmpty)
            Text('It has no folder.', style: TextStyle(color: look.muted))
          else
            ConstrainedBox(
              constraints: const BoxConstraints(maxHeight: 240),
              child: ListView(
                shrinkWrap: folders.length < 8,
                children: [
                  for (final each in folders)
                    ListTile(
                      key: Key('grant-folder-${placeText(each)}'),
                      dense: true,
                      contentPadding: EdgeInsetsDirectional.only(
                        start: 16.0 * each.length,
                        end: 16,
                      ),
                      leading: const Icon(Icons.folder_outlined, size: 18),
                      title: Text(
                        oneLine(each.last),
                        maxLines: 1,
                        overflow: TextOverflow.ellipsis,
                      ),
                      selected: folder != null && samePlace(folder, each),
                      trailing: folder != null && samePlace(folder, each)
                          ? _GrantPickerState._chosenMark
                          : null,
                      onTap: () => setState(() => _folder = each),
                    ),
                ],
              ),
            ),
          const SizedBox(height: 16),
          SegmentedChoice<MachineAccess>(
            label: 'What it may do there',
            options: accessOptions,
            selected: _access,
            onChanged: (access) => setState(() => _access = access),
          ),
          const SizedBox(height: 8),
          Text(switch (_access) {
            MachineAccess.none =>
              'It is told of nothing there, whatever else you let it do.',
            MachineAccess.read => 'It may see and read what is there.',
            MachineAccess.modify => 'It may add to it and change it as well.',
            MachineAccess.full => 'It may remove what is there, and read and use the private keys as well.',
          }),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => Navigator.of(context).pop(),
          child: const Text('Cancel'),
        ),
        FilledButton(
          onPressed: name == null || folder == null
              ? null
              : () =>
                    Navigator.of(context)
                        .pop((vault: name, folder: folder, access: _access)),
          child: const Text('Add it'),
        ),
      ],
    );
  }
}
