import 'dart:async';

import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'brand.dart';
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

  /// The place chosen in it (a folder), or null for the whole vault.
  Spot? place;

  /// Whether the items beneath the place chosen show too, not only those directly in it.
  var deep = false;

  /// The item chosen, by its reference.
  String? item;

  /// What the search box holds: matched against titles, user names and hosts.
  String query = '';

  /// Fires when what a person sees must not keep a revealed value on screen: a dialog opens.
  final concealing = Signal();

  final Map<String, Listed> _listed = {};
  final Map<String, PlacesAnswer> _places = {};
  final Set<String> _loading = {};
  var _disposed = false;

  InstanceRow? get row => rowOf(instance);

  InstanceRow? rowOf(String? name) =>
      rows?.where((row) => row.name == name).firstOrNull;

  Listed? listedOf(String name) => _listed[name];

  /// The places of [name], parents before what they hold; none while they are not read or it keeps none.
  List<PlaceRow> placesOf(String name) {
    final answer = _places[name];
    return answer != null && answer.done ? answer.places : const [];
  }

  /// The place of [name] at [segments], when it is one the vault answered.
  PlaceRow? placeAt(String name, List<String> segments) =>
      placesOf(name)
          .where((place) => samePlace(place.segments ?? const [], segments))
          .firstOrNull;

  bool loadingOf(String name) => _loading.contains(name);

  /// The vaults more than one way leads to, as the library last told them.
  List<WaysSameItem> _ways = const [];
  var _asksWays = 0;

  /// The vault that shows what [name] holds, or what it holds in [within]: the first way to it, while that one is open. Null
  /// where this way shows it itself.
  String? sameAs(String name, [String within = '']) {
    for (final each in _ways) {
      final open = each.ways.where(
        (way) => rowOf(way.vault)?.state == InstanceRowState.unlocked,
      );
      final first = open.firstOrNull;
      if (first == null) continue;
      if (first.vault == name && first.within == within) return null;
      if (each.ways.any((way) => way.vault == name && way.within == within)) {
        return first.within.isEmpty
            ? first.vault
            : '${first.vault}/${first.within}';
      }
    }
    return null;
  }

  /// Whether [item] of [name] is in a vault shown another way.
  bool isAgain(String name, Item item) {
    if (_ways.isEmpty) return false;
    final slash = item.id.indexOf('/');
    return sameAs(name) != null ||
        slash > 0 && sameAs(name, item.id.substring(0, slash)) != null;
  }

  /// Asks which vaults are one. Another machine may take a while to answer: what is shown does not wait for it.
  Future<void> _rejoin() async {
    final asks = ++_asksWays;
    List<WaysSameItem> ways;
    try {
      ways = await core.ways();
    } on CoreFailure {
      ways = const [];
    }
    if (_disposed || asks != _asksWays) return;
    _ways = ways;
    notifyListeners();
  }

  /// For each open vault that locks itself, when it does. It is read again then: nobody else says that it locked.
  final Map<String, Timer> _locks = {};

  void _awaitLock(InstanceRow row) {
    _locks.remove(row.name)?.cancel();
    final seconds = row.locksIn;
    if (_disposed ||
        seconds == null ||
        row.state != InstanceRowState.unlocked) {
      return;
    }
    // A vault that opened itself again meanwhile is waited for anew.
    _locks[row.name] = Timer(
      Duration(seconds: seconds + 1),
      () => unawaited(restate(row.name)),
    );
  }

  @override
  void notifyListeners() {
    if (!_disposed) super.notifyListeners();
  }

  @override
  void dispose() {
    _disposed = true;
    for (final each in _locks.values) {
      each.cancel();
    }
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
      rows!.forEach(_awaitLock);
      problem = config.problem == null
          ? null
          : 'The configuration at ${config.path} could not be read: ${config.problem}';
    } on CoreFailure catch (failure) {
      rows ??= const [];
      problem = failure.message;
    }
    for (final name in [..._locks.keys]) {
      if (rowOf(name) == null) _locks.remove(name)?.cancel();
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
    unawaited(_rejoin());
  }

  var _changes = 0;

  /// Lists what is open again when [count], how many items others wrote or removed, has grown.
  void changed(int? count) {
    if (count == null || count <= _changes) return;
    _changes = count;
    for (final row in rows ?? const <InstanceRow>[]) {
      if (row.state == InstanceRowState.unlocked) unawaited(load(row.name));
    }
    unawaited(_rejoin());
  }

  /// Lists the items of [name] again.
  Future<void> load(String name) async {
    _loading.add(name);
    notifyListeners();
    final placed = rowOf(name)?.canPlace == true;
    try {
      _listed[name] = await core.list(name);
    } on CoreFailure catch (failure) {
      _listed[name] = Listed(Outcome.unavailable, why: failure.message);
    }
    try {
      _places[name] = placed && _listed[name]!.done
          ? await core.places(name)
          : const PlacesAnswer(Outcome.unavailable);
    } on CoreFailure catch (failure) {
      _places[name] = PlacesAnswer(Outcome.unavailable, why: failure.message);
    }
    // A folder chosen that is gone (its last item moved out) is no longer a place to show.
    final chosen = place;
    if (instance == name &&
        chosen != null &&
        placeAt(name, chosen.segments) == null) {
      place = null;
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
    _awaitLock(row);
    if (row.state != InstanceRowState.unlocked) {
      _listed.remove(row.name);
      _places.remove(row.name);
      if (instance == row.name) {
        item = null;
        place = null;
      }
    }
    notifyListeners();
  }

  void choose(String name, {String? kind, Spot? place}) {
    if (instance != name) item = null;
    instance = name;
    this.kind = kind;
    this.place = place;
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

  /// Shows the items beneath the place chosen too, or only those directly in it.
  void beneath(bool on) {
    deep = on;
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
    unawaited(_rejoin());
  }

  /// Locks every vault that is open and can be locked, and takes what is revealed off the screen.
  Future<void> lockAll() async {
    conceal();
    await Future.wait([
      clearSecretCopy(),
      for (final row in rows ?? const <InstanceRow>[])
        if (row.state == InstanceRowState.unlocked && row.canLock == true)
          lock(row.name),
    ]);
  }

  /// Locks the vault [name]. A secret copied here goes from the clipboard with it, whichever vault it came from.
  Future<void> lock(String name) async {
    unawaited(clearSecretCopy());
    item = instance == name ? null : item;
    try {
      replace(await core.lock(name));
    } on CoreFailure catch (failure) {
      problem = failure.message;
      notifyListeners();
    }
  }

  /// The items of the instance chosen, narrowed to its kind, its place and to the search.
  List<Item> get shown {
    final name = instance;
    final items = name == null ? null : _listed[name]?.items;
    if (items == null) return const [];
    final words = query.toLowerCase().split(' ').where((w) => w.isNotEmpty);
    return [
      for (final item in items)
        if ((kind == null || item.kind == kind) &&
            isIn(item, place, deep: deep) &&
            words.every((word) => matches(item, word)))
          item,
    ];
  }

  /// Whether [item] sits in [place] (anywhere for null), or beneath it when [deep].
  static bool isIn(Item item, Spot? place, {bool deep = false}) {
    if (place == null) return true;
    return (item.places ?? const <ItemPlace>[]).any((at) {
      final segments = at.segments ?? const <String>[];
      return deep
          ? withinPlace(segments, place.segments)
          : samePlace(segments, place.segments);
    });
  }

  /// Matches the title, the user name and the hosts, never a secret.
  static bool matches(Item item, String word) =>
      (item.title ?? item.id).toLowerCase().contains(word) ||
      (item.username ?? '').toLowerCase().contains(word) ||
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

/// A place chosen: its text, which the library takes back, and its segments.
typedef Spot = ({String text, List<String> segments});

/// The place [row] as a [Spot].
Spot spotOf(PlaceRow row) =>
    (text: row.text ?? '', segments: row.segments ?? const []);

/// What a person reads for a place: its title, else its last name.
String placeName(PlaceRow row) =>
    row.title ?? (row.segments ?? const []).lastOrNull ?? row.text ?? '';

/// A person's word for what kind of place it is: the provider's word, for the icon's tooltip.
String placeKindLabel(String? kind) => switch (kind) {
  null || '' || 'folder' => 'Folder',
  final word => word[0].toUpperCase() + word.substring(1).replaceAll('_', ' '),
};

IconData placeIcon(String? kind) => switch (kind) {
  'organisation' || 'organization' => Icons.business_outlined,
  'collection' => Icons.collections_bookmark_outlined,
  _ => Icons.folder_outlined,
};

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
                hintText: 'Search titles, users and hosts',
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
                  subtitle: switch (vault.sameAs(row.name)) {
                    final same? => 'The same vault as $same',
                    null => row.title ?? row.providerName,
                  },
                  selected:
                      vault.instance == row.name &&
                      vault.kind == null &&
                      vault.place == null,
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
              // What it holds is under the other way to it.
              if (vault.sameAs(row.name) != null)
                const SizedBox.shrink()
              else if (vault.placesOf(row.name) case final places
                  when places.isNotEmpty)
                Padding(
                  padding: const EdgeInsetsDirectional.only(start: 16),
                  child: _PlaceTree(vault: vault, row: row, places: places),
                )
              else if (vault.kindsOf(row.name) case final kinds
                  when kinds.isNotEmpty) ...[
                Padding(
                  padding: const EdgeInsetsDirectional.fromSTEB(28, 6, 8, 2),
                  child: Text(
                    'Kinds',
                    style: Theme.of(context).textTheme.labelSmall
                        ?.copyWith(color: look.muted),
                  ),
                ),
                for (final MapEntry(key: kind, value: count) in kinds.entries)
                  Padding(
                    padding: const EdgeInsetsDirectional.only(start: 24),
                    child: SideRow(
                      leading: Icon(kindIcon(kind), size: 16),
                      title: '${kindLabel(kind)}  ($count)',
                      selected:
                          vault.instance == row.name && vault.kind == kind,
                      onTap: () => vault.choose(row.name, kind: kind),
                    ),
                  ),
              ],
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

/// The folders of one vault, one inside the other; choosing one lists what is in it.
class _PlaceTree extends StatelessWidget {
  _PlaceTree({required this.vault, required this.row, required this.places})
    : _inside = _byParent(places);

  final Vault vault;
  final InstanceRow row;
  final List<PlaceRow> places;

  /// What is directly in each place, by the parent's text; the top under ''.
  final Map<String, List<PlaceRow>> _inside;

  static Map<String, List<PlaceRow>> _byParent(List<PlaceRow> places) {
    final inside = <String, List<PlaceRow>>{};
    for (final place in places) {
      final segments = place.segments ?? const <String>[];
      if (segments.isEmpty) continue;
      final parent = segments.length == 1
          ? null
          : places
                .where(
                  (each) => samePlace(
                    each.segments ?? const [],
                    segments.sublist(0, segments.length - 1),
                  ),
                )
                .firstOrNull;
      // A place whose parent the provider did not name sits at the top.
      (inside[parent?.text ?? ''] ??= []).add(place);
    }
    return inside;
  }

  /// The vault that shows what [place] holds, where it is a whole vault of another machine.
  String? _sameAs(PlaceRow place) => switch (place.segments) {
    [final within] => vault.sameAs(row.name, within),
    _ => null,
  };

  @override
  Widget build(BuildContext context) {
    final chosen = vault.instance == row.name ? vault.place?.text : null;
    return ItemTree<PlaceRow>(
      key: ValueKey('places-${row.name}'),
      label: 'Folders of ${row.name}',
      roots: _inside[''] ?? const [],
      children: (place) => _sameAs(place) != null
          ? const []
          : _inside[place.text ?? ''] ?? const [],
      itemId: (place) => place.text ?? '',
      name: placeName,
      startsOpen: (_) => true,
      scrolls: false,
      selected: chosen,
      onSelect: (place) => vault.choose(row.name, place: spotOf(place)),
      row: (context, place) => TreeRow(
        leading: Tooltip(
          message: placeKindLabel(place.kind),
          child: Icon(placeIcon(place.kind), size: 16),
        ),
        title: Text(switch ((_sameAs(place), place.items)) {
          (final same?, _) => '${placeName(place)}, the same as $same',
          (_, final count?) when count > 0 => '${placeName(place)}  ($count)',
          _ => placeName(place),
        }, overflow: TextOverflow.ellipsis),
      ),
    );
  }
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
      return CaveBackdrop(
        drawn: vault.problem == null,
        child: EmptyState(
          icon: Icons.inventory_2_outlined,
          symbol: vault.problem == null ? const GuacaraMark(size: 96) : null,
          title: vault.problem == null ? 'No vaults yet' : 'No vaults',
          body:
              vault.problem ??
              'Add a vault: choose what keeps it, and its items show here.',
          problem: vault.problem != null,
          actions: [
            FilledButton(
              onPressed: () => addInstance(context, vault),
              child: const Text('Add a vault'),
            ),
          ],
        ),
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
            current: vault.item,
            rowName: (item) => item.title ?? item.id,
            onOpen: (item) => vault.chooseItem(item.reference),
            empty: EmptyState(
              icon: Icons.search_off,
              title: 'Nothing matches',
              body: vault.query.isNotEmpty
                  ? 'No title, user name or host has "${vault.query}".'
                  : vault.place != null
                  ? vault.deep
                        ? 'Nothing in this folder or beneath it.'
                        : 'Nothing directly in this folder: try "and everything beneath".'
                  : 'No item of this kind.',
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
                      ),
                    ),
                  ],
                ),
              ),
              ItemColumn(
                id: 'user',
                label: 'User name',
                flex: 2,
                leaves: 1,
                cell: (context, item) => _cell(context, item.username),
              ),
              ItemColumn(
                id: 'host',
                label: 'Host',
                flex: 2,
                leaves: 2,
                cell: (context, item) =>
                    _cell(context, item.hosts?.firstOrNull),
              ),
            ],
            // Rows at every width: a list of cards shows four items where rows show twenty.
            cardsBelow: 0,
          ),
        ),
      ],
    );
  }

  /// What an item says in one column, or that it says nothing.
  static Widget _cell(BuildContext context, String? text) => Text(
    text ?? 'none',
    overflow: TextOverflow.ellipsis,
    style: text == null ? TextStyle(color: Theme.of(context).hintColor) : null,
  );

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
    final place = vault.place;
    final where = [
      row.name,
      if (kind != null) kindLabel(kind),
      if (place != null) place.segments.join(' / '),
    ].join(' · ');
    final bar = Padding(
      padding: const EdgeInsets.fromLTRB(16, 6, 8, 6),
      child: Row(
        children: [
          Expanded(
            child: Text(
              '$where  ·  $count',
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
    if (place == null) return bar;
    // A line of its own under the bar: a narrow list has no room for it beside the buttons.
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        bar,
        Padding(
          padding: const EdgeInsets.fromLTRB(12, 0, 8, 6),
          child: Align(
            alignment: AlignmentDirectional.centerStart,
            child: FilterChip(
              key: const Key('beneath'),
              label: const Text('and everything beneath'),
              selected: vault.deep,
              onSelected: vault.beneath,
              visualDensity: VisualDensity.compact,
            ),
          ),
        ),
      ],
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
