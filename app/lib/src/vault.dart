import 'dart:async';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'detail.dart';
import 'dialogs.dart';
import 'instance_dialog.dart';
import 'item_dialog.dart';
import 'unlock.dart';

/// What the window shows of the library: the instances, the one chosen with its items, and the item chosen. Holds no
/// value: a value is read by the detail at the moment it is shown or copied.
class Vault extends ChangeNotifier {
  Vault(this.core);

  final Core core;

  /// The configured instances; null until they are first read.
  List<InstanceRow>? rows;

  /// Why the instances or the configuration could not be read.
  String? problem;

  /// The instance chosen, and the kind of item it is narrowed to (null for every kind).
  String? instance;
  String? kind;

  /// The item chosen, by its reference.
  String? item;

  /// What the search box holds: matched against titles and hosts.
  String query = '';

  /// Fires when what a person sees must not keep a revealed value on screen: a dialog opens.
  final concealing = Signal();

  final Map<String, Listed> _listed = {};
  final Set<String> _loading = {};
  var _disposed = false;

  InstanceRow? get row => rowOf(instance);

  InstanceRow? rowOf(String? name) =>
      rows?.where((row) => row.name == name).firstOrNull;

  Listed? listedOf(String name) => _listed[name];

  bool loadingOf(String name) => _loading.contains(name);

  @override
  void notifyListeners() {
    if (!_disposed) super.notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    concealing.dispose();
    super.dispose();
  }

  /// Tells whatever shows a revealed value to hide it.
  void conceal() => concealing.fire();

  /// Reads the instances again, and the items of those that are open.
  Future<void> refresh() async {
    try {
      final config = await core.config();
      rows = await core.instances();
      problem = config.problem == null
          ? null
          : 'The configuration at ${config.path} could not be read: ${config.problem}';
    } on CoreFailure catch (failure) {
      rows ??= const [];
      problem = failure.message;
    }
    if (rowOf(instance) == null) {
      instance = rows!.firstOrNull?.name;
      kind = null;
      item = null;
    }
    notifyListeners();
    await Future.wait([
      for (final row in rows!)
        if (row.state == InstanceRowState.unlocked) load(row.name),
    ]);
  }

  /// Lists the items of [name] again.
  Future<void> load(String name) async {
    _loading.add(name);
    notifyListeners();
    try {
      _listed[name] = await core.list(name);
    } on CoreFailure catch (failure) {
      _listed[name] = Listed(Outcome.unavailable, why: failure.message);
    }
    _loading.remove(name);
    if (_listed[name]?.outcome == Outcome.locked) await restate(name);
    notifyListeners();
  }

  /// Reads the lock of [name] again.
  Future<void> restate(String name) async {
    try {
      replace(await core.state(name));
    } on CoreFailure catch (failure) {
      problem = failure.message;
      notifyListeners();
    }
  }

  void replace(InstanceRow row) {
    final now = rows;
    if (now == null) return;
    rows = [for (final each in now) each.name == row.name ? row : each];
    if (row.state != InstanceRowState.unlocked) {
      _listed.remove(row.name);
      if (instance == row.name) item = null;
    }
    notifyListeners();
  }

  void choose(String name, {String? kind}) {
    if (instance != name) item = null;
    instance = name;
    this.kind = kind;
    notifyListeners();
    if (rowOf(name)?.state == InstanceRowState.unlocked &&
        !_listed.containsKey(name) &&
        !_loading.contains(name)) {
      unawaited(load(name));
    }
  }

  void chooseItem(String? reference) {
    if (item == reference) return;
    item = reference;
    notifyListeners();
  }

  void search(String text) {
    query = text;
    notifyListeners();
  }

  /// An unlock was answered with the instance as it now stands.
  Future<void> unlocked(InstanceRow row) async {
    replace(row);
    if (row.state == InstanceRowState.unlocked) await load(row.name);
  }

  Future<void> lock(String name) async {
    item = instance == name ? null : item;
    try {
      replace(await core.lock(name));
    } on CoreFailure catch (failure) {
      problem = failure.message;
      notifyListeners();
    }
  }

  /// The items of the instance chosen, narrowed to its kind and to the search.
  List<Item> get shown {
    final name = instance;
    final items = name == null ? null : _listed[name]?.items;
    if (items == null) return const [];
    final words = query.toLowerCase().split(' ').where((w) => w.isNotEmpty);
    return [
      for (final item in items)
        if ((kind == null || item.kind == kind) &&
            words.every((word) => matches(item, word)))
          item,
    ];
  }

  /// Matches the title and the hosts, never a field.
  static bool matches(Item item, String word) =>
      (item.title ?? item.id).toLowerCase().contains(word) ||
      (item.hosts ?? const []).any((h) => h.toLowerCase().contains(word));

  /// The kinds of item [name] holds, with how many of each.
  Map<String, int> kindsOf(String name) {
    final counts = <String, int>{};
    for (final item in _listed[name]?.items ?? const <Item>[]) {
      counts[item.kind] = (counts[item.kind] ?? 0) + 1;
    }
    return Map.fromEntries(
      counts.entries.toList()..sort((a, b) => a.key.compareTo(b.key)),
    );
  }
}

/// A person's word for a kind of item.
String kindLabel(String kind) => switch (kind) {
  '' => 'Item',
  final word => word[0].toUpperCase() + word.substring(1).replaceAll('_', ' '),
};

IconData kindIcon(String kind) => switch (kind) {
  'login' => Icons.person_outline,
  'note' || 'secure_note' => Icons.sticky_note_2_outlined,
  'card' => Icons.credit_card,
  'identity' => Icons.badge_outlined,
  'token' || 'key' || 'ssh_key' => Icons.vpn_key_outlined,
  _ => Icons.lock_outline,
};

/// What a lock state is called.
String stateLabel(InstanceRowState state) => switch (state) {
  InstanceRowState.unlocked => 'Unlocked',
  InstanceRowState.locked => 'Locked',
  InstanceRowState.unavailable => 'Unavailable',
  InstanceRowState.broken => 'Not working',
  _ => 'Unknown',
};

/// The vaults, each with its kinds under it, the search over them and a button that adds one.
class InstancesPane extends StatelessWidget {
  const InstancesPane({super.key, required this.vault, required this.search});

  final Vault vault;
  final FocusNode search;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: vault,
    builder: (context, _) {
      final look = LookTokens.of(context);
      final rows = vault.rows ?? const <InstanceRow>[];
      return SidePane(
        title: 'Vaults',
        trailing: ToolButton(
          icon: Icons.add,
          tooltip: 'Add a vault',
          onPressed: () => addInstance(context, vault),
        ),
        aboveDivider: [
          Padding(
            padding: const EdgeInsets.fromLTRB(8, 0, 8, 8),
            child: TextField(
              focusNode: search,
              onChanged: vault.search,
              decoration: const InputDecoration(
                isDense: true,
                prefixIcon: Icon(Icons.search, size: 18),
                hintText: 'Search titles and hosts',
                border: OutlineInputBorder(),
              ),
            ),
          ),
        ],
        body: ListView(
          padding: const EdgeInsets.symmetric(horizontal: 6, vertical: 4),
          children: [
            for (final row in rows) ...[
              MenuArea(
                items: () => _menu(context, row),
                child: SideRow(
                  leading: Icon(
                    row.state == InstanceRowState.unlocked
                        ? Icons.lock_open
                        : row.state == InstanceRowState.locked
                        ? Icons.lock_outline
                        : Icons.error_outline,
                    size: 18,
                    semanticLabel: stateLabel(row.state),
                    color:
                        row.state == InstanceRowState.unlocked ||
                            row.state == InstanceRowState.locked
                        ? null
                        : look.danger,
                  ),
                  title: row.name,
                  subtitle: row.title ?? row.providerName,
                  selected: vault.instance == row.name && vault.kind == null,
                  onTap: () => vault.choose(row.name),
                  trailing: [
                    ToolMenu(
                      icon: Icons.more_horiz,
                      tooltip: 'More for ${row.name}',
                      items: () => _menu(context, row),
                    ),
                  ],
                ),
              ),
              for (final MapEntry(key: kind, value: count)
                  in vault.kindsOf(row.name).entries)
                Padding(
                  padding: const EdgeInsetsDirectional.only(start: 24),
                  child: SideRow(
                    leading: Icon(kindIcon(kind), size: 16),
                    title: '${kindLabel(kind)}  ($count)',
                    selected: vault.instance == row.name && vault.kind == kind,
                    onTap: () => vault.choose(row.name, kind: kind),
                  ),
                ),
            ],
          ],
        ),
      );
    },
  );

  List<ShellMenuItem> _menu(BuildContext context, InstanceRow row) => [
    if (row.state == InstanceRowState.unlocked && row.canLock == true)
      ShellMenuItem(
        label: 'Lock',
        icon: Icons.lock_outline,
        onPressed: () => vault.lock(row.name),
      ),
    ShellMenuItem(
      label: 'Edit',
      icon: Icons.edit_outlined,
      onPressed: () => editInstance(context, vault, row.name),
    ),
    ShellMenuItem(
      label: 'Remove',
      icon: Icons.delete_outline,
      onPressed: () => removeInstance(context, vault, row.name),
    ),
  ];
}

/// The items of the vault chosen beside the item chosen; the unlock form alone, in the whole room, while it is locked.
class ItemsPage extends StatelessWidget {
  const ItemsPage({super.key, required this.vault, required this.layout});

  final Vault vault;
  final ShellLayout layout;

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: vault,
    builder: (context, _) {
      final row = vault.row;
      final reference = vault.item;
      // No room for an item chosen while there are no items to choose from: a locked vault's form takes it all.
      if (!_hasItems(row)) return _list(context, row);
      return ListDetail(
        layout: layout,
        id: 'items',
        label: 'Items',
        detailLabel: 'Item',
        size: 440,
        listMin: 320,
        list: _list(context, row),
        detail: row == null || reference == null
            ? null
            : ItemDetail(
                key: ValueKey(reference),
                vault: vault,
                row: row,
                reference: reference,
              ),
        empty: const EmptyState(
          icon: Icons.touch_app_outlined,
          title: 'No item chosen',
          body: 'Choose an item to see its fields.',
        ),
        onClose: () => vault.chooseItem(null),
      );
    },
  );

  /// Whether the items of [row] are listed, so that one can be chosen.
  bool _hasItems(InstanceRow? row) {
    if (row == null || row.state != InstanceRowState.unlocked) return false;
    final listed = vault.listedOf(row.name);
    return listed != null && listed.done && listed.items.isNotEmpty;
  }

  Widget _list(BuildContext context, InstanceRow? row) {
    if (vault.rows == null) {
      return const _Loading('Opening the vaults');
    }
    if (row == null) {
      return EmptyState(
        icon: Icons.inventory_2_outlined,
        title: vault.problem == null ? 'No vaults yet' : 'No vaults',
        body: vault.problem ?? 'Add a vault: a Bitwarden account, the system\'s store, or one for trying things out.',
        problem: vault.problem != null,
        actions: [
          FilledButton(
            onPressed: () => addInstance(context, vault),
            child: const Text('Add a vault'),
          ),
        ],
      );
    }
    switch (row.state) {
      case InstanceRowState.locked:
        return UnlockView(
          key: ValueKey('unlock-${row.name}'),
          vault: vault,
          row: row,
        );
      case InstanceRowState.unlocked:
        break;
      case InstanceRowState.unavailable:
        return _problem(
          context,
          row,
          Icons.cloud_off_outlined,
          '${row.name} is unavailable',
          row.why ?? 'Its store cannot be used on this computer now.',
        );
      default:
        return _problem(
          context,
          row,
          Icons.error_outline,
          '${row.name} is not working',
          row.why ?? 'Its provider could not say why.',
        );
    }
    final listed = vault.listedOf(row.name);
    if (listed == null || (vault.loadingOf(row.name) && !listed.done)) {
      return _Loading('Loading the items of ${row.name}');
    }
    if (!listed.done) {
      return _problem(
        context,
        row,
        Icons.error_outline,
        switch (listed.outcome) {
          Outcome.unreachable => '${row.name} cannot be reached',
          Outcome.refused => '${row.name} refused to list its items',
          _ => 'The items of ${row.name} could not be listed',
        },
        listed.why ?? 'Its provider could not say why.',
      );
    }
    if (listed.items.isEmpty) {
      return EmptyState(
        icon: Icons.inventory_2_outlined,
        title: 'Nothing in ${row.name} yet',
        body: row.canWrite == true
            ? 'Add a login, a note or a key.'
            : 'Its provider lets nothing be added from here.',
        actions: [
          if (row.canWrite == true)
            FilledButton(
              onPressed: () => addItem(context, vault),
              child: const Text('Add an item'),
            ),
        ],
      );
    }
    final shown = vault.shown;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        _ListBar(vault: vault, row: row, count: shown.length),
        const Divider(height: 1),
        Expanded(
          child: ItemTable<Item>(
            rows: shown,
            rowId: (item) => item.reference,
            rowName: (item) => item.title ?? item.id,
            onOpen: (item) => vault.chooseItem(item.reference),
            empty: EmptyState(
              icon: Icons.search_off,
              title: 'Nothing matches',
              body: vault.query.isEmpty
                  ? 'No item of this kind.'
                  : 'No title or host has "${vault.query}".',
            ),
            columns: [
              ItemColumn(
                id: 'title',
                label: 'Title',
                flex: 3,
                cell: (context, item) => Row(
                  children: [
                    Tooltip(
                      message: kindLabel(item.kind),
                      child: Icon(
                        kindIcon(item.kind),
                        size: 18,
                        semanticLabel: kindLabel(item.kind),
                      ),
                    ),
                    const SizedBox(width: 8),
                    Expanded(
                      child: Text(
                        item.title ?? item.id,
                        overflow: TextOverflow.ellipsis,
                        style: item.reference == vault.item
                            ? const TextStyle(fontWeight: FontWeight.w600)
                            : null,
                      ),
                    ),
                  ],
                ),
              ),
              ItemColumn(
                id: 'host',
                label: 'Host',
                flex: 2,
                leaves: 1,
                cell: (context, item) => Text(
                  item.hosts?.firstOrNull ?? 'none',
                  overflow: TextOverflow.ellipsis,
                  style: item.hosts?.firstOrNull == null
                      ? TextStyle(color: Theme.of(context).hintColor)
                      : null,
                ),
              ),
            ],
            // Rows at every width: a list of cards shows four items where rows show twenty.
            cardsBelow: 0,
          ),
        ),
      ],
    );
  }

  Widget _problem(
    BuildContext context,
    InstanceRow row,
    IconData icon,
    String title,
    String why,
  ) => EmptyState(
    icon: icon,
    title: title,
    body: why,
    problem: true,
    actions: [
      OutlinedButton(
        onPressed: () async {
          await vault.restate(row.name);
          if (vault.rowOf(row.name)?.state == InstanceRowState.unlocked) {
            await vault.load(row.name);
          }
        },
        child: const Text('Try again'),
      ),
    ],
  );
}

class _ListBar extends StatelessWidget {
  const _ListBar({required this.vault, required this.row, required this.count});

  final Vault vault;
  final InstanceRow row;
  final int count;

  @override
  Widget build(BuildContext context) {
    final kind = vault.kind;
    return Padding(
      padding: const EdgeInsets.fromLTRB(16, 6, 8, 6),
      child: Row(
        children: [
          Expanded(
            child: Text(
              '${kind == null ? row.name : '${row.name} · ${kindLabel(kind)}'}  ·  $count',
              style: Theme.of(context).textTheme.titleSmall,
              overflow: TextOverflow.ellipsis,
            ),
          ),
          if (vault.loadingOf(row.name))
            const Padding(
              padding: EdgeInsets.all(6),
              child: SizedBox.square(
                dimension: 16,
                child: CircularProgressIndicator(strokeWidth: 2),
              ),
            ),
          ToolButton(
            icon: Icons.refresh,
            tooltip: 'List again',
            onPressed: () => vault.load(row.name),
          ),
          if (row.canWrite == true)
            ToolButton(
              icon: Icons.add,
              tooltip: 'Add an item',
              onPressed: () => addItem(context, vault),
            ),
          // The word beside the icon: a bare lock reads as the vault's state, not as what the button does.
          if (row.canLock == true)
            Tooltip(
              message: 'Lock ${row.name}',
              child: TextButton.icon(
                icon: const Icon(Icons.lock_outline, size: 18),
                label: const Text('Lock'),
                onPressed: () => vault.lock(row.name),
              ),
            ),
        ],
      ),
    );
  }
}

class _Loading extends StatelessWidget {
  const _Loading(this.what);

  final String what;

  @override
  Widget build(BuildContext context) => Center(
    child: Column(
      mainAxisSize: MainAxisSize.min,
      children: [
        const CircularProgressIndicator(),
        const SizedBox(height: 16),
        Text(what),
      ],
    ),
  );
}
