import 'package:caney/caney.dart';
import 'package:material_ui/material_ui.dart';

import 'access.dart';
import 'core/core.dart';
import 'dialogs.dart';
import 'machines.dart' show whatListeningOpens;
import 'plain_text.dart';
import 'programs.dart';
import 'secret_copy.dart';
import 'settings_page.dart';
import 'sharing.dart';
import 'vault.dart';

/// The settings page of what asks over HTTP with a key, scripts and agents: whether they are answered and where, and each key
/// with what it may use.
class ScriptsPage extends StatefulWidget {
  const ScriptsPage({super.key, required this.vault, required this.sharing});

  final Vault vault;
  final SharingLink sharing;

  @override
  State<ScriptsPage> createState() => _ScriptsPageState();
}

class _ScriptsPageState
    extends LoadedPageState<ScriptsPage, (Web, List<Program>)> {
  final _host = TextEditingController();
  final _origin = TextEditingController();

  /// The key whose own page is open, by its name.
  String? _open;

  Core get _core => widget.vault.core;

  @override
  void dispose() {
    _host.dispose();
    _origin.dispose();
    super.dispose();
  }

  @override
  Future<(Web, List<Program>)> read() async => (
    await _core.web(),
    [
      for (final each in await _core.programs())
        if (each.byKey ?? false) each,
    ],
  );

  Future<void> _save(
    Web held, {
    bool? on,
    String? address,
    List<String>? hosts,
    List<String>? origins,
  }) async {
    await change(
      () => _core.serveWeb(
        Web(
          on: on ?? held.on,
          address: address ?? held.address,
          hosts: hosts ?? held.hosts,
          origins: origins ?? held.origins,
        ),
      ),
    );
    await widget.sharing.refresh();
  }

  Future<void> _serve(bool on, Web held) async {
    if (!on) return _save(held, on: false);
    final address = await showVaultDialog<String>(
      context,
      widget.vault,
      label: 'Answer scripts',
      builder: (context) => _AddressDialog(held.address ?? ''),
    );
    if (address != null && mounted) {
      await _save(held, on: true, address: address);
    }
  }

  Future<void> _add() async {
    final name = await showVaultDialog<String>(
      context,
      widget.vault,
      label: 'Make a key',
      builder: (context) => KeyDialog(core: _core),
    );
    await load();
    if (name != null && mounted) setState(() => _open = name);
  }

  Future<void> _remove(Program program) async {
    if (await change(() => _core.removeProgram(program.name)) && mounted) {
      setState(() => _open = null);
    }
  }

  @override
  Widget page(BuildContext context, (Web, List<Program>) held) {
    final (web, keys) = held;
    final open = keys.where((each) => each.name == _open).firstOrNull;
    return open == null
        ? _all(web, keys)
        : ProgramView(
            key: ValueKey('key ${open.name}'),
            vault: widget.vault,
            program: open,
            back: 'Scripts',
            onBack: () => setState(() => _open = null),
            onChanged: (program) => change(() => _core.saveProgram(program)),
            onForget: () => _remove(open),
          );
  }

  Widget _all(Web web, List<Program> keys) => SettingsList(
    children: [
      ListenableBuilder(
        listenable: widget.sharing,
        builder: (context, _) => _served(web, widget.sharing.now?.web),
      ),
      SettingsGroup(
        title: 'Keys',
        description: 'Each script or agent has a key of its own, and you choose what it may do.',
        trailing: TextButton.icon(
          onPressed: _add,
          icon: const Icon(Icons.add, size: 18),
          label: const Text('Make a key'),
        ),
        children: [
          if (keys.isEmpty) const SettingsRow(title: 'There is no key'),
          for (final each in keys)
            SettingsRow(
              key: ValueKey('key ${each.name}'),
              leading: const Icon(Icons.key_outlined, size: 18),
              title: oneLine(each.name),
              description: whatItMay(each, nothing: 'May use nothing yet'),
              control: TextButton(
                onPressed: () => setState(() => _open = each.name),
                child: Text(
                  'Change',
                  semanticsLabel: 'Change what ${each.name} may use',
                ),
              ),
            ),
        ],
      ),
      ExpansionTile(
        key: const PageStorageKey('advanced scripts'),
        tilePadding: EdgeInsets.zero,
        initiallyExpanded:
            (web.hosts ?? const []).isNotEmpty ||
            (web.origins ?? const []).isNotEmpty,
        title: const Text('Advanced'),
        subtitle: const Text('Other names of this computer, and web pages'),
        expandedCrossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const SizedBox(height: 16),
          SettingsGroup(
            title: 'Other names of this computer',
            children: nameRows(
              of: 'host',
              names: web.hosts ?? const [],
              typed: _host,
              none: 'It answers to localhost and to an address',
              another: 'Another name',
              about:
                  'A name scripts reach it by, such as vaults.example.org behind a proxy. * is any name: a web page you '
                  'visit could then reach it too, and would still need a key.',
              label: 'Name',
              add: 'Add the name',
              save: (names) => _save(web, hosts: names),
            ),
          ),
          const SizedBox(height: 24),
          SettingsGroup(
            title: 'Web pages',
            children: nameRows(
              of: 'origin',
              names: web.origins ?? const [],
              typed: _origin,
              none: 'No web page is answered',
              another: 'Another web page',
              about:
                  'Where a page that may ask is from, such as https://tools.example.org. It still needs a key. * is any '
                  'page.',
              label: 'Web page',
              add: 'Add the page',
              save: (names) => _save(web, origins: names),
            ),
          ),
          const SizedBox(height: 8),
        ],
      ),
    ],
  );

  Widget _served(Web web, SharingWeb? served) {
    final on = served?.on ?? false;
    final at = served?.at;
    return SettingsGroup(
      title: 'Scripts',
      children: [
        SettingsSwitch(
          title: 'Answer scripts that have a key',
          description:
              'While Guácara is open, a script or an agent can ask over HTTP with its key, and gets what you let that key '
              'do. It gets nothing from a vault that is locked.',
          value: on,
          onChanged: served == null ? null : (on) => _serve(on, web),
        ),
        if (on)
          ServedRow(
            at: at == null ? null : 'http://$at',
            why: served?.why,
            answering: 'Scripts ask at',
            onRetry: () => _save(web),
          ),
        if (on && at != null)
          SettingsRow(
            title: 'Agents ask at',
            content: SelectableText(
              'http://$at/mcp',
              style: monospace(context),
            ),
          ),
        if (on && at != null && !_isHere(at))
          SettingsRow(title: 'Others can listen in', description: _unencrypted),
      ],
    );
  }
}

const _unencrypted =
    'HTTP is not encrypted. On an address other computers reach, whoever is on the way can read the keys and the secrets. '
    'Put something that encrypts in front of it, or pair the machines instead.';

/// Whether only this computer reaches [address].
bool _isHere(String address) =>
    address.startsWith('127.') ||
    address.startsWith('[::1]') ||
    address.startsWith('localhost:');

/// Asks where to answer, and says what that opens.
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

  void _answer() {
    final address = _address.text.trim();
    if (whatListeningOpens(address) != null) Navigator.of(context).pop(address);
  }

  @override
  Widget build(BuildContext context) => ListenableBuilder(
    listenable: _address,
    builder: (context, _) {
      final address = _address.text.trim();
      final opens = whatListeningOpens(address);
      return ShellDialog(
        title: 'Answer scripts',
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const Key('web-address'),
              controller: _address,
              autofocus: true,
              autocorrect: false,
              onSubmitted: (_) => _answer(),
              decoration: InputDecoration(
                labelText: 'Address and port to answer at',
                helperText: '127.0.0.1 is this computer alone',
                errorText: opens == null
                    ? 'Write it as an address and a port: 127.0.0.1:7723'
                    : null,
                border: const OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 16),
            if (opens != null) Text(opens),
            if (opens != null && !_isHere(address)) ...[
              const SizedBox(height: 8),
              Text(
                _unencrypted,
                style: TextStyle(color: LookTokens.of(context).danger),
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
            onPressed: opens == null ? null : _answer,
            child: const Text('Answer them'),
          ),
        ],
      );
    },
  );
}

/// Makes a key and shows it, the only time. Answers its name. The key is held only while this dialog is open.
class KeyDialog extends StatefulWidget {
  const KeyDialog({super.key, required this.core});

  final Core core;

  @override
  State<KeyDialog> createState() => _KeyDialogState();
}

class _KeyDialogState extends State<KeyDialog> {
  final _name = TextEditingController();
  var _access = MachineAccess.none;
  var _asks = true;
  var _works = false;
  String? _made;
  String? _failed;

  @override
  void dispose() {
    _name.dispose();
    super.dispose();
  }

  Future<void> _make() async {
    if (_works || _name.text.trim().isEmpty) return;
    setState(() => _works = true);
    String? key;
    String? failed;
    try {
      final made = await widget.core.addKey(_name.text.trim(), _access, _asks);
      key = made.key;
      failed = key == null ? made.why ?? 'No key was made.' : null;
    } on CoreFailure catch (failure) {
      failed = failure.message;
    }
    if (!mounted) return;
    setState(() {
      _works = false;
      _made = key;
      _failed = failed;
    });
  }

  @override
  Widget build(BuildContext context) => switch (_made) {
    final key? => ShellDialog(
      title: 'The key for ${oneLine(_name.text.trim(), most: 40)}',
      body: Column(
        mainAxisSize: MainAxisSize.min,
        crossAxisAlignment: CrossAxisAlignment.stretch,
        children: [
          const Text(
            'Give it to the script now: it is shown this once and kept nowhere here. Whoever has it can do what you let '
            'it do.',
          ),
          const SizedBox(height: 16),
          SecretCopies(
            child: SelectableText(
              key,
              key: const Key('made-key'),
              style: monospace(context),
              contextMenuBuilder: secretMenu,
            ),
          ),
        ],
      ),
      actions: [
        TextButton(
          onPressed: () => copyPrivately(context, key),
          child: const Text('Copy'),
        ),
        FilledButton(
          onPressed: () => Navigator.of(context).pop(_name.text.trim()),
          child: const Text('Done'),
        ),
      ],
    ),
    null => ListenableBuilder(
      listenable: _name,
      builder: (context, _) => ShellDialog(
        title: 'Make a key',
        body: Column(
          mainAxisSize: MainAxisSize.min,
          crossAxisAlignment: CrossAxisAlignment.stretch,
          children: [
            TextField(
              key: const Key('key-name'),
              controller: _name,
              autofocus: true,
              autocorrect: false,
              onSubmitted: (_) => _make(),
              decoration: InputDecoration(
                labelText: 'What to call it',
                helperText: 'Letters, digits, - and _, such as backup-script',
                errorText: _failed,
                errorMaxLines: 3,
                border: const OutlineInputBorder(),
              ),
            ),
            const SizedBox(height: 16),
            AccessChoice(
              selected: _access,
              onChanged: (access) => setState(() => _access = access),
            ),
            const SizedBox(height: 8),
            SettingsSwitch(
              title: 'Ask me each time',
              description: _asks
                  ? 'Each value it reads and each change waits for your answer here.'
                  : 'It does what you chose unseen, whenever a vault is open.',
              value: _asks,
              onChanged: (asks) => setState(() => _asks = asks),
            ),
          ],
        ),
        actions: [
          TextButton(
            onPressed: () => Navigator.of(context).pop(),
            child: const Text('Cancel'),
          ),
          FilledButton(
            onPressed: _works || _name.text.trim().isEmpty ? null : _make,
            child: const Text('Make the key'),
          ),
        ],
      ),
    ),
  };
}
