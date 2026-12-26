import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'core/core.dart';
import 'dialogs.dart';
import 'grants.dart';
import 'pairing_dialog.dart';
import 'plain_text.dart';
import 'settings_page.dart';
import 'sharing.dart';
import 'vault.dart';

/// The port offered for a machine that never listened.
const _port = 7722;

/// The settings page of the paired machines: whether they are let in, this machine, and each of them with what it may
/// use.
class MachinesPage extends StatefulWidget {
  const MachinesPage({super.key, required this.vault, required this.sharing});

  final Vault vault;
  final SharingLink sharing;

  @override
  State<MachinesPage> createState() => _MachinesPageState();
}

class _MachinesPageState extends LoadedPageState<MachinesPage, KnownMachines> {
  /// The machine whose own page is open, by its name.
  String? _open;

  Core get _core => widget.vault.core;

  @override
  Future<KnownMachines> read() => _core.machines();

  Future<void> _serve(bool on, KnownMachines held) async {
    var listen = '';
    if (on) {
      final chosen = await showVaultDialog<String>(
        context,
        widget.vault,
        label: 'Let paired machines in',
        builder: (context) => _ListenDialog(held.listen ?? '0.0.0.0:$_port'),
      );
      if (chosen == null || !mounted) return;
      listen = chosen;
    }
    await change(() => _core.serveMachines(on, listen));
    await widget.sharing.refresh();
  }

  Future<void> _retry() async {
    await change(() => _core.serveMachines(true));
    await widget.sharing.refresh();
  }

  Future<void> _pair() async {
    final name = await showVaultDialog<String>(
      context,
      widget.vault,
      label: 'Pair a machine',
      builder: (context) => PairingDialog(core: _core, sharing: widget.sharing),
    );
    await load();
    if (name != null && mounted) setState(() => _open = name);
  }

  Future<void> _remove(Machine machine) async {
    final sure = await showVaultDialog<bool>(
      context,
      widget.vault,
      builder: (context) => ShellDialog(
        title: 'Remove ${oneLine(machine.name, most: 40)}?',
        body: const Text(
          'It is refused from now on, and what it may use is forgotten. What it has read already it keeps: change a '
          'password it should no longer know. To let it in again, pair it again.',
        ),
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
    if (await change(() => _core.removeMachine(machine.name)) && mounted) {
      setState(() => _open = null);
    }
  }

  @override
  Widget page(BuildContext context, KnownMachines held) {
    final open = held.machines
        .where((machine) => machine.name == _open)
        .firstOrNull;
    return open == null
        ? _all(held)
        : MachineView(
            key: ValueKey('machine ${open.name}'),
            vault: widget.vault,
            machine: open,
            onBack: () => setState(() => _open = null),
            onChanged: (machine) => change(() => _core.saveMachine(machine)),
            onRemove: () => _remove(open),
          );
  }

  Widget _all(KnownMachines held) => SettingsList(
    children: [
      ListenableBuilder(
        listenable: widget.sharing,
        builder: (context, _) => _served(held, widget.sharing.now?.machines),
      ),
      SettingsGroup(
        title: 'Paired machines',
        description: 'A machine that is paired may use nothing until you say so on its page.',
        trailing: TextButton.icon(
          onPressed: _pair,
          icon: const Icon(Icons.add, size: 18),
          label: const Text('Pair a machine'),
        ),
        children: [
          if (held.machines.isEmpty)
            const SettingsRow(title: 'No machine is paired'),
          for (final machine in held.machines)
            SettingsRow(
              key: ValueKey('paired ${machine.name}'),
              leading: const Icon(Icons.devices_outlined, size: 18),
              title: oneLine(machine.name),
              description: _summary(machine),
              control: TextButton(
                onPressed: () => setState(() => _open = machine.name),
                child: Text(
                  'Change',
                  semanticsLabel: 'Change what ${machine.name} may use',
                ),
              ),
            ),
        ],
      ),
    ],
  );

  static String _summary(Machine machine) {
    String count(int n, String one, String many) => n == 1 ? one : '$n $many';
    final parts = [
      if (machine.keys.isNotEmpty)
        count(machine.keys.length, 'one key', 'keys'),
      if (machine.secrets.isNotEmpty)
        count(machine.secrets.length, 'one secret', 'secrets'),
    ];
    if (parts.isEmpty) return 'May use nothing yet';
    return 'May use ${parts.join(' and ')}${machine.ask ? ', and asks you each time' : ', without asking you'}';
  }

  Widget _served(KnownMachines held, SharingMachines? served) {
    final on = served?.on ?? false;
    return SettingsGroup(
      title: 'Other machines',
      children: [
        SettingsSwitch(
          title: 'Let paired machines in',
          description:
              'While Guácara is open, machines you paired can ask for what you gave them: to sign in with a key, or to '
              'read a secret. They get nothing from a vault that is locked.',
          value: on,
          onChanged: served == null ? null : (on) => _serve(on, held),
        ),
        if (on)
          ServedRow(
            at: served?.at,
            why: served?.why,
            answering: 'Listening at',
            onRetry: _retry,
          ),
        SettingsRow(
          title: 'This machine',
          description: held.name ?? 'It has no name',
        ),
        SettingsRow(
          title: 'Its id',
          description: held.id == null
              ? 'Made when it is first paired or lets machines in.'
              : null,
          content: held.id == null
              ? null
              : SelectableText(held.id!, style: monospace(context)),
        ),
      ],
    );
  }
}

/// What listening at [address] opens, in words; null when it is not `HOST:PORT`.
String? whatListeningOpens(String address) {
  final colon = address.lastIndexOf(':');
  final port = colon < 0 ? null : int.tryParse(address.substring(colon + 1));
  if (colon <= 0 || port == null || port < 0 || port > 65535) return null;
  final host = address.substring(0, colon).replaceAll(RegExp(r'[\[\]]'), '');
  if (host == '0.0.0.0' || host == '::') {
    return 'Every network this computer is on can reach Guácara there: the one at home, and a café’s or an airport’s.';
  }
  if (host == 'localhost' || host == '::1' || host.startsWith('127.')) {
    return 'Only this computer can reach it there: no other machine can.';
  }
  return 'The network on which this computer is $host can reach it there, and no other.';
}

/// Asks where to listen, and says what that opens.
class _ListenDialog extends StatefulWidget {
  const _ListenDialog(this.address);

  final String address;

  @override
  State<_ListenDialog> createState() => _ListenDialogState();
}

class _ListenDialogState extends State<_ListenDialog> {
  late final _address = TextEditingController(text: widget.address);

  @override
  void dispose() {
    _address.dispose();
    super.dispose();
  }

  void _listen() {
    final address = _address.text.trim();
    if (whatListeningOpens(address) != null) {
      Navigator.of(context).pop(address);
    }
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _address,
    builder: (context, _) {
      final opens = whatListeningOpens(_address.text.trim());
      return ShellDialog(
        title: 'Let paired machines in',
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const Key('listen-address'),
              controller: _address,
              autofocus: true,
              autocorrect: false,
              onSubmitted: (_) => _listen(),
              decoration: InputDecoration(
                labelText: 'Address and port to listen at',
                helperText: '0.0.0.0 is every network this computer is on',
                errorText: opens == null
                    ? 'Write it as an address and a port: 0.0.0.0:$_port'
                    : null,
                border: const OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 16),
            if (opens != null) Text(opens),
            const SizedBox(height: 8),
            Text(
              'Whoever reaches it is refused unless it is a machine you paired. The system may ask whether Guácara may '
              'accept connections.',
              style: TextStyle(color: LookTokens.of(context).muted),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: opens == null ? null : _listen,
            child: const Text('Let them in'),
          ),
        ],
      );
    },
  );
}

/// One paired machine: what it may use, and whether the person is asked.
class MachineView extends StatelessWidget {
  const MachineView({
    super.key,
    required this.vault,
    required this.machine,
    required this.onBack,
    required this.onChanged,
    required this.onRemove,
  });

  final Vault vault;
  final Machine machine;
  final VoidCallback onBack;
  final ValueChanged<Machine> onChanged;
  final VoidCallback onRemove;

  List<Grant> get _keys => [
    for (final each in machine.keys) (vault: each.vault, item: each.item),
  ];

  List<Grant> get _secrets => [
    for (final each in machine.secrets) (vault: each.vault, item: each.item),
  ];

  void _change({
    List<Grant>? keys,
    List<Grant>? secrets,
    bool? ask,
    String? address,
  }) => onChanged(
    Machine(
      name: machine.name,
      id: machine.id,
      address: address ?? machine.address,
      keys: [
        for (final each in keys ?? _keys)
          MachineKeysItem(vault: each.vault, item: each.item),
      ],
      secrets: [
        for (final each in secrets ?? _secrets)
          MachineSecretsItem(vault: each.vault, item: each.item),
      ],
      ask: ask ?? machine.ask,
    ),
  );

  Future<void> _addKey(BuildContext context) async {
    final grant = await pickGrant(
      context,
      vault,
      title: 'Let it sign in with a key',
      where: (item) => item.kind == 'key',
      nothing: 'It holds no item of the kind Key.',
      without: const {remoteProvider},
    );
    if (grant != null && !_keys.contains(grant)) {
      _change(keys: [..._keys, grant]);
    }
  }

  Future<void> _addSecret(BuildContext context) async {
    final grant = await pickGrant(
      context,
      vault,
      title: 'Let it read a secret',
      where: (item) => item.kind != 'session',
      whole: 'Everything in it',
      // A secret of another machine is asked for there, by the one that wants it.
      without: const {remoteProvider},
      privateKeyWarning:
          'This hands over the private key itself: that machine can then use it for ever, without asking. Adding it '
          'under “Keys it may sign in with” does not hand it over.',
    );
    if (grant != null && !_secrets.contains(grant)) {
      _change(secrets: [..._secrets, grant]);
    }
  }

  Future<void> _address(BuildContext context) async {
    final address = await showVaultDialog<String>(
      context,
      vault,
      label: 'Where it listens',
      builder: (context) => _AddressDialog(machine.address ?? ''),
    );
    if (address != null) _change(address: address);
  }

  @override
  Widget build(BuildContext context) => SettingsList(
    children: [
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: TextButton.icon(
          onPressed: onBack,
          icon: const Icon(Icons.arrow_back, size: 18),
          label: const Text('Other machines'),
        ),
      ),
      SettingsGroup(
        title: oneLine(machine.name),
        children: [
          SettingsSwitch(
            title: 'Ask me each time',
            description: machine.ask
                ? 'Each request waits for your answer here.'
                : 'It uses what is below, unseen, whenever its vault is open.',
            value: machine.ask,
            onChanged: (ask) => _change(ask: ask),
          ),
          SettingsRow(
            title: 'Its id',
            content: SelectableText(machine.id, style: monospace(context)),
          ),
          SettingsRow(
            title: 'Where it listens',
            description: machine.address ?? 'Not known. It is needed only for a vault kept by that machine.',
            control: TextButton(
              onPressed: () => _address(context),
              child: const Text(
                'Change',
                semanticsLabel: 'Change where it listens',
              ),
            ),
          ),
        ],
      ),
      GrantGroup(
        title: 'Keys it may sign in with',
        description: 'It asks for a signature, and never gets the key itself.',
        vault: vault,
        grants: _keys,
        whole: 'Every key',
        empty: 'No key',
        addLabel: 'Add a key',
        onAdd: () => _addKey(context),
        onRemove: (grant) =>
            _change(keys: [..._keys.where((each) => each != grant)]),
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
      Align(
        alignment: AlignmentDirectional.centerStart,
        child: OutlinedButton(
          onPressed: onRemove,
          child: const Text('Remove this machine'),
        ),
      ),
    ],
  );
}

class _AddressDialog extends StatefulWidget {
  const _AddressDialog(this.address);

  final String address;

  @override
  State<_AddressDialog> createState() => _AddressDialogState();
}

class _AddressDialogState extends State<_AddressDialog> {
  late final _address = TextEditingController(text: widget.address);

  @override
  void dispose() {
    _address.dispose();
    super.dispose();
  }

  void _save() => Navigator.of(context).pop(_address.text.trim());

  @override
  Widget build(BuildContext context) => ShellDialog(
    title: 'Where it listens',
    body: TextField(
      key: const Key('machine-address'),
      controller: _address,
      autofocus: true,
      autocorrect: false,
      onSubmitted: (_) => _save(),
      decoration: const InputDecoration(
        labelText: 'Its address and port',
        helperText: 'Such as 192.168.1.20:$_port, as that machine shows it',
        border: OutlineInputBorder(),
      ),
    ),
    actions: [
      TextButton(
        onPressed: () => Navigator.of(context).pop(),
        child: const Text('Cancel'),
      ),
      FilledButton(onPressed: _save, child: const Text('Save')),
    ],
  );
}
