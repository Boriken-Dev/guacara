import 'dart:io';

import 'package:caney/caney.dart';
import 'package:caney_forms/caney_forms.dart';
import 'package:flutter/foundation.dart';
import 'package:guatiao_flutter/guatiao_flutter.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'dialogs.dart';
import 'network.dart';
import 'reference_field.dart';
import 'vault.dart';

/// Asks for a new vault and keeps it.
Future<void> addInstance(BuildContext context, Vault vault) =>
    _open(context, vault, null);

/// Changes the vault [name]. Its secrets stay where they are kept unless the person types new ones.
Future<void> editInstance(BuildContext context, Vault vault, String name) =>
    _open(context, vault, name);

Future<void> _open(BuildContext context, Vault vault, String? name) async {
  List<ProviderRow> providers;
  InstanceForm? stored;
  var machines = const <Machine>[];
  final Routes routes;
  final String folder;
  try {
    providers = await vault.core.providers();
    if (name != null) stored = await vault.core.instanceSettings(name);
    machines = (await vault.core.machines()).machines;
    routes = await vault.core.routes();
    folder = vaultsFolder((await vault.core.config()).path);
  } on CoreFailure catch (failure) {
    if (context.mounted) {
      ShellNotices.maybeOf(context)
          ?.show(failure.message, kind: NoticeKind.error);
    }
    return;
  }
  if (!context.mounted) return;
  if (name == null) {
    providers = offeredProviders(providers, vault.rows ?? const []);
  }
  final offered = providers;
  final saved = await showVaultForm(
    context,
    vault,
    title: name == null ? 'Add a vault' : 'Edit $name',
    maxWidth: 620,
    builder: (context) => InstanceDialog(
      vault: vault,
      providers: offered,
      machines: machines,
      routes: routes,
      stored: stored,
      folder: folder,
    ),
  );
  if (saved == true) await vault.refresh();
}

/// The types of vault a person may add. A release leaves out the ones for demonstrations, unless the configuration
/// already has such a vault, as a demonstration does.
List<ProviderRow> offeredProviders(
  List<ProviderRow> all,
  List<InstanceRow> configured, {
  bool release = kReleaseMode,
}) => [
  for (final each in all)
    if (!release ||
        each.demonstration != true ||
        configured.any((row) => row.provider == each.id))
      each,
];

/// The type a new vault begins as: the first the library offers that runs here and keeps what it is given.
String? _firstChoice(List<ProviderRow> offered) {
  final there = offered.where((each) => each.available != false).toList();
  return (there.where((each) => each.demonstration != true).firstOrNull ??
          there.firstOrNull)
      ?.id;
}

/// Takes the vault [name] out, after asking.
Future<void> removeInstance(
  BuildContext context,
  Vault vault,
  String name,
) async {
  final sure = await confirmVaultRemoval(
    context,
    vault,
    title: 'Remove $name?',
    body: 'It is taken out of the configuration. Its store and what is kept there stay as they are.',
  );
  if (!sure) return;
  final InstanceSaved answer;
  try {
    answer = await vault.core.removeInstance(name);
  } on CoreFailure catch (failure) {
    if (context.mounted) {
      ShellNotices.maybeOf(context)
          ?.show(failure.message, kind: NoticeKind.error);
    }
    return;
  }
  if (!answer.done && context.mounted) {
    ShellNotices.maybeOf(context)?.show(
      'Not removed: ${answer.why ?? answer.outcome.name}',
      kind: NoticeKind.warning,
    );
  }
  await vault.refresh();
}

/// The paths of [value] that hold [placeholder]: the secrets the library keeps and the form may not show.
List<String> heldPaths(Object? value, String placeholder, [String path = '']) {
  if (value == placeholder) return [path];
  return switch (value) {
    final Map<Object?, Object?> map => [
      for (final MapEntry(:key, :value) in map.entries)
        ...heldPaths(value, placeholder, memberPath(path, '$key')),
    ],
    final List<Object?> list => [
      for (var i = 0; i < list.length; i++)
        ...heldPaths(list[i], placeholder, entryPath(path, i)),
    ],
    _ => const [],
  };
}

/// Where the files of new vaults are proposed: a folder beside the configuration file at [config].
String vaultsFolder(String config) =>
    '${File(config).absolute.parent.path}${Platform.pathSeparator}vaults';

/// The file proposed in [folder] for a new vault called [name]; null while it has no name.
String? vaultFile(String folder, String name) {
  var file = name
      .trim()
      .replaceAll(RegExp(r'[<>:"/\\|?*\x00-\x1f]'), '_')
      .replaceAll(RegExp(r'[. ]+$'), '');
  if (file.isEmpty) return null;
  // The names Windows keeps for devices, whatever follows the dot.
  if (RegExp(
    r'^(con|prn|aux|nul|com\d|lpt\d)(\.|$)',
    caseSensitive: false,
  ).hasMatch(file)) {
    file = '_$file';
  }
  return '$folder${Platform.pathSeparator}$file.vault';
}

/// A type of vault chosen, its settings drawn from its schema, and the vault's name.
class InstanceDialog extends StatefulWidget {
  const InstanceDialog({
    super.key,
    required this.vault,
    required this.providers,
    required this.folder,
    this.machines = const [],
    this.routes,
    this.stored,
  });

  final Vault vault;
  final List<ProviderRow> providers;

  /// Where the file of a new vault is proposed.
  final String folder;

  /// The paired machines, one of which can keep the vault.
  final List<Machine> machines;

  /// The ways to the network it can take; null offers none.
  final Routes? routes;

  /// The vault changed, with its secrets replaced by a placeholder; null for a new one.
  final InstanceForm? stored;

  @override
  State<InstanceDialog> createState() => _InstanceDialogState();
}

class _InstanceDialogState extends State<InstanceDialog> {
  late final _name = TextEditingController(text: widget.stored?.name ?? '');
  final _nameFocus = FocusNode(debugLabel: 'the name of the vault');
  late final _unlockWith = TextEditingController(
    text: widget.stored?.unlockWith ?? '',
  );
  late String? _provider =
      widget.stored?.provider ?? _firstChoice(widget.providers);
  late bool _passesOn = widget.stored?.passesOn ?? false;
  late bool _passesOnKeys = widget.stored?.passesOnKeys ?? false;
  late bool _signsSha1 = widget.stored?.signsSha1 ?? false;
  late String _route = widget.stored?.route ?? '';

  /// One draft a type, so that what was typed is there when the person comes back to it.
  final _drafts = <String, FormModel?>{};

  /// Drawn where the type has no settings to show.
  final _nothing = FormModel(
    schema: const {'type': 'object', 'properties': <String, Object?>{}},
  );
  String? _nameSaid;
  String? _machineSaid;

  ProviderRow? get _row =>
      widget.providers.where((each) => each.id == _provider).firstOrNull;

  @override
  void dispose() {
    for (final each in _drafts.values) {
      each?.dispose();
    }
    _nothing.dispose();
    _name.dispose();
    _nameFocus.dispose();
    _unlockWith.dispose();
    super.dispose();
  }

  /// The draft of the type chosen; null for one that takes no settings.
  FormModel? get _form => switch (_provider) {
    null => null,
    final id => _drafts.putIfAbsent(id, () => _draft(id)),
  };

  FormModel? _draft(String provider) {
    final schema = _row?.settings;
    if (schema is! Map) return null;
    final stored = widget.stored;
    final same = stored != null && stored.provider == provider;
    return FormModel(
      schema: Map<String, Object?>.from(schema),
      value: switch (_row?.makesStore) {
        _ when same => stored.settings is Map ? stored.settings : null,
        final makes? when stored == null => {makes: true},
        _ => null,
      },
      held: same ? heldPaths(stored.settings, stored.placeholder) : const [],
    );
  }

  /// Whether the person changed anything here, the settings of a type left again among it; the type alone is nothing to lose.
  bool _changed() {
    final stored = widget.stored;
    return _name.text != (stored?.name ?? '') ||
        _unlockWith.text != (stored?.unlockWith ?? '') ||
        _passesOn != (stored?.passesOn ?? false) ||
        _passesOnKeys != (stored?.passesOnKeys ?? false) ||
        _signsSha1 != (stored?.signsSha1 ?? false) ||
        _route != (stored?.route ?? '') ||
        _drafts.values.nonNulls.any(
          (each) => each.isChanged || each.pendingEntries.isNotEmpty,
        );
  }

  /// The settings a paired machine fills in, for a provider that asks one.
  ProviderRowMachine? get _asks => _row?.machine;

  /// The machine that keeps the vault, by the id its form holds.
  Machine? get _machine {
    final asks = _asks;
    if (asks == null) return null;
    final id = _form?.read(asks.id);
    return widget.machines.where((each) => each.id == id).firstOrNull;
  }

  void _choose(ProviderRowMachine asks, Machine machine) => setState(() {
    _machineSaid = null;
    _form
      ?..setValue(asks.address, machine.address ?? '')
      ..setValue(asks.id, machine.id);
    if (asks.certificate case final shows?) {
      if (machine.certificate case final hash?) {
        _form?.setValue(shows, hash);
      } else {
        _form?.remove(shows);
      }
    }
  });

  /// The paired machines in place of the address and the id that pairing with them gave.
  Widget _machines(BuildContext context, ProviderRowMachine asks) {
    final look = LookTokens.of(context);
    final chosen = _machine;
    final reached = [
      for (final each in widget.machines)
        if (each.address?.isNotEmpty == true) each,
    ];
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      children: [
        if (reached.isEmpty)
          Text(
            widget.machines.isEmpty
                ? 'Pair the machine that keeps the vault first: in Settings, Other machines.'
                : 'Where the paired machines listen is not known. Say it on a machine’s page: in Settings, Other '
                      'machines.',
            style: TextStyle(color: look.danger),
          )
        else
          Wrap(
            spacing: 8,
            runSpacing: 8,
            children: [
              for (final each in reached)
                ChoiceChip(
                  key: Key('machine-${each.name}'),
                  avatar: const Icon(Icons.devices_outlined, size: 16),
                  label: Text(oneLine(each.name, most: 60)),
                  showCheckmark: false,
                  selected: chosen?.id == each.id,
                  onSelected: (_) => _choose(asks, each),
                ),
            ],
          ),
        if (_machineSaid case final said?) ...[
          const SizedBox(height: 8),
          Text(said, style: TextStyle(color: look.danger)),
        ],
        const SizedBox(height: 8),
        Text(
          chosen == null
              ? 'The vaults of that machine show here as folders. Its person decides there what this machine may '
                    'read, and may be asked each time.'
              : 'Asked at ${chosen.address}. Its person decides there what this machine may read, and may be asked '
                    'each time.',
          style: Theme.of(context).textTheme.bodySmall
              ?.copyWith(color: look.muted),
        ),
        const SizedBox(height: 8),
        SwitchListTile(
          key: const Key('passes-on'),
          contentPadding: EdgeInsets.zero,
          title: const Text('Others may reach it through this computer'),
          subtitle: const Text(
            'The machines and programs you let in here, each as far as you allow it. That machine is told who asks.',
          ),
          value: _passesOn,
          onChanged: (on) => setState(() => _passesOn = on),
        ),
        if (_passesOn)
          SwitchListTile(
            key: const Key('passes-on-keys'),
            contentPadding: EdgeInsets.zero,
            title: const Text('And sign in with its keys'),
            subtitle: const Text(
              'Those you let sign in with a key of it here. That machine is not told who asks: to it, this computer signs.',
            ),
            value: _passesOnKeys,
            onChanged: (on) => setState(() => _passesOnKeys = on),
          ),
      ],
    );
  }

  Future<Map<String, String>?> _save() async {
    final form = _form;
    final stored = widget.stored;
    if (_name.text.trim().isEmpty) {
      setState(() => _nameSaid = 'Give the vault a name.');
      _nameFocus.requestFocus();
      return null;
    }
    if (_asks != null && _machine == null) {
      setState(() => _machineSaid = 'Choose the machine that keeps it.');
      return null;
    }
    final InstanceSaved answer;
    try {
      answer = await widget.vault.core.saveInstance(
        SavingInstance(
          name: _name.text.trim(),
          previous: stored?.name,
          provider: _provider,
          settings: form?.value(placeholder: stored?.placeholder),
          unlockWith: _unlockWith.text.trim(),
          passesOn: _asks == null ? null : _passesOn,
          passesOnKeys: _asks == null ? null : _passesOnKeys,
          signsSha1: _signsSha1,
          route: _asks == null ? _route : '',
        ),
      );
    } on CoreFailure catch (failure) {
      return {'': failure.message};
    }
    if (answer.done) return const {};
    return {'': 'Not saved: ${answer.why ?? answer.outcome.name}'};
  }

  /// What stands above the settings: the vault's name and its type.
  Widget _above(BuildContext context) {
    final look = LookTokens.of(context);
    final theme = Theme.of(context);
    final stored = widget.stored;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        TextField(
          key: const Key('instance-name'),
          controller: _name,
          focusNode: _nameFocus,
          autofocus: stored == null,
          onChanged: (_) {
            if (_nameSaid != null) setState(() => _nameSaid = null);
          },
          decoration: InputDecoration(
            labelText: 'Name',
            helperText: 'What you call this vault',
            errorText: _nameSaid,
            border: const OutlineInputBorder(),
          ),
        ),
        const SizedBox(height: 16),
        Text('Type of vault', style: theme.textTheme.labelLarge),
        const SizedBox(height: 6),
        if (stored == null)
          SegmentedChoice<String>(
            label: 'Type of vault',
            options: [
              for (final each in widget.providers)
                SegmentOption(
                  value: each.id,
                  label: each.name,
                  enabled: each.available != false,
                  tooltip: each.why,
                ),
            ],
            selected: _provider,
            onChanged: (id) => setState(() => _provider = id),
          )
        else
          Text(_row?.name ?? stored.provider),
        if (_row?.why case final why? when _row?.available == false)
          Padding(
            padding: const EdgeInsets.only(top: 6),
            child: Text(why, style: TextStyle(color: look.danger)),
          ),
        const SizedBox(height: 8),
        const SizedBox(height: 8),
        Text(
          _asks != null ? 'Machine' : 'Settings',
          style: theme.textTheme.labelLarge,
        ),
        const SizedBox(height: 4),
        if (_asks case final asks?)
          _machines(context, asks)
        else
          Text(
            _form == null
                ? 'This provider takes no settings.'
                : 'A password or key is not written into the settings: give the place where it is kept, '
                      'written secret:<vault>/<item>#<field>.',
            style: theme.textTheme.bodySmall?.copyWith(color: look.muted),
          ),
        const SizedBox(height: 8),
      ],
    );
  }

  /// What few people change, below the settings.
  Widget _below(BuildContext context) {
    final stored = widget.stored;
    return Column(
      crossAxisAlignment: CrossAxisAlignment.stretch,
      mainAxisSize: MainAxisSize.min,
      children: [
        const SizedBox(height: 8),
        if (_asks == null)
          ExpansionTile(
            tilePadding: EdgeInsets.zero,
            initiallyExpanded: _unlockWith.text.isNotEmpty,
            title: const Text('Unlock with another vault'),
            childrenPadding: const EdgeInsets.only(top: 4, bottom: 8),
            children: [
              TextField(
                controller: _unlockWith,
                decoration: InputDecoration(
                  labelText: 'Where the password is kept',
                  helperText: 'Optional. A place in another vault, written secret:<vault>/<item>#<field>',
                  border: const OutlineInputBorder(),
                  suffixIcon: IconButton(
                    tooltip: 'Choose where it is kept',
                    icon: const Icon(Icons.manage_search, size: 20),
                    onPressed: () async {
                      final chosen = await pickReference(
                        context,
                        widget.vault,
                        except: stored?.name,
                      );
                      if (chosen != null && mounted) {
                        setState(() => _unlockWith.text = chosen);
                      }
                    },
                  ),
                ),
              ),
            ],
          ),
        if (widget.routes case final routes? when _asks == null)
          ExpansionTile(
            key: const Key('network'),
            tilePadding: EdgeInsets.zero,
            initiallyExpanded: _route.isNotEmpty,
            title: const Text('Network'),
            childrenPadding: const EdgeInsets.only(top: 4, bottom: 8),
            children: [
              RouteChoice(
                routes: routes,
                chosen: _route,
                onChanged: (route) => setState(() => _route = route),
              ),
            ],
          ),
        ExpansionTile(
          tilePadding: EdgeInsets.zero,
          initiallyExpanded: _signsSha1,
          title: const Text('SSH keys'),
          children: [
            SwitchListTile(
              key: const Key('signs-sha1'),
              contentPadding: EdgeInsets.zero,
              title: const Text('Sign for very old SSH servers'),
              subtitle: const Text(
                'Its RSA keys then sign with SHA-1 where a server takes nothing newer. SHA-1 is broken: a signature '
                'made with it can be made to hold for something else.',
              ),
              value: _signsSha1,
              onChanged: (on) => setState(() => _signsSha1 = on),
            ),
          ],
        ),
      ],
    );
  }

  @override
  Widget build(BuildContext context) {
    final stored = widget.stored;
    final form = _asks == null ? _form ?? _nothing : _nothing;
    return CaneyForm(
      model: form,
      placeholder: stored?.placeholder,
      saveLabel: stored == null ? 'Add' : 'Save',
      onSave: _provider == null ? null : (_) => _save(),
      above: _above(context),
      below: _below(context),
      ownChanged: _changed,
      proposeAgain: _name,
      proposePath: stored != null
          ? null
          : (path, _) => form.field(path)?.format == 'new-file-path'
                ? vaultFile(widget.folder, _name.text)
                : null,
      // A secret setting holds a reference to where it is kept: text to read, with a picker.
      fieldBuilder: (context, slot, _) => isReferenceSetting(slot)
          ? ReferenceField(
              key: ValueKey('$_provider ${slot.path}'),
              slot: slot,
              vault: widget.vault,
              except: stored?.name,
            )
          : null,
    );
  }
}
