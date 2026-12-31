import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'access.dart';
import 'core/core.dart';
import 'grants.dart';
import 'settings_page.dart';
import 'sharing.dart';
import 'vault.dart';

/// The settings page of the other programs of this user: whether they may ask, and each with what it may use.
class ProgramsPage extends StatefulWidget {
  const ProgramsPage({super.key, required this.vault, required this.sharing});

  final Vault vault;
  final SharingLink sharing;

  @override
  State<ProgramsPage> createState() => _ProgramsPageState();
}

class _ProgramsPageState extends LoadedPageState<ProgramsPage, List<Program>> {
  /// The program whose own page is open, by its name.
  String? _open;

  /// The request that was last seen: once it is answered there may be another program.
  int? _asked;

  Core get _core => widget.vault.core;

  @override
  void initState() {
    super.initState();
    widget.sharing.addListener(_look);
  }

  @override
  void dispose() {
    widget.sharing.removeListener(_look);
    super.dispose();
  }

  void _look() {
    final asked = widget.sharing.question?.id;
    if (asked == _asked) return;
    _asked = asked;
    load();
  }

  @override
  Future<List<Program>> read() async => [
    for (final each in await _core.programs())
      if (!(each.byKey ?? false)) each,
  ];

  Future<void> _serve(bool on) async {
    await change(() => _core.servePrograms(on));
    await widget.sharing.refresh();
  }

  Future<void> _forget(Program program) async {
    if (await change(() => _core.removeProgram(program.name)) && mounted) {
      setState(() => _open = null);
    }
  }

  @override
  Widget page(BuildContext context, List<Program> held) {
    final open = held.where((program) => program.name == _open).firstOrNull;
    return open == null
        ? _all(held)
        : ProgramView(
            key: ValueKey('program ${open.name}'),
            vault: widget.vault,
            program: open,
            back: 'Other programs',
            onBack: () => setState(() => _open = null),
            onChanged: (program) => change(() => _core.saveProgram(program)),
            onForget: () => _forget(open),
          );
  }

  Widget _all(List<Program> held) => SettingsList(
    children: [
      ListenableBuilder(
        listenable: widget.sharing,
        builder: (context, _) => _served(widget.sharing.now?.programs),
      ),
      SettingsGroup(
        title: 'Programs that asked',
        children: [
          if (held.isEmpty) const SettingsRow(title: 'No program asked yet'),
          for (final program in held)
            SettingsRow(
              key: ValueKey('program ${program.name}'),
              leading: const Icon(Icons.apps_outlined, size: 18),
              title: oneLine(program.name),
              description: whatItMay(program),
              control: TextButton(
                onPressed: () => setState(() => _open = program.name),
                child: Text(
                  'Change',
                  semanticsLabel: 'Change what ${program.name} may use',
                ),
              ),
            ),
        ],
      ),
    ],
  );

  Widget _served(SharingPrograms? served) {
    final on = served?.on ?? false;
    return SettingsGroup(
      title: 'Other programs',
      children: [
        SettingsSwitch(
          title: 'Let other programs ask',
          description:
              'Programs of yours on this computer can use the vaults that are open here, so you unlock them once. You are '
              'asked about each program the first time. They get nothing from a vault that is locked. One '
              'you refused waits before it can ask again.',
          value: on,
          onChanged: served == null ? null : _serve,
        ),
        if (on)
          ServedRow(
            at: served?.at,
            why: served?.why,
            answering: 'Where programs find it',
            onRetry: () => _serve(true),
          ),
        const SettingsRow(
          title: 'What this does not stop',
          description:
              'Harmful software that runs as you can pass for a program you allowed. Turn this off if you do not trust '
              'what runs here.',
        ),
      ],
    );
  }
}

/// What [program] may do, in a line; [nothing] where that is nothing.
String whatItMay(Program program, {String nothing = 'Refused'}) {
  final others = program.otherRules ?? const <String>[];
  final folders = program.folders ?? const <ProgramFoldersItem>[];
  final closed = folders
      .where((each) => each.access == ProgramFoldersItemAccess.none)
      .length;
  final kept = (program.keptFrom?.length ?? 0) + closed;
  String count(int n, String one, String many) => n == 1 ? one : '$n $many';
  final parts = [
    ?switch (_levelOf(program)) {
      MachineAccess.none => null,
      MachineAccess.read => 'read every item',
      MachineAccess.modify => 'read and change every item',
      MachineAccess.full => 'do everything',
    },
    if (_levelOf(program) != MachineAccess.full) ...[
      if (program.secrets.isNotEmpty)
        'read ${count(program.secrets.length, 'one secret', 'secrets')}',
      if (program.write.isNotEmpty)
        'write in ${count(program.write.length, 'one place', 'places')}',
    ],
    if (folders.length > closed)
      'use ${count(folders.length - closed, 'one folder', 'folders')} as you chose',
  ];
  if (parts.isEmpty && others.isEmpty) return nothing;
  if (parts.isEmpty) return 'May do what the rules in the settings file say';
  return 'May ${parts.join(', ')}${exceptions(others.length + kept)}${program.ask ? ', and asks you each time' : ', without asking you'}';
}

MachineAccess _levelOf(Program program) =>
    MachineAccess.fromDart(program.access.wire);

/// One program: what it may use, and whether the person is asked.
class ProgramView extends StatelessWidget {
  const ProgramView({
    super.key,
    required this.vault,
    required this.program,
    required this.back,
    required this.onBack,
    required this.onChanged,
    required this.onForget,
  });

  final Vault vault;
  final Program program;

  /// The page [onBack] leads to.
  final String back;
  final VoidCallback onBack;
  final ValueChanged<Program> onChanged;
  final VoidCallback onForget;

  bool get _byKey => program.byKey ?? false;

  List<Grant> get _secrets => [
    for (final each in program.secrets) (vault: each.vault, item: each.item),
  ];

  List<Grant> get _write => [
    for (final each in program.write) (vault: each.vault, item: each.item),
  ];

  List<Grant> get _kept => [
    for (final each in program.keptFrom ?? const <ProgramKeptFromItem>[])
      (vault: each.vault, item: each.item),
  ];

  List<FolderMay> get _folders => [
    for (final each in program.folders ?? const <ProgramFoldersItem>[])
      (
        vault: each.vault,
        folder: each.folder,
        access: MachineAccess.fromDart(each.access.wire),
      ),
  ];

  List<Beyond> get _beyond => [
    for (final each in program.beyond ?? const <ProgramBeyondItem>[])
      (
        grant: (vault: each.vault, item: each.item),
        sessions: each.sessions,
        places: each.places,
        options: each.options,
        leases: each.leases,
      ),
  ];

  void _change({
    MachineAccess? access,
    List<Grant>? secrets,
    List<Grant>? write,
    List<Grant>? kept,
    List<Beyond>? beyond,
    List<FolderMay>? folders,
    bool? ask,
    bool? runs,
  }) => onChanged(
    Program(
      name: program.name,
      id: program.id,
      path: program.path,
      access: access == null
          ? program.access
          : ProgramAccess.fromDart(access.wire),
      secrets: [
        for (final each in secrets ?? _secrets)
          ProgramSecretsItem(vault: each.vault, item: each.item),
      ],
      write: [
        for (final each in write ?? _write)
          ProgramWriteItem(vault: each.vault, item: each.item),
      ],
      keptFrom: [
        for (final each in kept ?? _kept)
          ProgramKeptFromItem(vault: each.vault, item: each.item),
      ],
      beyond: [
        for (final each in beyond ?? _beyond)
          ProgramBeyondItem(
            vault: each.grant.vault,
            item: each.grant.item,
            sessions: each.sessions,
            places: each.places,
            options: each.options,
            leases: each.leases,
          ),
      ],
      folders: [
        for (final each in folders ?? _folders)
          ProgramFoldersItem(
            vault: each.vault,
            folder: each.folder,
            access: ProgramFoldersItemAccess.fromDart(each.access.wire),
          ),
      ],
      otherRules: program.otherRules,
      ask: ask ?? program.ask,
      byKey: program.byKey,
      runsPrograms: runs ?? program.runsPrograms,
    ),
  );

  Future<void> _addSecret(BuildContext context) async {
    final grant = await pickGrant(
      context,
      vault,
      title: 'Let it read a secret',
      where: (item) => item.kind != 'session',
      whole: 'Everything in it',
      served: true,
      privateKeyWarning: 'This hands over the private key itself: the program can then use it for ever, without asking.',
    );
    if (grant != null && !_secrets.contains(grant)) {
      _change(secrets: [..._secrets, grant]);
    }
  }

  Future<void> _addPlace(BuildContext context) async {
    final grant = await pickGrant(
      context,
      vault,
      title: 'Let it write',
      where: (item) => item.kind != 'session',
      whole: 'Everything in it, and new items',
      served: true,
    );
    if (grant != null && !_write.contains(grant)) {
      _change(write: [..._write, grant]);
    }
  }

  @override
  Widget build(BuildContext context) => SettingsList(
    children: [
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: TextButton.icon(
          onPressed: onBack,
          icon: const Icon(Icons.arrow_back, size: 18),
          label: Text(back),
        ),
      ),
      SettingsGroup(
        title: oneLine(program.name),
        children: [
          SettingsRow(
            title: 'What it may do here',
            content: AccessChoice(
              selected: _levelOf(program),
              onChanged: (access) => _change(access: access),
            ),
          ),
          SettingsSwitch(
            title: 'Ask me each time',
            description: program.ask
                ? 'Each value it reads and each change waits for your answer here.'
                : 'It does what you chose unseen, whenever a vault is open.',
            value: program.ask,
            onChanged: (ask) => _change(ask: ask),
          ),
          if (!_byKey)
            SettingsRow(
              title: 'Where it ran from, as the system said',
              content: SelectableText(
                oneLine(program.path ?? 'Not known', most: 1000, keepEnd: true),
                style: monospace(context),
              ),
            ),
        ],
      ),
      ExpansionTile(
        key: PageStorageKey('advanced program ${program.name}'),
        tilePadding: EdgeInsets.zero,
        initiallyExpanded:
            _secrets.isNotEmpty ||
            _write.isNotEmpty ||
            _kept.isNotEmpty ||
            _beyond.isNotEmpty ||
            _folders.isNotEmpty ||
            (program.runsPrograms ?? false) ||
            (program.otherRules ?? const []).isNotEmpty,
        title: const Text('Advanced'),
        subtitle: const Text(
          'Single secrets and places to write, what is kept from it, and its id',
        ),
        expandedCrossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          for (final group in _advanced(context)) ...[
            const SizedBox(height: 16),
            group,
          ],
          const SizedBox(height: 8),
        ],
      ),
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: OutlinedButton(
          onPressed: onForget,
          child: Text(_byKey ? 'Remove this key' : 'Forget this program'),
        ),
      ),
    ],
  );

  List<Widget> _advanced(BuildContext context) => [
    SettingsGroup(
      title: _byKey ? 'The key' : 'The program',
      children: [
        if (_byKey)
          SettingsSwitch(
            title: 'Let it run programs on this computer',
            description:
                'An agent with this key can then have the programs you allow under Agents run here, with secrets it may '
                'read. Whoever has the key can do what those programs can do.',
            value: program.runsPrograms ?? false,
            onChanged: (runs) => _change(runs: runs),
          ),
        SettingsRow(
          title: 'Its id',
          content: SelectableText(program.id, style: monospace(context)),
        ),
      ],
    ),
    GrantGroup(
      title: 'Secrets it may read',
      description: 'It gets the secret itself, and may keep it.',
      vault: vault,
      grants: _secrets,
      whole: 'Everything in it',
      empty: 'No secret',
      addLabel: 'Add a secret',
      onAdd: () => _addSecret(context),
      onRemove: (grant) =>
          _change(secrets: [..._secrets.where((each) => each != grant)]),
    ),
    GrantGroup(
      title: 'Where it may write',
      description: 'It may change what is there, and in a whole vault add items. It reads nothing by this.',
      vault: vault,
      grants: _write,
      whole: 'Everything in it, and new items',
      empty: 'Nowhere',
      addLabel: 'Add a place',
      onAdd: () => _addPlace(context),
      onRemove: (grant) =>
          _change(write: [..._write.where((each) => each != grant)]),
    ),
    FolderGroup(
      vault: vault,
      held: _folders,
      onChanged: (folders) => _change(folders: folders),
    ),
    BeyondGroup(
      vault: vault,
      held: _beyond,
      onChanged: (beyond) => _change(beyond: beyond),
    ),
    KeptGroup(
      vault: vault,
      kept: _kept,
      rules: program.otherRules ?? const [],
      onChanged: (kept) => _change(kept: kept),
    ),
  ];
}
